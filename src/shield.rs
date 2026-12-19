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
    cookies: bool,
    #[serde(default)]
    youtube_off: bool,
}
#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
enum Mode {
    Basic,
    #[default]
    Balanced,
    Strict,
}
#[derive(Default)]
pub struct Page {
    host: String,
    site_root: String,
    is_youtube: bool,
    count: u64,
    domains: HashMap<String, u64>,
    cookie_error: bool,
    generation: u64,
    decisions: HashMap<Arc<str>, [bool; 3]>,
    order: VecDeque<Arc<str>>,
    last: Option<(Arc<str>, [bool; 3])>,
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
    fn record(&mut self, name: String) {
        self.count += 1;
        if self.domains.len() < 100 || self.domains.contains_key(&name) {
            *self.domains.entry(name).or_default() += 1;
        }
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
pub fn navigate(page: &State, s: &str) -> bool {
    let Some(host) = host(s) else {
        if s == "about:blank" || extensions::is_extension_url(s) {
            let mut p = page.borrow_mut();
            *p = Page {
                cookie_error: p.cookie_error,
                ..Default::default()
            };
            return true;
        }
        return false;
    };
    let mut p = page.borrow_mut();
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
    generation: u64,
}
const YOUTUBE: &str = include_str!("youtube.js");
const STOP: &str =
    "document.getElementById('avello-youtube-filter')?.dispatchEvent(new Event('avello-stop'))";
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
impl Rules {
    fn yt(&self, site: &str) -> bool {
        youtube(site) && self.enabled(site) && !self.cfg.youtube_off
    }
    fn ad_path_known(&self, yt_active: bool, target: &str, path: &str) -> bool {
        yt_active
            && youtube(target)
            && (path.starts_with("/pagead/")
                || path.starts_with("/ptracking")
                || path.starts_with("/pcs/activeview")
                || matches!(
                    path,
                    "/api/stats/ads"
                        | "/api/stats/atr"
                ))
    }
    #[cfg(test)]
    fn ad_path(&self, site: &str, target: &str, path: &str) -> bool {
        self.ad_path_known(self.yt(site), target, path)
    }
    fn enabled(&self, site: &str) -> bool {
        !site.is_empty() && !self.cfg.exceptions.contains(site)
    }
    fn decision_slot(&self, ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> usize {
        if self.cfg.mode != Mode::Strict {
            return 0;
        }
        match ctx {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
            | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => 1,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => 2,
            _ => 0,
        }
    }
    fn evaluate_host_tiers(&self, site: &str, site_root: &str, target: &str) -> [bool; 3] {
        if site == target || site_root == root_domain(target)
            || target=="challenges.cloudflare.com"
            || (youtube(site) && (any_host(target,&["googlevideo.com","ytimg.com","ggpht.com","youtube-nocookie.com"])
                || matches!(target,"youtubei.googleapis.com"|"youtube.googleapis.com"|"accounts.google.com"|"consent.google.com"))) {
            return [false, false, false];
        }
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
            ) || self.lists.ads.contains(suffix)
            {
                return [true, true, true];
            }
            if self.cfg.mode != Mode::Basic
                && (matches!(
                    suffix,
                    "google-analytics.com"
                        | "googletagmanager.com"
                        | "mc.yandex.ru"
                        | "hotjar.com"
                        | "clarity.ms"
                        | "scorecardresearch.com"
                ) || self.lists.tracking.contains(suffix))
            {
                return [true, true, true];
            }
            let Some((_, rest)) = suffix.split_once('.') else {
                break;
            };
            suffix = rest;
        }
        if self.cfg.mode == Mode::Strict {
            // Restrict tracking beacons without breaking third-party scripts or API calls.
            let tracking=any_host(target,&["fullstory.com","mouseflow.com","smartlook.com","logrocket.io","sessioncam.com"]);
            [tracking, tracking, true]
        } else {
            [false, false, false]
        }
    }
    // Cache host decisions per page & generation; path rules and exceptions stay live.
    fn request(
        &self,
        pg: &mut Page,
        target: &str,
        path: &str,
        ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    ) -> bool {
        if !self.enabled(&pg.host) {
            return false;
        }
        pg.ensure_site_meta();
        // This popunder consumes the play click and dereferences a denied popup.
        // The script rotates paths. Match before the host cache to leave media alone.
        if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
            && target == "goatsbat.com"
            && pg.site_root != target
        {
            return true;
        }
        if self.ad_path_known(pg.is_youtube && !self.cfg.youtube_off, target, path) {
            return true;
        }
        if pg.host == target || target=="challenges.cloudflare.com" {
            return false;
        }
        if pg.is_youtube
            && host_is(target,"googlevideo.com")
            && path == "/videoplayback"
            && matches!(
                ctx,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
            )
        {
            return false;
        }
        if pg.generation != self.generation {
            pg.decisions.clear();
            pg.order.clear();
            pg.last = None;
            pg.generation = self.generation;
        }
        let slot = self.decision_slot(ctx);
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
    fn block(&self, site: &str, target: &str, context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> bool {
        if !self.enabled(site) {
            return false;
        }
        let slot = self.decision_slot(context);
        self.evaluate_host_tiers(site, root_domain(site), target)[slot]
    }
}
type Shared = Rc<RefCell<Rules>>;
pub struct Engine {
    pub rules: Shared,
    rx: mpsc::Receiver<(Lists, &'static str)>,
    status: &'static str,
}
impl Engine {
    pub fn new(cfg: Config) -> Self {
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
        Self {
            rules: Rc::new(RefCell::new(Rules {
                cfg,
                ..Default::default()
            })),
            rx,
            status: "Встроенные + списки",
        }
    }
    pub fn poll(&mut self) {
        while let Ok((l, s)) = self.rx.try_recv() {
            let mut rules = self.rules.borrow_mut();
            rules.lists = l;
            rules.generation += 1;
            self.status = s;
        }
    }
    pub fn enabled(&self, t: &Tab) -> bool {
        self.rules.borrow().enabled(&t.page.borrow().host)
    }
    pub fn cosmetic(&self, t: &Tab) {
        if let Some(v) = &t.web {
            let site = t.page.borrow().host.clone();
            if youtube(&site) {
                let _ = v.evaluate_script(if self.rules.borrow().yt(&site) {
                    YOUTUBE
                } else {
                    STOP
                });
            }
            let _=v.evaluate_script(if self.enabled(t){r#"(()=>{if(document.head&&!document.getElementById('avello-shield-style')){const s=document.createElement('style');s.id='avello-shield-style';s.textContent='ins.adsbygoogle,[data-ad-slot],iframe[src*="doubleclick.net/"],div[id^="div-gpt-ad-"]{display:none!important}';document.head.appendChild(s)}})()"#}else{"document.querySelector('style#avello-shield-style')?.remove()"});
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
                if config.borrow().yt(&current.borrow().host) {
                    if let Some(view) = sender {
                        view.ExecuteScript(
                            &HSTRING::from(YOUTUBE),
                            None::<&ICoreWebView2ExecuteScriptCompletedHandler>,
                        )?;
                    }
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
                    if !user.as_bool() && r.borrow().enabled(&pg.host) {
                        pg.record(host(&url).unwrap_or_else(|| "Всплывающее окно".into()))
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
                let mut blocked_host: Option<String> = None;
                let blocked = with_pwstr(uri, |raw| {
                    let Some((host_raw, path)) = fast_host_path(raw) else {
                        return false;
                    };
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
                    let deny = r.request(&mut pg, target, path, context);
                    if deny {
                        blocked_host = Some(target.to_owned());
                    }
                    deny
                });
                if let Some(host_name) = blocked_host {
                    let res = env.CreateWebResourceResponse(
                        None::<&windows::Win32::System::Com::IStream>,
                        403,
                        w!("Blocked by Avello Shield"),
                        w!("Cache-Control: no-store"),
                    )?;
                    a.SetResponse(&res)?;
                    pg.record(host_name);
                    if t0.is_some() {
                        TRACE_BLOCKED.fetch_add(1, Ordering::Relaxed);
                    }
                }
                let _ = blocked;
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

unsafe fn with_pwstr<R>(p: PWSTR, f: impl FnOnce(&str) -> R) -> R {
    let _guard = CoTaskGuard(p);
    let wide = pwstr_slice(p);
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
    wide == [b'i' as u16, b'f' as u16, b'r' as u16, b'a' as u16, b'm' as u16, b'e' as u16]
        || wide == [b'f' as u16, b'r' as u16, b'a' as u16, b'm' as u16, b'e' as u16]
}

impl Browser {
    pub fn shield_rows(&self) -> Vec<(String, bool)> {
        let p = self.site_tab().page.borrow();
        let cfg = &self.prefs.shield;
        let mode = match cfg.mode {
            Mode::Basic => "Базовый",
            Mode::Balanced => "Сбалансированный",
            Mode::Strict => "Строгий",
        };
        let mut rows = vec![
            (
                if p.host.is_empty() {
                    "Откройте сайт".into()
                } else {
                    p.host.clone()
                },
                false,
            ),
            (
                if cfg.exceptions.contains(&p.host) {
                    "Включить на сайте"
                } else {
                    "Отключить на сайте"
                }
                .into(),
                !p.host.is_empty(),
            ),
            (format!("Режим · {mode}"), true),
            (
                if p.cookie_error {
                    "Сбой настройки cookies"
                } else if cfg.cookies {
                    "Сторонние cookies · блок."
                } else {
                    "Сторонние cookies · по умолч."
                }
                .into(),
                true,
            ),
            ("Обновить страницу".into(), !p.host.is_empty()),
            (
                if cfg.youtube_off {
                    "Фильтр YouTube · выкл."
                } else {
                    "Фильтр YouTube · вкл."
                }
                .into(),
                true,
            ),
            (
                format!("{} · {}", self.shield.status, {
                    let r = self.shield.rules.borrow();
                    r.lists.ads.len() + r.lists.tracking.len()
                }),
                false,
            ),
            (format!("Заблокировано · {}", p.count), false),
        ];
        let mut hosts: Vec<_> = p.domains.iter().collect();
        hosts.sort_by_key(|(name, n)| (std::cmp::Reverse(**n), *name));
        rows.extend(
            hosts
                .into_iter()
                .map(|(name, n)| (format!("{n}   {name}"), false)),
        );
        rows
    }
    pub fn shield_action(&mut self, i: usize) {
        let host = self.site_tab().page.borrow().host.clone();
        let cfg = &mut self.prefs.shield;
        match i {
            1 if !host.is_empty() => {
                if !cfg.exceptions.remove(&host) {
                    cfg.exceptions.insert(host);
                }
            }
            2 => {
                cfg.mode = match cfg.mode {
                    Mode::Basic => Mode::Balanced,
                    Mode::Balanced => Mode::Strict,
                    Mode::Strict => Mode::Basic,
                }
            }
            3 => {
                cfg.cookies = !cfg.cookies;
                for t in &self.tabs {
                    if let Some(v) = &t.web {
                        cookies(v, t.page.clone(), cfg.cookies)
                    }
                }
            }
            5 => cfg.youtube_off = !cfg.youtube_off,
            4 => {
                if let Some(v) = &self.site_tab().web {
                    let _ = v.reload();
                }
                return;
            }
            _ => return,
        }
        {
            let mut rules = self.shield.rules.borrow_mut();
            rules.cfg = cfg.clone();
            rules.generation += 1;
        }
        for t in &self.tabs {
            self.shield.cosmetic(t)
        }
        self.dirty = true;
        self.save();
        self.notify("Обновите страницу для применения")
    }
}
#[test]
#[ignore = "Downloads both public lists"]
fn live_lists() {
    let lists = download().unwrap();
    println!("ads {}, tracking {}", lists.ads.len(), lists.tracking.len());
}

#[test]
fn challenge_and_video_compatibility() {
    let mut r=Rules::default();
    r.cfg.mode=Mode::Strict;
    let script=COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    r.lists.tracking.insert("cloudflare.com".into());
    r.lists.ads.insert("googlevideo.com".into());
    assert!(!r.block("example.org","challenges.cloudflare.com",script));
    assert!(!r.block("www.youtube.com","rr2.googlevideo.com",COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH));
    assert!(r.block("example.org","cdn.fullstory.com",script));
    assert!(r.block("example.org","doubleclick.net",script));
    assert!(!r.block("example.org","cdn.shopify.com",script));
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
                let cache = if req.starts_with("GET /1 ") { "private, max-age=60" } else { "no-store" };
                let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nCache-Control: {cache}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len());
            });
        }
    });
    let page = State::default();
    let p = page.clone();
    let rules = Shared::default();
    rules.borrow_mut().lists.ads.insert("localhost".into());
    rules.borrow_mut().cfg.cookies = true;
    let ready = Arc::new(AtomicBool::new(false));
    let flag = ready.clone();
    let view = WebViewBuilder::new_with_web_context(context)
        .with_additional_browser_args(WEB_ARGS)
        .with_visible(false)
        .with_browser_extensions_enabled(true)
        .with_navigation_handler(move |s| navigate(&p, &s))
        .with_on_page_load_handler(move |e, _| {
            flag.store(matches!(e, wry::PageLoadEvent::Finished), SeqCst)
        })
        .build_as_child(&Host(h))
        .unwrap();
    attach(&view, h, page.clone(), rules.clone()).unwrap();
    for n in 0..8 {
        let exempt = n % 2 == 1;
        if exempt {
            rules.borrow_mut().cfg.exceptions.insert("127.0.0.1".into());
        } else {
            rules.borrow_mut().cfg.exceptions.clear();
        }
        ready.store(false, SeqCst);
        let start = Instant::now();
        view.load_url(&format!("http://127.0.0.1:{port}/{n}"))
            .unwrap();
        wait(&ready);
        if n <= 1 {
            runtime_test::verify_source(&view, h, n == 0);
        }
        println!(
            "exempt={exempt} {:?} blocked={} hits={} cookie_error={}",
            start.elapsed(),
            page.borrow().count,
            hits.load(SeqCst),
            page.borrow().cookie_error
        );
        assert_eq!(page.borrow().count, u64::from(!exempt));
        assert_eq!(hits.load(SeqCst), (n + 1) / 2);
    }
    let eval = |script: &str| {
        let out = Arc::new(std::sync::Mutex::new(String::new()));
        let result = out.clone();
        let done = ready.clone();
        ready.store(false, SeqCst);
        view.evaluate_script_with_callback(script, move |v| {
            *result.lock().unwrap() = v;
            done.store(true, SeqCst)
        })
        .unwrap();
        wait(&ready);
        let value = out.lock().unwrap().clone();
        value
    };
    eval(
        r#"document.body.innerHTML='<ytd-ad-slot-renderer>ad</ytd-ad-slot-renderer><div id="movie_player"><button class="ytp-skip-ad-button">Skip</button></div>';window.clicks=0;document.querySelector("button").onclick=()=>window.clicks++"#,
    );
    eval(&YOUTUBE.replace("location.hostname", "'www.youtube.com'"));
    assert_eq!(eval("getComputedStyle(document.querySelector('ytd-ad-slot-renderer')).display==='none' && clicks===0"),"true");
    eval("document.getElementById('movie_player').classList.add('ad-showing')");
    assert_eq!(eval("clicks"), "0");
    eval("document.getElementById('movie_player').remove();document.body.insertAdjacentHTML('beforeend','<div id=movie_player class=ad-showing><button class=ytp-skip-ad-button>Skip</button></div>');document.querySelector('button').onclick=()=>window.clicks++;document.dispatchEvent(new Event('yt-navigate-finish'))");
    assert_eq!(eval("clicks"), "0");
    eval(STOP);
    assert_eq!(
        eval("getComputedStyle(document.querySelector('ytd-ad-slot-renderer')).display!=='none'"),
        "true"
    );
    if std::env::var_os("AVELLO_LIVE_YOUTUBE").is_some() {
        view.set_visible(true).unwrap();
        unsafe {
            view.webview()
                .cast::<ICoreWebView2_8>()
                .unwrap()
                .SetIsMuted(true)
                .unwrap();
        }
        rules.borrow_mut().cfg.mode=Mode::Strict;
        rules.borrow_mut().lists = download().unwrap();
        ready.store(false, SeqCst);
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
            if eval("!!document.querySelector('#movie_player:not(.ad-showing) video') && document.querySelector('#movie_player video').currentTime>2 && !!document.getElementById('avello-youtube-filter')")== "true"{assert_eq!(eval("!!document.getElementById('avello-youtube-filter')"),"true");println!("playing {state}");return}
        }
        panic!("Live video did not start")
    }
}

#[test]
fn youtube_scope() {
    let mut r = Rules::default();
    let site = "www.youtube.com";
    for path in [
        "/api/stats/ads",
        "/pagead/interaction",
    ] {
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
    navigate(&page, "https://www.youtube.com/watch");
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
        r.generation+=1;
        assert!(r.request(
            &mut p,
            "a.googlevideo.com.example.org",
            "/videoplayback",
            xhr
        ));
        assert_eq!(
            r.request(&mut p, "www.youtube.com", "/watch", xhr),
            false
        );
        assert!(r.request(&mut p, "www.youtube.com", "/pagead/a", xhr));
        // Strict mode must block PING even to same-party companion hosts, while allowing subdomains of the site.
        let ping = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING;
        let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
        drop(p);
        navigate(&page, "https://github.com/repo");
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
    navigate(&page, "https://example.com");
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
        strict_rules.lists.ads.insert(format!("ad{i}.tracker.example"));
        strict_rules.lists.tracking.insert(format!("trk{i}.metrics.example"));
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
        println!("100k strict decisions cached={cached} {:?}", start.elapsed());
    }
}

#[test]
fn player_popunder_is_not_a_media_rule() {
    let mut r = Rules::default();
    let mut pg = Page::from_host("movie.example".into(), false);
    let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
    let (host, path) = fast_host_path("https://goatsbat.com/strong/strong.js?v=1").unwrap();
    assert!(!r.request(&mut pg, host, "/film.mp4", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA));
    assert!(r.request(&mut pg, host, "/surface/money.js", script));
    assert!(r.request(&mut pg, host, path, script));
    assert!(!r.request(&mut pg, host, path, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA));
    assert!(!r.request(&mut pg, "cdn.example", path, script));
    r.cfg.exceptions.insert(pg.host.clone());
    assert!(!r.request(&mut pg, host, path, script));
}
