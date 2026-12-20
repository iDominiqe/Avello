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
        if let Some(info) = parse(&text, prefix) {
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
}
