use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use webview2_com::{
    take_pwstr, FrameChildFrameCreatedEventHandler, FrameCreatedEventHandler,
    FrameDestroyedEventHandler, FrameWebMessageReceivedEventHandler,
    WebMessageReceivedEventHandler,
};
use windows::core::{Interface, HSTRING, PWSTR};

pub mod full;
mod mini;
pub use mini::Mini;
#[cfg(test)]
mod tests;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Control {
    Panel,
    Prev,
    Next,
    Switch,
    Seek(i32),
    Toggle,
    Volume(u8),
    Mute,
    Download,
    Float,
    Auto,
    Dismiss,
    Resize,
}

#[derive(Clone, Debug, Default, serde::Deserialize, PartialEq, Eq)]
pub struct Info {
    pub video: bool,
    pub active: bool,
    pub wait: bool,
    pub muted: bool,
    pub volume: u8,
    pub at: u32,
    pub duration: u32,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub drops: u32,
    pub code: u8,
    pub fit: bool,
    pub visible: bool,
}
impl Info {
    pub fn diagnostic(&self) -> &'static str {
        match self.code {
            1 => "Воспроизведение прервано",
            2 => "Ошибка сети · проверьте подключение",
            3 => "Ошибка декодирования аудио или видео",
            4 => "Недоступный источник или неподдерживаемый формат",
            5 => "Буферизация больше 8 с · проверьте соединение",
            6 => "Откройте вкладку и запустите плеер на сайте",
            7 => "Мини-плеер недоступен на этой странице",
            _ if self.wait => "Буферизация…",
            _ if self.active => "Воспроизводится",
            _ => "На паузе",
        }
    }
    fn auto_eligible(&self) -> bool {
        self.video && self.active && self.fit && self.visible && !self.wait && self.code == 0
    }
}
pub fn time(seconds: u32) -> String {
    if seconds < 3600 {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    } else {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}

pub struct Update {
    frame: u64,
    target: Option<ICoreWebView2Frame2>,
    info: Option<Info>,
}
impl Update {
    fn clear(frame: u64) -> Self {
        Self {
            frame,
            target: None,
            info: None,
        }
    }
}

struct Source {
    frame: u64,
    target: Option<ICoreWebView2Frame2>,
    info: Info,
}
#[derive(Default)]
pub struct State {
    sources: Vec<Source>,
    pub floating: Option<u64>,
}
impl State {
    fn best(&self) -> Option<&Source> {
        self.sources.iter().max_by_key(|s| {
            (
                Some(s.frame) == self.floating,
                s.info.active,
                s.info.visible,
                s.frame == 0,
            )
        })
    }
    pub fn info(&self) -> Option<&Info> {
        self.best().map(|s| &s.info)
    }
    pub fn playing(&self) -> bool {
        self.sources.iter().any(|s| s.info.active)
    }
    pub fn protected(&self) -> bool {
        self.floating.is_some() || self.playing()
    }
    pub fn video(&self) -> bool {
        self.sources.iter().any(|s| s.info.video && s.info.active)
    }
    pub(super) fn update(&mut self, u: Update) {
        self.sources.retain(|s| s.frame != u.frame);
        if let Some(info) = u.info {
            if self.sources.len() < 32 {
                self.sources.push(Source {
                    frame: u.frame,
                    target: u.target,
                    info,
                });
            }
        }
    }
}

pub fn script(prefix: &str) -> String {
    include_str!("media.js").replace("__AV_MEDIA__", &serde_json::to_string(prefix).unwrap())
}

#[derive(Clone, Debug, Default, serde::Deserialize, PartialEq, Eq)]
pub struct DownloadReq {
    pub kind: String,
    pub url: String,
    pub filename: String,
    pub video: bool,
    #[serde(default)]
    pub page_url: String,
    #[serde(default)]
    pub fallback_url: String,
}

pub fn parse_download(text: &str, prefix: &str) -> Option<DownloadReq> {
    let payload = text.strip_prefix(prefix)?.strip_prefix("DL:")?;
    if payload.len() > 4096 {
        return None;
    }
    serde_json::from_str::<DownloadReq>(payload).ok()
}

pub fn safe_media_filename(raw: &str, video: bool) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = if trimmed.is_empty() {
        if video { "video" } else { "audio" }.to_string()
    } else {
        trimmed.chars().take(90).collect::<String>()
    };
    let lower = base.to_ascii_lowercase();
    let has_ext = [
        ".mp4", ".webm", ".mov", ".m4v", ".mkv", ".mp3", ".m4a", ".ogg", ".opus", ".wav", ".flac",
        ".aac",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext));
    if has_ext {
        base
    } else {
        format!("{base}{}", if video { ".mp4" } else { ".mp3" })
    }
}

