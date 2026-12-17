use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::mpsc,
    time::Duration,
};
use webview2_com::{
    take_pwstr, CallDevToolsProtocolMethodCompletedHandler, NewWindowRequestedEventHandler,
    WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PWSTR};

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
    count: u64,
    domains: HashMap<String, u64>,
    cookie_error: bool,
    generation: u64,
    decisions: HashMap<String, [bool; 2]>,
}
pub type State = Rc<RefCell<Page>>;
impl Page {
    fn record(&mut self, name: String) {
        self.count += 1;
        if self.domains.len() < 100 || self.domains.contains_key(&name) {
            *self.domains.entry(name).or_default() += 1;
        }
    }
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
    *p = Page {
        host,
        cookie_error: p.cookie_error,
        ..Default::default()
    };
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
fn same_party(site: &str, target: &str) -> bool {
    if root_domain(site) == root_domain(target) {
        return true;
    }
    const GROUPS: [(&[&str], &[&str]); 13] = [
        (
            &["github.com", "github.io"],
            &["githubassets.com", "githubusercontent.com", "githubstatus.com"],
        ),
        (
            &["youtube.com", "youtu.be", "youtube-nocookie.com"],
            &["ytimg.com", "ggpht.com", "gstatic.com", "googleusercontent.com"],
        ),
        (
            &["google.com"],
            &["gstatic.com", "googleusercontent.com", "ggpht.com", "googleapis.com"],
        ),
        (&["wikipedia.org"], &["wikimedia.org"]),
        (&["reddit.com"], &["redditstatic.com", "redditmedia.com"]),
        (&["x.com", "twitter.com"], &["twimg.com"]),
        (&["twitch.tv"], &["ttvnw.net", "jtvnw.net"]),
        (&["discord.com"], &["discordapp.com", "discordapp.net", "discord.gg"]),
        (&["vk.com"], &["userapi.com", "vk-cdn.net", "vk-portal.net"]),
        (&["stackoverflow.com", "stackexchange.com"], &["sstatic.net"]),
        (&["steampowered.com", "steamcommunity.com"], &["steamstatic.com"]),
        (&["microsoft.com", "live.com"], &["msecnd.net", "msftauth.net", "msauth.net"]),
        (&["telegram.org"], &["cdn-telegram.org", "t.me"]),
    ];
    GROUPS
        .iter()
        .any(|(sites, cdns)| any_host(site, sites) && any_host(target, cdns))
}
impl Rules {
    fn yt(&self, site: &str) -> bool {
        youtube(site) && self.enabled(site) && !self.cfg.youtube_off
    }
    fn ad_path(&self, site: &str, target: &str, path: &str) -> bool {
        self.yt(site)
            && youtube(target)
            && (path.starts_with("/pagead/")
                || path.starts_with("/ptracking")
                || path.starts_with("/pcs/activeview")
                || matches!(
                    path,
                    "/api/stats/ads"
                        | "/api/stats/atr"
                        | "/youtubei/v1/player/ad_break"
                        | "/youtubei/v1/ad_break"
                        | "/get_midroll_info"
                ))
    }
    fn enabled(&self, site: &str) -> bool {
        !site.is_empty() && !self.cfg.exceptions.contains(site)
    }
    // Cache only host decisions. Path-specific rules and exceptions must stay live.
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
        if self.ad_path(&pg.host, target, path) {
            return true;
        }
        if pg.host == target {
            return false;
        }
        if youtube(&pg.host)
            && target.ends_with(".googlevideo.com")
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
            pg.generation = self.generation;
        }
        let strict = self.cfg.mode == Mode::Strict
            && matches!(
                ctx,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING
            );
        if let Some(hit) = pg.decisions.get(target) {
            return hit[strict as usize];
        }
        let normal = self.block(&pg.host, target, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE);
        let active = normal
            || (self.cfg.mode == Mode::Strict
                && self.block(&pg.host, target, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT));
        if pg.decisions.len() >= 256 {
            pg.decisions.clear()
        }
        pg.decisions.insert(target.to_owned(), [normal, active]);
        normal || (strict && active)
    }
    fn block(&self, site: &str, target: &str, context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> bool {
        if !self.enabled(site) || site == target || root_domain(site) == root_domain(target) {
            return false;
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
                return true;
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
                return true;
            }
            let Some((_, rest)) = suffix.split_once('.') else {
                break;
            };
            suffix = rest;
        }
        if self.cfg.mode == Mode::Strict
            && matches!(
                context,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                    | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING
            )
        {
            return context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING || !same_party(site, target);
        }
        false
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
                let Some(a) = a else { return Ok(()) };
                if !rules.borrow().enabled(&page.borrow().host) {
                    return Ok(());
                }
                let mut context = Default::default();
                a.ResourceContext(&mut context)?;
                let req = a.Request()?;
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    let mut dest = PWSTR::null();
                    if req
                        .Headers()?
                        .GetHeader(w!("Sec-Fetch-Dest"), &mut dest)
                        .is_err()
                        || !matches!(take_pwstr(dest).as_str(), "iframe" | "frame")
                    {
                        return Ok(());
                    }
                }
                let mut uri = PWSTR::null();
                req.Uri(&mut uri)?;
                let raw = take_pwstr(uri);
                // Query strings can be very large for video segments and are never matched.
                let address = raw.split(['?', '#']).next().unwrap_or_default();
                let Ok(url) = url::Url::parse(address) else {
                    return Ok(());
                };
                if !matches!(url.scheme(), "http" | "https") {
                    return Ok(());
                }
                let Some(target) = url.host_str().map(|s| s.trim_end_matches('.')) else {
                    return Ok(());
                };
                let blocked =
                    rules
                        .borrow()
                        .request(&mut page.borrow_mut(), target, url.path(), context);
                if blocked {
                    let res = env.CreateWebResourceResponse(
                        None::<&windows::Win32::System::Com::IStream>,
                        403,
                        w!("Blocked by Avello Shield"),
                        w!("Cache-Control: no-store"),
                    )?;
                    a.SetResponse(&res)?;
                    page.borrow_mut().record(target.to_owned())
                }
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}
impl Browser {
    pub fn shield_rows(&self) -> Vec<(String, bool)> {
        let p = self.current().page.borrow();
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
        let host = self.current().page.borrow().host.clone();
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
                if let Some(v) = &self.current().web {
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
    assert!(r.block("shop.example.co.uk", "cdn.other.co.uk", script));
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
    assert!(r.ad_path(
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
    assert!(r.block("github.com", "cdn.other.co.uk", script));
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
                let _=write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len());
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
    assert_eq!(eval("clicks"), "1");
    eval("document.getElementById('movie_player').remove();document.body.insertAdjacentHTML('beforeend','<div id=movie_player class=ad-showing><button class=ytp-skip-ad-button>Skip</button></div>');document.querySelector('button').onclick=()=>window.clicks++;document.dispatchEvent(new Event('yt-navigate-finish'))");
    assert_eq!(eval("clicks"), "2");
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
        "/youtubei/v1/player/ad_break",
        "/pagead/interaction",
    ] {
        assert!(r.ad_path(site, "youtube.com", path))
    }
    for path in [
        "/watch",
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
        assert!(r.request(&mut p, "example.org", "/", xhr));
        assert!(!r.request(&mut p, "a.googlevideo.com", "/videoplayback", xhr));
        assert!(r.request(&mut p, "a.googlevideo.com", "/other", xhr));
        assert!(r.request(
            &mut p,
            "a.googlevideo.com.example.org",
            "/videoplayback",
            xhr
        ));
        assert!(!r.request(&mut p, "www.youtube.com", "/watch", xhr));
        assert!(r.request(&mut p, "www.youtube.com", "/pagead/a", xhr));
        for i in 0..400 {
            r.request(&mut p, &format!("cdn{i}.example.net"), "/", image);
        }
        assert!(p.decisions.len() <= 256);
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
}
