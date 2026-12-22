use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        mpsc, Arc, OnceLock,
    },
    time::Duration,
};
use webview2_com::{
    take_pwstr, CallDevToolsProtocolMethodCompletedHandler, NewWindowRequestedEventHandler,
    WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PWSTR};
use windows_sys::Win32::System::Com::CoTaskMemFree;

static SHIELD_TRACE_PATH: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
static TRACE_CALLS: AtomicUsize = AtomicUsize::new(0);
static TRACE_BLOCKED: AtomicUsize = AtomicUsize::new(0);
static TRACE_FONT_SKIP: AtomicUsize = AtomicUsize::new(0);
static TRACE_DOC_SKIP: AtomicUsize = AtomicUsize::new(0);
static TRACE_NS: AtomicU64 = AtomicU64::new(0);

fn trace_enabled() -> bool {
    SHIELD_TRACE_PATH
        .get_or_init(|| std::env::var_os("AVELLO_SHIELD_TRACE").map(std::path::PathBuf::from))
        .is_some()
}

pub fn write_trace_if_requested() {
    let Some(path) = SHIELD_TRACE_PATH
        .get_or_init(|| std::env::var_os("AVELLO_SHIELD_TRACE").map(std::path::PathBuf::from))
        .as_ref()
    else {
        return;
    };
    let calls = TRACE_CALLS.load(Ordering::Relaxed);
    let blocked = TRACE_BLOCKED.load(Ordering::Relaxed);
    let fonts = TRACE_FONT_SKIP.load(Ordering::Relaxed);
    let docs = TRACE_DOC_SKIP.load(Ordering::Relaxed);
    let ns = TRACE_NS.load(Ordering::Relaxed);
    let _ = std::fs::write(
        path,
        format!(
            "calls={calls}\nblocked={blocked}\nfont_skip={fonts}\ndoc_skip={docs}\ntotal_us={:.2}\n",
            ns as f64 / 1000.0
        ),
    );
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Config {
    mode: Mode,
    exceptions: HashSet<String>,
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    compatibility: HashSet<String>,
    cookies: bool,
    #[serde(default)]
    youtube_off: bool,
}
impl Config {
    pub fn for_incognito(&self) -> Self {
        Self {
            mode: self.mode,
            exceptions: HashSet::new(),
            compatibility: HashSet::new(),
            cookies: self.cookies,
            youtube_off: self.youtube_off,
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
enum Mode {
    Basic,
    #[default]
    Balanced,
    Strict,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    Ad,
    EasyAd,
    ExtraAd,
    ClickScript,
    Redirect,
    Tracker,
    EasyTracker,
    ExtraTracker,
    Popup,
    AdWindow,
}

const LOG_LIMIT: usize = 64;

struct Blocked {
    time: [u16; 3],
    host: Arc<str>,
    reason: Reason,
    kind: &'static str,
}

fn resource_kind(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match ctx {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "Фрейм",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "Скрипт",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "Медиа",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "Изображение",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "Стили",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "Маячок",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "XHR",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "Fetch",
        _ => "Ресурс",
    }
}

// Decisions are host-wide except for strict-mode beacons. Rules tied to a
// particular path or resource type run before the cache and never populate it.
type Tiers = [Option<Reason>; 2];
const PASS: Tiers = [None; 2];
const AD: Tiers = [Some(Reason::Ad); 2];
const TRACKER: Tiers = [Some(Reason::Tracker); 2];

#[derive(Default)]
pub struct Page {
    host: String,
    direct_host: Option<String>,
    site_root: String,
    is_youtube: bool,
    pub(crate) last_manifest: Option<String>,
    ads: u64,
    trackers: u64,
    popups: u64,
    domains: HashMap<Arc<str>, u64>,
    log: VecDeque<Blocked>,
    show_log: bool,
    show_help: bool,
    cookie_error: bool,
    generation: u64,
    decisions: HashMap<Arc<str>, Tiers>,
    order: VecDeque<Arc<str>>,
    last: Option<(Arc<str>, Tiers)>,
}
pub type State = Rc<RefCell<Page>>;
impl Page {
    fn from_host(host: String, cookie_error: bool) -> Self {
        let is_youtube = youtube(&host);
        let site_root = if host.is_empty() {
            String::new()
        } else {
            root_domain(&host).to_owned()
        };
        Self {
            host,
            site_root,
            is_youtube,
            cookie_error,
            ..Default::default()
        }
    }
    fn ensure_site_meta(&mut self) {
        if !self.host.is_empty() && self.site_root.is_empty() {
            self.is_youtube = youtube(&self.host);
            self.site_root = root_domain(&self.host).to_owned();
        }
    }
    fn count(&self) -> u64 {
        self.ads + self.trackers + self.popups
    }
    fn record(&mut self, name: Arc<str>, reason: Reason, kind: &'static str) {
        match reason {
            Reason::Ad
            | Reason::EasyAd
            | Reason::ExtraAd
            | Reason::ClickScript
            | Reason::Redirect => self.ads += 1,
            Reason::Tracker | Reason::EasyTracker | Reason::ExtraTracker => self.trackers += 1,
            Reason::Popup | Reason::AdWindow => self.popups += 1,
        }
        if self.domains.len() < 100 || self.domains.contains_key(&name) {
            *self.domains.entry(name.clone()).or_default() += 1;
        }
        if self.log.len() == LOG_LIMIT {
            self.log.pop_front();
        }
        let mut now = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut now) };
        self.log.push_back(Blocked {
            time: [now.wHour, now.wMinute, now.wSecond],
            host: name,
            reason,
            kind,
        });
    }
}
pub fn fast_host_path(raw: &str) -> Option<(&str, &str)> {
    let rest = raw
        .strip_prefix("https://")
        .or_else(|| raw.strip_prefix("http://"))?;
    let no_frag = rest.split(['?', '#']).next().unwrap_or_default();
    let (authority, path) = match no_frag.find('/') {
        Some(idx) => (&no_frag[..idx], &no_frag[idx..]),
        None => (no_frag, "/"),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        &host_port[..=end]
    } else {
        host_port.split(':').next().unwrap_or(host_port)
    };
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        return None;
    }
    Some((host, path))
}

fn host(s: &str) -> Option<String> {
    let u = url::Url::parse(s).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    Some(u.host_str()?.trim_end_matches('.').to_owned())
}
// A direct browser command authorizes only the first host. A subsequent
// redirect in the same navigation still goes through the normal rules.
pub fn load_url(view: &WebView, page: &State, url: &str) -> wry::Result<()> {
    page.borrow_mut().direct_host = host(url);
    let result = view.load_url(url);
    if result.is_err() {
        page.borrow_mut().direct_host = None;
    }
    result
}

pub fn navigation_handler(page: State, rules: Shared) -> impl Fn(String) -> bool {
    move |s| navigate(&page, &s, &rules.borrow())
}

fn navigate(page: &State, s: &str, rules: &Rules) -> bool {
    let mut p = page.borrow_mut();
    let direct = p.direct_host.take();
    let Some(host) = host(s) else {
        if s == "about:blank" || extensions::is_extension_url(s) {
            *p = Page {
                cookie_error: p.cookie_error,
                ..Default::default()
            };
            return true;
        }
        return false;
    };
    if direct.as_deref() != Some(&host)
        && rules.enabled(&p.host)
        && rules.cross_site_popunder(&p, &host)
    {
        p.record(host.into(), Reason::Redirect, "Переход");
        return false;
    }
    *p = Page::from_host(host, p.cookie_error);
    true
}
#[derive(Default, Serialize, Deserialize)]
struct Lists {
    ads: HashSet<String>,
    tracking: HashSet<String>,
}
fn list(name: &str) -> Option<HashSet<String>> {
    let data = google::get(
        "easylist.to",
        &wide(&format!("/easylist/{name}.txt")),
        12 * 1024 * 1024,
    )?;
    let body = std::str::from_utf8(&data).ok()?;
    if !body.starts_with("[Adblock Plus") {
        return None;
    }
    let entries: HashSet<_> = body
        .lines()
        .filter_map(|s| s.strip_prefix("||")?.strip_suffix('^'))
        .filter(|s| {
            s.len() <= 253
                && s.contains('.')
                && s.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
                && psl::domain_str(s).is_some()
        })
        .map(str::to_owned)
        .collect();
    (entries.len() > 1000).then_some(entries)
}
fn download() -> Option<Lists> {
    Some(Lists {
        ads: list("easylist")?,
        tracking: list("easyprivacy")?,
    })
}
const CACHE: &str = "shield-v1.json";
#[derive(Default)]
pub struct Rules {
    cfg: Config,
    lists: Lists,
    extra: Arc<feed::Filters>,
    paused: HashSet<String>,
    generation: u64,
}
const BANNERS: &str = include_str!("banners.js");
const WITH_YOUTUBE: &str = concat!(include_str!("banners.js"), "\n", include_str!("youtube.js"));
const CLEAR: &str = "document.querySelector('style#avello-shield-style')?.remove();document.querySelector('style#avello-youtube-filter')?.remove()";
fn youtube(host: &str) -> bool {
    host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtu.be"
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com")
}
fn root_domain(host: &str) -> &str {
    psl::domain_str(host).unwrap_or(host)
}
fn host_is(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}
fn any_host(host: &str, domains: &[&str]) -> bool {
    domains.iter().any(|&d| host_is(host, d))
}
fn challenge_host(target: &str) -> bool {
    target == "challenges.cloudflare.com" || host_is(target, "hcaptcha.com")
}
impl Rules {
    fn yt(&self, site: &str) -> bool {
        youtube(site) && self.enabled(site) && !self.cfg.youtube_off
    }
    fn ad_path_known(&self, yt_active: bool, target: &str, path: &str) -> bool {
        yt_active
            && youtube(target)
            && (path.starts_with("/pagead/")
                || path == "/ptracking"
                || path.starts_with("/ptracking/")
                || path == "/pcs/activeview"
                || path.starts_with("/pcs/activeview/")
                || matches!(path, "/api/stats/ads" | "/api/stats/atr"))
    }
    #[cfg(test)]
    fn ad_path(&self, site: &str, target: &str, path: &str) -> bool {
        self.ad_path_known(self.yt(site), target, path)
    }
    fn enabled(&self, site: &str) -> bool {
        !site.is_empty() && !self.cfg.exceptions.contains(site) && !self.paused.contains(site)
    }
    fn toggle_pause(&mut self, site: &str) -> bool {
        if site.is_empty() || self.cfg.exceptions.contains(site) {
            return false;
        }
        if !self.paused.remove(site) {
            self.paused.insert(site.to_owned());
        }
        self.generation += 1;
        true
    }
    fn cross_site_popunder(&self, pg: &Page, target: &str) -> bool {
        self.extra.popunder(target)
            && pg.site_root != root_domain(target)
            && !challenge_host(target)
    }
    fn popup(&self, pg: &Page, target: &str, user: bool) -> Option<Reason> {
        if !self.enabled(&pg.host) {
            return None;
        }
        if !user {
            return Some(Reason::Popup);
        }
        self.cross_site_popunder(pg, target)
            .then_some(Reason::AdWindow)
    }
    fn styles(&self, site: &str) -> Option<&'static str> {
        if !self.enabled(site) || self.cfg.compatibility.contains(site) || challenge_host(site) {
            None
        } else if self.yt(site) {
            Some(WITH_YOUTUBE)
        } else {
            Some(BANNERS)
        }
    }
    fn evaluate_host_tiers(&self, site: &str, site_root: &str, target: &str) -> Tiers {
        if site == target || challenge_host(target) {
            return PASS;
        }
        // These specific ad servers can share a registrable domain with the
        // publisher. Do not apply the downloaded lists to sibling hosts.
        if site_root == root_domain(target) {
            return if matches!(
                target,
                "an.yandex.ru" | "adservice.google.com" | "ads.yahoo.com"
            ) {
                AD
            } else {
                PASS
            };
        }
        if youtube(site)
            && (any_host(
                target,
                &[
                    "googlevideo.com",
                    "ytimg.com",
                    "ggpht.com",
                    "youtube-nocookie.com",
                ],
            ) || matches!(
                target,
                "youtubei.googleapis.com"
                    | "youtube.googleapis.com"
                    | "accounts.google.com"
                    | "consent.google.com"
            ))
        {
            return PASS;
        }
        let mode = if self.cfg.compatibility.contains(site) {
            Mode::Basic
        } else {
            self.cfg.mode
        };
        let mut suffix = target;
        loop {
            if matches!(
                suffix,
                "doubleclick.net"
                    | "googlesyndication.com"
                    | "googleadservices.com"
                    | "adnxs.com"
                    | "adsrvr.org"
                    | "ads.yahoo.com"
                    | "adservice.google.com"
                    | "2mdn.net"
                    | "imasdk.googleapis.com"
                    | "fundingchoicesmessages.google.com"
                    | "moatads.com"
                    | "amazon-adsystem.com"
                    | "criteo.com"
                    | "taboola.com"
                    | "outbrain.com"
                    | "adsystem.com"
                    | "adform.net"
                    | "pubmatic.com"
                    | "rubiconproject.com"
                    | "openx.net"
                    | "casalemedia.com"
                    | "smartadserver.com"
                    | "yandexadexchange.net"
                    | "an.yandex.ru"
            ) {
                return AD;
            }
            if self.extra.ads.contains(suffix) {
                return [Some(Reason::ExtraAd); 2];
            }
            if self.lists.ads.contains(suffix) {
                return [Some(Reason::EasyAd); 2];
            }
            if mode != Mode::Basic
                && matches!(
                    suffix,
                    "google-analytics.com"
                        | "googletagmanager.com"
                        | "mc.yandex.ru"
                        | "hotjar.com"
                        | "clarity.ms"
                        | "scorecardresearch.com"
                )
            {
                return TRACKER;
            }
            if mode != Mode::Basic && self.extra.trackers.contains(suffix) {
                return [Some(Reason::ExtraTracker); 2];
            }
            if mode != Mode::Basic && self.lists.tracking.contains(suffix) {
                return [Some(Reason::EasyTracker); 2];
            }
            let Some((_, rest)) = suffix.split_once('.') else {
                break;
            };
            suffix = rest;
        }
        if mode == Mode::Strict {
            // Restrict tracking beacons without breaking third-party scripts or API calls.
            let tracking = any_host(
                target,
                &[
                    "fullstory.com",
                    "mouseflow.com",
                    "smartlook.com",
                    "logrocket.io",
                    "sessioncam.com",
                ],
            );
            [tracking.then_some(Reason::Tracker), Some(Reason::Tracker)]
        } else {
            PASS
        }
    }
    #[cfg(test)]
    fn classify(&self, pg: &mut Page, target: &str, path: &str,
                ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Option<Reason> {
        if !self.enabled(&pg.host) { return None; }
        self.classify_enabled(pg, target, path, ctx)
    }
    // Cache host decisions per page & generation; path rules and exceptions stay live.
    // The request handler already checked this site's exception and pause
    // sets before reading the URL from WebView2. Keep one check per request.
    fn classify_enabled(
        &self,
        pg: &mut Page,
        target: &str,
        path: &str,
        ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    ) -> Option<Reason> {
        pg.ensure_site_meta();
        if self.ad_path_known(pg.is_youtube && !self.cfg.youtube_off, target, path) {
            return Some(Reason::Ad);
        }
        if pg.host == target || challenge_host(target) {
            return None;
        }
        // This also covers players embedded on a different site. Never put a
        // path exception in the host cache, even on a subsequent cache hit.
        if path == "/videoplayback"
            && host_is(target, "googlevideo.com")
            && matches!(
                ctx,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
            )
        {
            return None;
        }
        let player_resource = match ctx {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => {
                path.starts_with("/embed/") && youtube(target)
            }
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => {
                path.starts_with("/s/player/") && youtube(target)
            }
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
            | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => {
                matches!(path, "/youtubei/v1/player" | "/api/timedtext") && youtube(target)
            }
            _ => false,
        };
        if player_resource
            || (ctx != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING
                && path.starts_with("/recaptcha/")
                && matches!(
                    target,
                    "www.google.com"
                        | "www.recaptcha.net"
                        | "www.gstatic.com"
                        | "recaptcha.google.com"
                ))
        {
            return None;
        }
        // Some embedded players require this SDK to initialize. Only the
        // bootstrap script is allowed, and only with explicit site opt-in.
        if target == "imasdk.googleapis.com"
            && ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
            && path == "/js/sdkloader/ima3.js"
            && self.cfg.compatibility.contains(&pg.host)
        {
            return None;
        }
        if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT && self.cross_site_popunder(pg, target) {
            return Some(Reason::ClickScript);
        }
        let reason = self.cached_decision(pg, target, ctx)?;
        if matches!(reason, Reason::EasyAd | Reason::EasyTracker)
            && self.extra.fixes(&pg.host, target, path, ctx)
        {
            return None;
        }
        Some(reason)
    }
    fn cached_decision(
        &self,
        pg: &mut Page,
        target: &str,
        ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    ) -> Option<Reason> {
        if pg.generation != self.generation {
            pg.decisions.clear();
            pg.order.clear();
            pg.last = None;
            pg.generation = self.generation;
        }
        let slot = usize::from(ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING);
        if let Some((last_host, hit)) = &pg.last {
            if &**last_host == target {
                return hit[slot];
            }
        }
        if let Some((key, &hit)) = pg.decisions.get_key_value(target) {
            pg.last = Some((Arc::clone(key), hit));
            return hit[slot];
        }
        let hit = self.evaluate_host_tiers(&pg.host, &pg.site_root, target);
        if pg.decisions.len() >= 256 {
            while pg.decisions.len() >= 256 {
                let Some(oldest) = pg.order.pop_front() else {
                    pg.decisions.clear();
                    break;
                };
                pg.decisions.remove(&oldest);
            }
        }
        let key: Arc<str> = Arc::from(target);
        pg.order.push_back(Arc::clone(&key));
        pg.decisions.insert(Arc::clone(&key), hit);
        pg.last = Some((key, hit));
        hit[slot]
    }
    #[cfg(test)]
    fn request(
        &self,
        pg: &mut Page,
        target: &str,
        path: &str,
        ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    ) -> bool {
        self.classify(pg, target, path, ctx).is_some()
    }
    #[cfg(test)]
    fn block(&self, site: &str, target: &str, context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> bool {
        if !self.enabled(site) {
            return false;
        }
        let slot = usize::from(context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING);
        self.evaluate_host_tiers(site, root_domain(site), target)[slot].is_some()
    }
}
type Shared = Rc<RefCell<Rules>>;
pub struct Engine {
    pub rules: Shared,
    updates: feed::Updates,
    rx: Option<mpsc::Receiver<(Lists, &'static str)>>,
    status: &'static str,
    started: bool,
}
impl Engine {
    pub fn deferred(cfg: Config) -> Self {
        let rules = Rc::new(RefCell::new(Rules {
            cfg,
            ..Default::default()
        }));
        Self {
            updates: feed::Updates::deferred(),
            rules,
            rx: None,
            status: "Встроенные правила",
            started: false,
        }
    }
    pub fn start_background(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let file = path().join(CACHE);
            let fresh = file
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age < Duration::from_secs(604800));
            let cached = std::fs::read(file)
                .ok()
                .and_then(|b| serde_json::from_slice::<Lists>(&b).ok());
            if let Some(l) = cached {
                let _ = tx.send((l, "Списки из кеша"));
                if fresh {
                    return;
                }
            }
            if let Some(l) = download() {
                let label = if write_json(CACHE, &l).is_ok() {
                    "Списки обновлены"
                } else {
                    "Кеш не сохранён"
                };
                let _ = tx.send((l, label));
            }
        });
        self.rx = Some(rx);
        self.updates.start(&self.rules, true);
    }
    pub fn poll(&mut self) {
        self.start_background();
        self.updates.poll(&self.rules);
        if let Some(rx) = &self.rx {
            while let Ok((l, s)) = rx.try_recv() {
                let mut rules = self.rules.borrow_mut();
                rules.lists = l;
                rules.generation += 1;
                self.status = s;
            }
        }
    }
    pub fn enabled(&self, t: &Tab) -> bool {
        self.rules.borrow().enabled(&t.page.borrow().host)
    }
    fn refresh_styles(&self, t: &Tab) {
        if let Some(v) = &t.web {
            let site = t.page.borrow();
            if site.host.is_empty() {
                return;
            }
            let styles = self.rules.borrow().styles(&site.host);
            drop(site);
            let _ = v.evaluate_script(styles.unwrap_or(CLEAR));
        }
    }
}
fn cookies(view: &WebView, page: State, on: bool) {
    let args = HSTRING::from(format!(r#"{{"enableThirdPartyCookieRestriction":{on}}}"#));
    let p = page.clone();
    unsafe {
        if view
            .webview()
            .CallDevToolsProtocolMethod(
                w!("Network.setCookieControls"),
                &args,
                &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
                    p.borrow_mut().cookie_error = result.is_err();
                    Ok(())
                })),
            )
            .is_err()
        {
            page.borrow_mut().cookie_error = true;
        }
    }
}
pub fn attach(view: &WebView, h: HWND, page: State, rules: Shared) -> windows::core::Result<()> {
    let wv = view.webview();
    let env = view.environment();
    let mut token = 0;
    if rules.borrow().cfg.cookies {
        cookies(view, page.clone(), true)
    }
    unsafe {
        let p = page.clone();
        let r = rules.clone();
        let current = page.clone();
        let config = rules.clone();
        wv.cast::<ICoreWebView2_2>()?.add_DOMContentLoaded(
            &webview2_com::DOMContentLoadedEventHandler::create(Box::new(move |sender, _| {
                let styles = config.borrow().styles(&current.borrow().host);
                if let (Some(script), Some(view)) = (styles, sender) {
                    view.ExecuteScript(
                        &HSTRING::from(script),
                        None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                    )?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        wv.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    a.SetHandled(true)?;
                    let mut user = Default::default();
                    a.IsUserInitiated(&mut user)?;
                    let mut uri = PWSTR::null();
                    a.Uri(&mut uri)?;
                    let url = take_pwstr(uri);
                    let mut pg = p.borrow_mut();
                    let target = host(&url).unwrap_or_default();
                    if let Some(reason) = r.borrow().popup(&pg, &target, user.as_bool()) {
                        let name = if target.is_empty() {
                            "Без домена"
                        } else {
                            &target
                        };
                        pg.record(Arc::from(name), reason, "Окно")
                    } else if allowed(&url) || extensions::is_extension_url(&url) {
                        send(h, Event::Open(url))
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        if let Ok(v) = wv.cast::<ICoreWebView2_22>() {
            v.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("http*://*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?;
        } else {
            wv.AddWebResourceRequestedFilter(
                w!("http*://*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            )?;
        }
        wv.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, a| {
                let t0 = trace_enabled().then(Instant::now);
                let Some(a) = a else { return Ok(()) };
                let mut context = Default::default();
                a.ResourceContext(&mut context)?;
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT {
                    if let Some(t) = t0 {
                        TRACE_CALLS.fetch_add(1, Ordering::Relaxed);
                        TRACE_FONT_SKIP.fetch_add(1, Ordering::Relaxed);
                        TRACE_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    }
                    return Ok(());
                }
                let r = rules.borrow();
                let mut pg = page.borrow_mut();
                if !r.enabled(&pg.host) {
                    if let Some(t) = t0 {
                        TRACE_CALLS.fetch_add(1, Ordering::Relaxed);
                        TRACE_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    }
                    return Ok(());
                }
                let req = a.Request()?;
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && !is_frame_dest(&req) {
                    if let Some(t) = t0 {
                        TRACE_CALLS.fetch_add(1, Ordering::Relaxed);
                        TRACE_DOC_SKIP.fetch_add(1, Ordering::Relaxed);
                        TRACE_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
                    }
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                req.Uri(&mut uri)?;
                let (blocked, manifest) = with_request_path(uri, |raw| {
                    let is_manifest = raw
                        .rsplit('/')
                        .next()
                        .is_some_and(|seg| {
                            seg.len() >= 4
                                && (seg.get(seg.len().saturating_sub(5)..).is_some_and(|s| s.eq_ignore_ascii_case(".m3u8"))
                                    || seg.get(seg.len().saturating_sub(4)..).is_some_and(|s| s.eq_ignore_ascii_case(".mpd")))
                        });
                    let res = fast_host_path(raw).and_then(|(host_raw, path)| {
                        let mut lower_buf = [0u8; 256];
                        let has_upper = host_raw.bytes().any(|b| b.is_ascii_uppercase());
                        let owned;
                        let target: &str = if !has_upper {
                            host_raw
                        } else if host_raw.len() <= lower_buf.len() {
                            for (dst, &src) in lower_buf.iter_mut().zip(host_raw.as_bytes()) {
                                *dst = src.to_ascii_lowercase();
                            }
                            std::str::from_utf8(&lower_buf[..host_raw.len()]).unwrap_or(host_raw)
                        } else {
                            owned = host_raw.to_ascii_lowercase();
                            &owned
                        };
                        r.classify_enabled(&mut pg, target, path, context)
                            .map(|reason| (Arc::from(target), reason))
                    });
                    let manifest = if res.is_none() && is_manifest {
                        Some(String::from_utf16_lossy(pwstr_slice(uri)))
                    } else {
                        None
                    };
                    (res, manifest)
                });
                if let Some(m) = manifest {
                    pg.last_manifest = Some(m);
                }
                if let Some((host_name, reason)) = blocked {
                    let res = env.CreateWebResourceResponse(
                        None::<&windows::Win32::System::Com::IStream>,
                        403,
                        w!("Blocked by Avello Shield"),
                        w!("Cache-Control: no-store"),
                    )?;
                    a.SetResponse(&res)?;
                    pg.record(host_name, reason, resource_kind(context));
                    if t0.is_some() {
                        TRACE_BLOCKED.fetch_add(1, Ordering::Relaxed);
                    }
                }
                if let Some(t) = t0 {
                    TRACE_CALLS.fetch_add(1, Ordering::Relaxed);
                    TRACE_NS.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}
struct CoTaskGuard(PWSTR);
impl Drop for CoTaskGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(self.0.as_ptr() as *const _);
            }
        }
    }
}

unsafe fn pwstr_slice<'a>(p: PWSTR) -> &'a [u16] {
    if p.is_null() {
        return &[];
    }
    let mut len = 0usize;
    while *p.0.add(len) != 0 {
        len += 1;
    }
    std::slice::from_raw_parts(p.0, len)
}

// Shield never matches the query or fragment. Stop before long signed
// media parameters instead of transcoding the entire URL for each segment.
unsafe fn with_request_path<R>(p: PWSTR, f: impl FnOnce(&str) -> R) -> R {
    let _guard = CoTaskGuard(p);
    if p.is_null() {
        return f("");
    }
    let mut len = 0;
    while !matches!(*p.0.add(len), 0 | 0x3f | 0x23) {
        len += 1;
    }
    let wide = std::slice::from_raw_parts(p.0, len);
    let mut ascii = [0u8; 512];
    if wide.len() <= ascii.len() && wide.iter().all(|&c| c < 0x80) {
        for (dst, &src) in ascii.iter_mut().zip(wide.iter()) {
            *dst = src as u8;
        }
        let s = std::str::from_utf8_unchecked(&ascii[..wide.len()]);
        f(s)
    } else {
        let s = String::from_utf16_lossy(wide);
        f(&s)
    }
}

unsafe fn is_frame_dest(req: &ICoreWebView2WebResourceRequest) -> bool {
    let Ok(headers) = req.Headers() else {
        return false;
    };
    let mut dest = PWSTR::null();
    if headers.GetHeader(w!("Sec-Fetch-Dest"), &mut dest).is_err() {
        return false;
    }
    let _guard = CoTaskGuard(dest);
    let wide = pwstr_slice(dest);
    wide == [
        b'i' as u16,
        b'f' as u16,
        b'r' as u16,
        b'a' as u16,
        b'm' as u16,
        b'e' as u16,
    ] || wide
        == [
            b'f' as u16,
            b'r' as u16,
            b'a' as u16,
            b'm' as u16,
            b'e' as u16,
        ]
}

mod feed;
mod panel;
#[cfg(test)]
mod tests;
pub use panel::{Action, Row};

#[test]
#[ignore = "Downloads both public lists"]
fn live_lists() {
    let lists = download().unwrap();
    println!("ads {}, tracking {}", lists.ads.len(), lists.tracking.len());
}

#[test]
fn challenge_and_video_compatibility() {
    let mut r = Rules::default();
    r.cfg.mode = Mode::Strict;
    let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    r.lists.tracking.insert("cloudflare.com".into());
    r.lists.ads.insert("googlevideo.com".into());
    assert!(!r.block("example.org", "challenges.cloudflare.com", script));
    assert!(!r.block(
        "www.youtube.com",
        "rr2.googlevideo.com",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
    ));
    assert!(r.block("example.org", "cdn.fullstory.com", script));
    assert!(r.block("example.org", "doubleclick.net", script));
    assert!(!r.block("example.org", "cdn.shopify.com", script));
}
#[test]
fn decisions() {
    let mut r = Rules::default();
    let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    assert!(r.block("example.com", "ad.doubleclick.net", script));
    assert!(!r.block("example.com", "fakedoubleclick.net", script));
    assert!(r.block("example.com", "google-analytics.com", script));
    r.cfg.mode = Mode::Basic;
    assert!(!r.block("example.com", "google-analytics.com", script));
    r.cfg.mode = Mode::Strict;
    assert!(!r.block("shop.example.co.uk", "cdn.example.co.uk", script));
    assert!(!r.block("shop.example.co.uk", "cdn.other.co.uk", script));
    assert!(!r.block(
        "shop.example.co.uk",
        "cdn.other.co.uk",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE
    ));
    r.cfg.exceptions.insert("shop.example.co.uk".into());
    assert!(!r.block("shop.example.co.uk", "doubleclick.net", script));
}

#[test]
fn basic_mode_blocks_youtube_ads() {
    let mut r = Rules::default();
    r.cfg.mode = Mode::Basic;
    r.lists.ads.insert("ads.example.net".into());
    let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    let xhr = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST;

    assert!(r.block("www.youtube.com", "googleads.g.doubleclick.net", xhr));
    assert!(r.block("www.youtube.com", "imasdk.googleapis.com", script));
    assert!(r.block("www.youtube.com", "s0.2mdn.net", script));
    assert!(r.block("www.youtube.com", "cdn.ads.example.net", xhr));
    assert!(!r.block("www.youtube.com", "www.google-analytics.com", script));

    assert!(r.ad_path("www.youtube.com", "www.youtube.com", "/pagead/interaction"));
    assert!(r.ad_path("www.youtube.com", "www.youtube.com", "/ptracking"));
    assert!(!r.ad_path(
        "www.youtube.com",
        "www.youtube.com",
        "/youtubei/v1/player/ad_break"
    ));
}

#[test]
fn strict_mode_allows_github_companion_assets() {
    let mut r = Rules::default();
    r.cfg.mode = Mode::Strict;
    let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    let xhr = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST;
    let ping = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING;

    assert!(!r.block("github.com", "github.githubassets.com", script));
    assert!(!r.block("github.com", "raw.githubusercontent.com", xhr));
    assert!(!r.block("github.com", "avatars.githubusercontent.com", script));

    assert!(r.block("github.com", "metrics.other.org", ping));
    assert!(r.block("github.com", "www.google-analytics.com", script));
    assert!(r.block("github.com", "ad.doubleclick.net", script));
    assert!(!r.block("github.com", "cdn.other.co.uk", script));
}

#[test]
fn fast_host_path_parsing() {
    assert_eq!(
        fast_host_path("https://example.com/a/b?x=1&y=2"),
        Some(("example.com", "/a/b"))
    );
    assert_eq!(
        fast_host_path("http://localhost:8080/path#frag"),
        Some(("localhost", "/path"))
    );
    assert_eq!(
        fast_host_path("https://SUB.Example.COM./p"),
        Some(("SUB.Example.COM", "/p"))
    );
    assert_eq!(
        fast_host_path("https://[::1]:8080/x"),
        Some(("[::1]", "/x"))
    );
    assert_eq!(
        fast_host_path("https://example.com"),
        Some(("example.com", "/"))
    );
    assert_eq!(fast_host_path("javascript:alert(1)"), None);
    assert_eq!(fast_host_path("data:text/plain,hi"), None);
}
#[cfg(test)]
pub fn verify_runtime(
    context: &mut WebContext,
    h: HWND,
    wait: impl Fn(&std::sync::atomic::AtomicBool),
) {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{
            atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
            Arc,
        },
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let counter = counter.clone();
            std::thread::spawn(move || {
                let mut stream = stream;
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut buf = [0; 4096];
                let Ok(n) = stream.read(&mut buf) else { return };
                let req = String::from_utf8_lossy(&buf[..n]);
                let (kind, body) = if req.starts_with("GET /ad.js") {
                    counter.fetch_add(1, SeqCst);
                    std::thread::sleep(Duration::from_millis(80));
                    ("application/javascript", "window.ad=true".to_string())
                } else {
                    ("text/html",format!("<!doctype html><title>fixture</title><script src='http://localhost:{port}/ad.js'></script>"))
                };
                let cache = if req.starts_with("GET /1 ") {
                    "private, max-age=60"
                } else {
                    "no-store"
                };
                let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nCache-Control: {cache}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len());
            });
        }
    });
    let page = State::default();
    let p = page.clone();
    let rules = Shared::default();
    rules.borrow_mut().lists.ads.insert("localhost".into());
    rules.borrow_mut().cfg.cookies = true;
    let media_key = passwords::random_nonce();
    let ready = Arc::new(AtomicBool::new(false));
    let flag = ready.clone();
    let view = WebViewBuilder::new_with_web_context(context)
        .with_additional_browser_args(WEB_ARGS)
        .with_visible(false)
        .with_browser_extensions_enabled(true)
        .with_initialization_script_for_main_only(media::script(&media_key), false)
        .with_navigation_handler(navigation_handler(p, rules.clone()))
        .with_on_page_load_handler(move |e, _| {
            flag.store(matches!(e, wry::PageLoadEvent::Finished), SeqCst)
        })
        .build_as_child(&Host(h))
        .unwrap();
    attach(&view, h, page.clone(), rules.clone()).unwrap();
    media::attach(&view, h, 1, media_key);
    for n in 0..8 {
        let exempt = n % 2 == 1;
        let mut r = rules.borrow_mut();
        r.cfg.exceptions.clear();
        r.paused.clear();
        if exempt && n < 4 {
            r.cfg.exceptions.insert("127.0.0.1".into());
        } else if exempt {
            assert!(r.toggle_pause("127.0.0.1"));
        }
        drop(r);
        ready.store(false, SeqCst);
        let start = Instant::now();
        load_url(&view, &page, &format!("http://127.0.0.1:{port}/{n}")).unwrap();
        wait(&ready);
        if n <= 1 {
            runtime_test::verify_source(&view, h, n == 0);
        }
        println!(
            "exempt={exempt} {:?} blocked={} hits={} cookie_error={}",
            start.elapsed(),
            page.borrow().count(),
            hits.load(SeqCst),
            page.borrow().cookie_error
        );
        assert_eq!(page.borrow().ads, u64::from(!exempt));
        let pg = page.borrow();
        assert_eq!(pg.log.len(), usize::from(!exempt));
        if !exempt {
            assert_eq!(&*pg.log[0].host, "localhost");
            assert_eq!(pg.log[0].reason, Reason::EasyAd);
            assert_eq!(pg.log[0].kind, "Скрипт");
        }
        assert_eq!(hits.load(SeqCst), (n + 1) / 2);
    }
    let eval = |script: &str| {
        let out = Arc::new(std::sync::Mutex::new(String::new()));
        let result = out.clone();
        // A cancelled navigation can finish while this script is still
        // queued. Only the callback for this evaluation may wake the test.
        let evaluated = Arc::new(AtomicBool::new(false));
        let done = evaluated.clone();
        view.evaluate_script_with_callback(script, move |v| {
            *result.lock().unwrap() = v;
            done.store(true, SeqCst)
        })
        .unwrap();
        wait(&evaluated);
        let value = out.lock().unwrap().clone();
        value
    };
    assert_eq!(
        eval("!!document.querySelector('style#avello-shield-style')"),
        "false"
    );
    eval(
        r#"document.body.innerHTML='<div data-ad-slot="test" id="article"><video></video></div><div data-ad-slot="test" id="ad"></div><iframe id="embed" src="about:blank?url=doubleclick.net/"></iframe>'"#,
    );
    eval(BANNERS);
    eval(BANNERS);
    assert_eq!(
        eval(
            r#"document.querySelectorAll('style#avello-shield-style').length===1 &&
        getComputedStyle(document.querySelector('#article')).display!=='none' &&
        getComputedStyle(document.querySelector('#embed')).display!=='none' &&
        getComputedStyle(document.querySelector('#ad')).display==='none'"#
        ),
        "true"
    );
    eval(CLEAR);
    assert_eq!(
        eval("getComputedStyle(document.querySelector('#ad')).display!=='none'"),
        "true"
    );
    eval(
        r#"document.body.innerHTML='<ytd-ad-slot-renderer>ad</ytd-ad-slot-renderer><div id="movie_player"><button class="ytp-skip-ad-button">Skip</button></div>';window.clicks=0;document.querySelector("button").onclick=()=>window.clicks++"#,
    );
    eval(&WITH_YOUTUBE.replace("location.hostname", "'www.youtube.com'"));
    assert_eq!(eval("getComputedStyle(document.querySelector('ytd-ad-slot-renderer')).display==='none' && clicks===0"),"true");
    eval("document.getElementById('movie_player').classList.add('ad-showing')");
    assert_eq!(eval("clicks"), "0");
    eval("document.getElementById('movie_player').remove();document.body.insertAdjacentHTML('beforeend','<div id=movie_player class=ad-showing><button class=ytp-skip-ad-button>Skip</button></div>');document.querySelector('button').onclick=()=>window.clicks++;document.dispatchEvent(new Event('yt-navigate-finish'))");
    assert_eq!(eval("clicks"), "0");
    eval(BANNERS);
    assert_eq!(
        eval("getComputedStyle(document.querySelector('ytd-ad-slot-renderer')).display!=='none'"),
        "true"
    );
    assert_eq!(
        eval("!!document.getElementById('avello-shield-style')"),
        "true"
    );
    if std::env::var_os("AVELLO_LIVE_CAPTCHA").is_some() {
        // Only load the public widget scripts into the disposable test page.
        // No site keys, form submissions or interaction with a challenge.
        {
            let mut r = rules.borrow_mut();
            r.paused.clear();
            r.cfg.mode = Mode::Strict;
            r.lists.ads.extend(
                [
                    "cloudflare.com",
                    "hcaptcha.com",
                    "www.google.com",
                    "www.gstatic.com",
                ]
                .map(String::from),
            );
            r.generation += 1;
        }
        eval(
            r#"window.widgets = {};
            for (const [name, url] of Object.entries({
              turnstile: 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit',
              grecaptcha: 'https://www.google.com/recaptcha/api.js?render=explicit',
              hcaptcha: 'https://js.hcaptcha.com/1/api.js?render=explicit&recaptchacompat=off'
            })) {
                const s = document.createElement('script');
                s.src = url;
                s.onerror = () => widgets[name] = 'error';
                s.onload = () => widgets[name] = 'loaded';
                document.head.appendChild(s);
            }"#,
        );
        let check = "['turnstile','grecaptcha','hcaptcha'].every(n=>widgets[n]==='loaded' && typeof window[n]?.render==='function')";
        for _ in 0..50 {
            if eval(check) == "true" {
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        println!(
            "Widget scripts {} blocked={:?}",
            eval("window.widgets"),
            page.borrow().domains
        );
        assert_eq!(eval(check), "true");
        assert_eq!(page.borrow().count(), 0);
    }
    // A page-initiated same-tab redirect must leave the original document
    // and its journal intact. Keep this test independent of live ad networks.
    let sample = br#"{"format":1,"revision":1,"ads":[],"trackers":[],"popunders":["ads.invalid"],"fixes":{}}"#;
    {
        let mut r = rules.borrow_mut();
        r.paused.clear();
        r.extra = Arc::new(feed::Filters::parse(sample).unwrap());
        r.generation += 1;
    }
    eval("location.assign('https://ads.invalid/blocked?key=test')");
    for _ in 0..40 {
        if !page.borrow().log.is_empty() {
            break;
        }
        eval("document.readyState");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        page.borrow().log.back().map(|e| e.reason),
        Some(Reason::Redirect)
    );
    assert_eq!(eval("location.hostname"), "\"127.0.0.1\"");
    println!("Ad redirect cancelled, original document retained");
    if std::env::var_os("AVELLO_LIVE_YOUTUBE").is_some() {
        rules.borrow_mut().extra = Arc::default();
        view.set_visible(true).unwrap();
        unsafe {
            view.webview()
                .cast::<ICoreWebView2_8>()
                .unwrap()
                .SetIsMuted(true)
                .unwrap();
        }
        rules.borrow_mut().cfg.mode = Mode::Strict;
        rules.borrow_mut().lists = download().unwrap();
        ready.store(false, SeqCst);
        let start = Instant::now();
        view.load_url("https://www.youtube.com/watch?v=aqz-KE-bpKQ")
            .unwrap();
        wait(&ready);
        println!("filter navigation {}",eval("[document.title,location.hostname,document.readyState,!!document.getElementById('avello-youtube-filter')]"));
        for n in 0..35 {
            let timer = Arc::new(AtomicBool::new(false));
            let t = timer.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(550));
                t.store(true, SeqCst);
            });
            wait(&timer);
            let state = eval(
                r#"(()=>{let v=document.querySelector('#movie_player video');if(v?.paused){v.muted=true;v.play().catch(()=>{})}return [!!document.querySelector('#movie_player.ad-showing'),v?.currentTime,v?.duration,v?.readyState,document.visibilityState,document.querySelector('.ytp-error-content-wrap,yt-playability-error-supported-renderers')?.innerText?.slice(0,80)]})()"#,
            );
            if n % 3 == 0 {
                println!("video {state} blocked={:?}", page.borrow().domains)
            }
            if eval("!!document.querySelector('#movie_player:not(.ad-showing) video') && document.querySelector('#movie_player video').currentTime>2 && document.querySelector('#movie_player video').duration>600 && !!document.getElementById('avello-youtube-filter')") == "true" {
                let mut media = media::State::default();
                while let Some(event) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                    if let Event::Media(1, u) = event {
                        media.update(u);
                    }
                }
                println!("playing {state} after {:?}, {:?}", start.elapsed(), media.info());
                assert!(media.video() && media.protected());
                return;
            }
        }
        panic!("Live video did not start")
    }
}

#[test]
fn youtube_scope() {
    let mut r = Rules::default();
    let site = "www.youtube.com";
    for path in ["/api/stats/ads", "/pagead/interaction"] {
        assert!(r.ad_path(site, "youtube.com", path))
    }
    for path in [
        "/watch",
        "/youtubei/v1/player/ad_break",
        "/youtubei/v1/player",
        "/videoplayback",
        "/api/stats/watchtime",
    ] {
        assert!(!r.ad_path(site, site, path))
    }
    assert!(!r.ad_path(site, "notyoutube.com", "/pagead/a"));
    assert!(!r.ad_path("youtube.com.example", site, "/pagead/a"));
    r.cfg.youtube_off = true;
    assert!(!r.ad_path(site, site, "/pagead/a"));
    r.cfg.youtube_off = false;
    r.cfg.exceptions.insert(site.into());
    assert!(!r.ad_path(site, site, "/pagead/a"));
}

#[test]
fn cached_decisions() {
    let mut r = Rules::default();
    let page = State::default();
    navigate(&page, "https://www.youtube.com/watch", &r);
    let image = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE;
    let xhr = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST;
    {
        let mut p = page.borrow_mut();
        let target = "cdn.example.com";
        assert!(!r.request(&mut p, target, "/", image));
        assert!(!r.request(&mut p, target, "/more", xhr));
        assert_eq!(p.decisions.len(), 1);
        r.lists.ads.insert(target.into());
        r.generation += 1;
        assert!(r.request(&mut p, target, "/more", xhr));
        r.cfg.exceptions.insert("www.youtube.com".into());
        assert!(!r.request(&mut p, target, "/", image));
        r.cfg.exceptions.clear();
        r.cfg.mode = Mode::Strict;
        r.generation += 1;
        assert!(!r.request(&mut p, "example.org", "/", image));
        assert!(!r.request(&mut p, "example.org", "/", xhr));
        assert!(!r.request(&mut p, "a.googlevideo.com", "/videoplayback", xhr));
        assert!(!r.request(&mut p, "a.googlevideo.com", "/other", xhr));
        r.lists.ads.insert("example.org".into());
        r.generation += 1;
        assert!(r.request(
            &mut p,
            "a.googlevideo.com.example.org",
            "/videoplayback",
            xhr
        ));
        assert_eq!(r.request(&mut p, "www.youtube.com", "/watch", xhr), false);
        assert!(r.request(&mut p, "www.youtube.com", "/pagead/a", xhr));
        // Strict mode must block PING even to same-party companion hosts, while allowing subdomains of the site.
        let ping = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING;
        let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
        drop(p);
        navigate(&page, "https://github.com/repo", &r);
        let mut p = page.borrow_mut();
        assert!(!r.request(&mut p, "github.githubassets.com", "/a.js", script));
        assert!(r.request(&mut p, "github.githubassets.com", "/metrics", ping));
        assert!(!r.request(&mut p, "gist.github.com", "/ping", ping));
        for i in 0..400 {
            r.request(&mut p, &format!("cdn{i}.example.net"), "/", image);
        }
        assert!(p.decisions.len() <= 256);
        assert!(p.order.len() <= 256);
    }
    navigate(&page, "https://example.com", &r);
    assert!(page.borrow().decisions.is_empty());
}

#[test]
#[ignore = "Local timing comparison"]
fn decision_cost() {
    use std::hint::black_box;
    let mut pg = Page {
        host: "www.youtube.com".into(),
        ..Default::default()
    };
    let r = Rules::default();
    let hosts = [
        "i.ytimg.com",
        "www.youtube.com",
        "fonts.gstatic.com",
        "googleads.g.doubleclick.net",
        "www.google.com",
    ];
    for cached in [false, true] {
        let start = Instant::now();
        let mut blocked = 0;
        for _ in 0..20000 {
            for target in hosts {
                let t = black_box(target);
                let ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE;
                let deny = if cached {
                    r.request(&mut pg, t, "/image", ctx)
                } else {
                    r.ad_path(&pg.host, t, "/image") || r.block(&pg.host, t, ctx)
                };
                blocked += usize::from(deny);
            }
        }
        assert_eq!(blocked, 20000);
        println!("100k decisions cached={cached} {:?}", start.elapsed());
    }
    // Strict mode comparison (miss vs cached, 100k decisions)
    let mut strict_rules = Rules::default();
    strict_rules.cfg.mode = Mode::Strict;
    for i in 0..1000 {
        strict_rules
            .lists
            .ads
            .insert(format!("ad{i}.tracker.example"));
        strict_rules
            .lists
            .tracking
            .insert(format!("trk{i}.metrics.example"));
    }
    pg = Page::from_host("github.com".into(), false);
    for cached in [false, true] {
        let start = Instant::now();
        let mut blocked = 0;
        let strict_hosts = [
            "github.githubassets.com",
            "avatars.githubusercontent.com",
            "googleads.g.doubleclick.net",
            "trk42.metrics.example",
            "cdn.thirdparty.net",
        ];
        for _ in 0..20000 {
            for target in strict_hosts {
                let t = black_box(target);
                let ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
                let deny = if cached {
                    strict_rules.request(&mut pg, t, "/bundle.js", ctx)
                } else {
                    strict_rules.ad_path(&pg.host, t, "/bundle.js")
                        || strict_rules.block(&pg.host, t, ctx)
                };
                blocked += usize::from(deny);
            }
        }
        // Two known ad/tracking hosts per iteration. Unknown CDN scripts are allowed.
        assert_eq!(blocked, 40000);
        println!(
            "100k strict decisions cached={cached} {:?}",
            start.elapsed()
        );
    }
}

#[test]
fn player_popunder_is_not_a_media_rule() {
    let mut r = Rules::default();
    let mut pg = Page::from_host("movie.example".into(), false);
    let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    let (host, path) = fast_host_path("https://goatsbat.com/strong/strong.js?v=1").unwrap();
    assert!(!r.request(
        &mut pg,
        host,
        "/film.mp4",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA
    ));
    assert!(r.request(&mut pg, host, "/surface/money.js", script));
    assert!(r.request(&mut pg, host, path, script));
    assert!(!r.request(&mut pg, host, path, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA));
    assert!(!r.request(&mut pg, "cdn.example", path, script));
    r.cfg.exceptions.insert(pg.host.clone());
    assert!(!r.request(&mut pg, host, path, script));
}