fn parse(text: &str, prefix: &str) -> Option<Option<Info>> {
    let payload = text.strip_prefix(prefix)?;
    if payload.len() > 768 {
        return None;
    }
    let info: Option<Info> = serde_json::from_str(payload).ok()?;
    if info
        .as_ref()
        .is_some_and(|d| d.volume > 100 || d.code > 7 || (d.fit && !d.video))
    {
        return None;
    }
    Some(info)
}

fn receive(
    h: HWND,
    id: u64,
    prefix: &str,
    frame: u64,
    target: Option<ICoreWebView2Frame2>,
    args: Option<ICoreWebView2WebMessageReceivedEventArgs>,
) {
    let Some(args) = args else {
        return;
    };
    let mut raw = PWSTR::null();
    unsafe {
        if args.TryGetWebMessageAsString(&mut raw).is_err() {
            return;
        }
        let text = take_pwstr(raw);
        if let Some(dl) = parse_download(&text, prefix) {
            send(h, Event::MediaDownload(id, dl));
        } else if let Some(info) = parse(&text, prefix) {
            send(
                h,
                Event::Media(
                    id,
                    Update {
                        frame,
                        target,
                        info,
                    },
                ),
            );
        }
    }
}

unsafe fn hook_frame(frame: ICoreWebView2Frame, h: HWND, id: u64, prefix: Arc<String>) {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let key = SEQ.fetch_add(1, Ordering::Relaxed);
    let Ok(f) = frame.cast::<ICoreWebView2Frame2>() else {
        return;
    };
    let mut token = 0;
    let name = prefix.clone();
    let _ = f.add_WebMessageReceived(
        &FrameWebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
            if let Some(target) = sender.and_then(|s| s.cast::<ICoreWebView2Frame2>().ok()) {
                receive(h, id, &name, key, Some(target), args);
            }
            Ok(())
        })),
        &mut token,
    );
    let _ = frame.add_Destroyed(
        &FrameDestroyedEventHandler::create(Box::new(move |_, _| {
            send(h, Event::Media(id, Update::clear(key)));
            Ok(())
        })),
        &mut token,
    );
    if let Ok(f) = frame.cast::<ICoreWebView2Frame7>() {
        let _ = f.add_FrameCreated(
            &FrameChildFrameCreatedEventHandler::create(Box::new(move |_, args| {
                if let Some(child) = args.and_then(|a| a.Frame().ok()) {
                    hook_frame(child, h, id, prefix.clone());
                }
                Ok(())
            })),
            &mut token,
        );
    }
}
pub fn attach(v: &WebView, h: HWND, id: u64, prefix: String) {
    let prefix = Arc::new(prefix);
    let name = prefix.clone();
    unsafe {
        let mut token = 0;
        let _ = v.webview().add_ContainsFullScreenElementChanged(
            &webview2_com::ContainsFullScreenElementChangedEventHandler::create(Box::new(
                move |view, _| {
                    if let Some(view) = view {
                        let mut on = Default::default();
                        if view.ContainsFullScreenElement(&mut on).is_ok() {
                            send(h, Event::Full(id, on.as_bool()));
                        }
                    }
                    Ok(())
                },
            )),
            &mut token,
        );
        let _ = v.webview().add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                receive(h, id, &name, 0, None, args);
                Ok(())
            })),
            &mut token,
        );
        if let Ok(core) = v.webview().cast::<ICoreWebView2_4>() {
            let _ = core.add_FrameCreated(
                &FrameCreatedEventHandler::create(Box::new(move |_, args| {
                    if let Some(frame) = args.and_then(|a| a.Frame().ok()) {
                        hook_frame(frame, h, id, prefix.clone());
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }
}
fn post(
    view: &WebView,
    target: Option<&ICoreWebView2Frame2>,
    op: &str,
    value: i32,
    key: &str,
) -> bool {
    let msg = HSTRING::from(
        serde_json::json!({"channel":"avello.media","op":op,"value":value,"key":key}).to_string(),
    );
    unsafe {
        match target {
            Some(f) => f.PostWebMessageAsJson(&msg),
            None => view.webview().PostWebMessageAsJson(&msg),
        }
        .is_ok()
    }
}

impl Tab {
    pub fn has_media(&self) -> bool {
        self.web.is_some() && (self.media.info().is_some() || self.audible || self.muted)
    }
    fn command(&self, op: &str, value: i32) -> bool {
        let Some(view) = &self.web else {
            return false;
        };
        let Some(s) = self.media.best() else {
            return false;
        };
        post(view, s.target.as_ref(), op, value, "")
    }
    fn player_action(&mut self, a: Control) -> bool {
        match a {
            Control::Toggle => self.command("toggle", 0),
            Control::Seek(seconds) => self.command("seek", seconds),
            Control::Download => self.command("download", 0),
            Control::Volume(v) => {
                if v > 0 && self.muted {
                    self.player_action(Control::Mute);
                }
                self.command("volume", i32::from(v.min(100)))
            }
            Control::Mute => {
                let silent = self
                    .media
                    .info()
                    .filter(|s| s.muted || s.volume == 0)
                    .map(|s| if s.volume == 0 { 50 } else { s.volume });
                if !self.muted {
                    if let Some(level) = silent {
                        return self.command("volume", i32::from(level));
                    }
                }
                if self
                    .web
                    .as_ref()
                    .is_some_and(|v| web::set_muted(v, !self.muted))
                {
                    self.muted = !self.muted;
                    if !self.muted {
                        if let Some(level) = silent {
                            self.command("volume", i32::from(level));
                        }
                    }
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }
}

fn default_downloads_dir(view: &WebView) -> std::path::PathBuf {
    let mut dl_dir = None;
    unsafe {
        if let Ok(v13) = view.webview().cast::<ICoreWebView2_13>() {
            if let Ok(prof) = v13.Profile() {
                let mut p = PWSTR::null();
                if prof.DefaultDownloadFolderPath(&mut p).is_ok() && !p.is_null() {
                    let s = take_pwstr(p);
                    if !s.is_empty() {
                        dl_dir = Some(std::path::PathBuf::from(s));
                    }
                }
            }
        }
    }
    dl_dir
        .or_else(|| {
            std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Downloads"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("Downloads"))
}

fn spawn_media_download(
    h: HWND,
    url: String,
    cookies: String,
    referer: String,
    dest: std::path::PathBuf,
    threads: usize,
    limiter: std::sync::Arc<downloads::Limiter>,
) {
    let hwnd_raw = h as isize;
    std::thread::spawn(move || {
        let res = downloads::start_media_download(&url, &cookies, &referer, dest, threads, limiter);
        send(hwnd_raw as HWND, Event::MediaDownloadReady(res));
    });
}

fn format_cookie_header(list: &ICoreWebView2CookieList) -> String {
    let mut hdr = String::new();
    let mut cnt = 0u32;
    if unsafe { list.Count(&mut cnt) }.is_err() {
        return hdr;
    }
    for idx in 0..cnt {
        let Ok(c) = (unsafe { list.GetValueAtIndex(idx) }) else {
            continue;
        };
        let mut n = PWSTR::null();
        let mut v = PWSTR::null();
        if unsafe { c.Name(&mut n).is_ok() && c.Value(&mut v).is_ok() } {
            let name = take_pwstr(n);
            let val = take_pwstr(v);
            if !hdr.is_empty() {
                hdr.push_str("; ");
            }
            hdr.push_str(&name);
            hdr.push('=');
            hdr.push_str(&val);
        }
    }
    hdr
}

pub(crate) fn is_feed_root_url(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw) else {
        return false;
    };
    let host = u
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    let path = u.path().trim_matches('/');
    let feed_host = matches!(
        host.as_str(),
        "reddit.com" | "old.reddit.com" | "x.com" | "twitter.com" | "instagram.com" | "tiktok.com" | "youtube.com" | "m.youtube.com"
    );
    feed_host && (path.is_empty() || matches!(path, "home" | "popular" | "all" | "explore" | "following" | "feed"))
}

pub(crate) fn select_stream_targets(
    primary: Option<String>,
    fallback: Option<String>,
) -> (Option<String>, Option<String>) {
    match (primary, fallback) {
        (Some(p), Some(f)) if is_feed_root_url(&p) => (Some(f), None),
        (Some(p), _) if is_feed_root_url(&p) => (None, None),
        (Some(p), Some(f)) if p != f => (Some(p), Some(f)),
        (Some(p), _) => (Some(p), None),
        (None, Some(f)) => (Some(f), None),
        (None, None) => (None, None),
    }
}

impl Browser {
    pub fn selected_media(&self) -> Option<&Tab> {
        self.tabs.iter().filter(|t| t.has_media()).max_by_key(|t| {
            (
                self.popup.media_id == Some(t.id),
                t.media.playing() || t.audible,
                self.current().id == t.id,
                t.media.info().is_some(),
            )
        })
    }
    pub fn refresh_media(&mut self) {
        if self.popup.media {
            if let Some(t) = self.selected_media() {
                let _ = t.command("stats", 0);
                self.popup.media_id = Some(t.id);
            } else {
                self.popup.media_id = None;
            }
            unsafe {
                InvalidateRect(self.popup.window, null(), 0);
            }
        }
    }
    pub fn media_update(&mut self, id: u64, u: Update) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id && t.web.is_some()) else {
            return;
        };
        let t = &mut self.tabs[i];
        let before = (t.media.playing(), t.media.video(), t.has_media());
        let end = t.media.floating == Some(u.frame)
            && u.info.as_ref().is_none_or(|v| v.code == 7 || !v.video);
        t.media.update(u);
        let after = (t.media.playing(), t.media.video(), t.has_media());
        if before.0 != after.0 {
            t.idle = Instant::now();
            t.probe = None;
            if after.0 {
                if t.asleep || t.pending {
                    t.wake();
                }
                t.memory_target(false);
            }
        }
        if end {
            self.close_mini();
        }
        if before != after || end {
            self.redraw_hover();
        }
        if self.popup.media {
            unsafe {
                InvalidateRect(self.popup.window, null(), 0);
            }
        }
        if let Some(m) = self.mini.as_ref().filter(|m| m.id == id) {
            unsafe {
                InvalidateRect(m.window, null(), 0);
            }
        }
    }
    pub fn media_action(&mut self, a: Control) {
        use Control::*;
        if a == Panel {
            let visible = self.popup.media;
            self.hide_popup();
            if !visible {
                unsafe {
                    SetFocus(self.h);
                }
                self.popup.media = true;
                self.position_popup();
                self.refresh_media();
                unsafe {
                    SetCapture(self.popup.window);
                }
            }
            return;
        }
        if a == Auto {
            self.prefs.auto_pip = !self.prefs.auto_pip;
            self.dirty = true;
            self.save();
            self.refresh_media();
            return;
        }
        let Some(id) = self.selected_media().map(|t| t.id) else {
            return;
        };
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        match a {
            Prev | Next => {
                let tabs: Vec<_> = self
                    .tabs
                    .iter()
                    .filter(|t| t.has_media())
                    .map(|t| t.id)
                    .collect();
                let at = tabs.iter().position(|&v| v == id).unwrap_or(0);
                self.popup.media_id =
                    Some(tabs[(at + if a == Next { 1 } else { tabs.len() - 1 }) % tabs.len()]);
            }
            Switch => {
                self.hide_popup();
                self.activate(i);
            }
            Float => {
                self.hide_popup();
                if self.tabs[i].media.floating.is_some() {
                    self.activate(i);
                } else if self.split.is_some_and(|pair| pair.has(id)) {
                    self.notify("Сначала отключите разделение окна");
                } else if self.open_mini(i) {
                    if i == self.active {
                        self.new_tab();
                    }
                } else {
                    self.notify("Мини-плеер недоступен для этого видео");
                }
            }
            _ => {
                if !self.tabs[i].player_action(a) {
                    self.notify("Управление доступно в плеере сайта");
                }
            }
        }
        self.refresh_media();
    }

    pub fn on_media_download(&mut self, id: u64, req: DownloadReq) {
        match req.kind.as_str() {
            "none" => self.notify("Медиа не найдено"),
            "stream" => {
                let Some(t) = self.tabs.iter().find(|t| t.id == id) else {
                    return;
                };
                let Some(view) = t.web.as_ref() else {
                    return;
                };
                let primary = if allowed(&req.page_url) {
                    Some(req.page_url.clone())
                } else if allowed(&t.url) {
                    Some(t.url.clone())
                } else {
                    None
                };
                let sniffed = t.page.borrow().last_manifest.clone().filter(|u| allowed(u));
                let fallback = allowed(&req.fallback_url)
                    .then(|| req.fallback_url.clone())
                    .or(sniffed);
                let (target_url, fallback_url) = select_stream_targets(primary, fallback);
                let Some(target_url) = target_url else {
                    self.notify("Откройте пост или страницу с видео перед скачиванием");
                    return;
                };
                let folder = default_downloads_dir(view);
                let title = if !req.filename.is_empty() {
                    req.filename
                } else {
                    t.title.clone()
                };
                let task = ytdlp::Task::start(target_url, fallback_url, title, req.video, folder);
                self.add_download(web::Download::stream(task));
            }
            "ok" => {}
            "http" => {
                let Some(t) = self.tabs.iter().find(|t| t.id == id) else {
                    return;
                };
                if !allowed(&req.url) {
                    self.notify("Недопустимый URL загрузки");
                    return;
                }
                let Some(view) = t.web.as_ref() else {
                    return;
                };
                let referer = if allowed(&t.url) {
                    t.url.clone()
                } else {
                    String::new()
                };
                let filename = safe_media_filename(&req.filename, req.video);
                let folder = default_downloads_dir(view);
                let dest = folder.join(filename);
                let url = req.url;
                let threads = self.prefs.valid_threads();
                let limiter = self.transfers.limiter.clone();
                let h = self.h;
                let mut dispatched = false;
                unsafe {
                    if let Ok(v2) = view.webview().cast::<ICoreWebView2_2>() {
                        if let Ok(mgr) = v2.CookieManager() {
                            let url_c = url.clone();
                            let referer_c = referer.clone();
                            let dest_c = dest.clone();
                            let limiter_c = limiter.clone();
                            dispatched = mgr
                                .GetCookies(
                                    &HSTRING::from(&url),
                                    &webview2_com::GetCookiesCompletedHandler::create(Box::new(
                                        move |res, list| {
                                            let hdr = if res.is_ok() {
                                                list.as_ref()
                                                    .map(format_cookie_header)
                                                    .unwrap_or_default()
                                            } else {
                                                String::new()
                                            };
                                            spawn_media_download(
                                                h,
                                                url_c.clone(),
                                                hdr,
                                                referer_c.clone(),
                                                dest_c.clone(),
                                                threads,
                                                limiter_c.clone(),
                                            );
                                            Ok(())
                                        },
                                    )),
                                )
                                .is_ok();
                        }
                    }
                }
                if !dispatched {
                    spawn_media_download(h, url, String::new(), referer, dest, threads, limiter);
                }
            }
            _ => {}
        }
    }

    pub fn on_media_download_ready(&mut self, res: Result<std::sync::Arc<downloads::Job>, String>) {
        match res {
            Ok(job) => self.add_download(web::Download::multi(job)),
            Err(err) => self.notify(&format!("Не удалось скачать медиа: {err}")),
        }
    }
}
