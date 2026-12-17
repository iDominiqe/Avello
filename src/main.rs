#![windows_subsystem = "windows"]
mod actions;
mod design;
mod policy;
mod profile;
mod resources;
#[cfg(test)]
mod runtime_test;
mod web;
use profile::*;
mod landscape;
mod paint;
use raw_window_handle::*;
use std::{
    cell::RefCell, collections::VecDeque, num::NonZeroIsize, path::PathBuf, ptr::*, time::Instant,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, Microsoft::Web::WebView2::Win32::*,
    SourceChangedEventHandler,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::{Com::*, LibraryLoader::*, SystemInformation::*},
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

const LINKS: [(&str, &str, u32); 5] = [
    ("Google", "https://www.google.com/", 0x4576de),
    ("YouTube", "https://www.youtube.com/", 0xe74555),
    ("GitHub", "https://github.com/", 0x403960),
    ("Pinterest", "https://www.pinterest.com/", 0xce2444),
    ("WordPress", "https://wordpress.org/themes/", 0x2284ae),
];
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn rgb(c: u32) -> u32 {
    (c >> 16) | (c & 0xff00) | ((c & 255) << 16)
}
fn path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join(
        if std::env::args().any(|s| s == "--test-profile") {
            "AvelloNative-QA02"
        } else {
            "AvelloNative"
        },
    )
}
fn allowed(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}
fn resolve(s: &str, engine: usize) -> String {
    let s = s.trim();
    if allowed(s) {
        return s.into();
    }
    let host = s
        .split('/')
        .next()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    if !s.chars().any(char::is_whitespace)
        && (host.contains('.') || host == "localhost" || s.starts_with("[::1]"))
    {
        let scheme = if host == "localhost" || host == "127.0.0.1" || s.starts_with("[::1]") {
            "http"
        } else {
            "https"
        };
        let u = format!("{scheme}://{s}");
        if allowed(&u) {
            return u;
        }
    }
    format!(
        "{}{}",
        ENGINES[engine].1,
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("q", s)
            .finish()
    )
}
struct Host(HWND);
impl HasWindowHandle for Host {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = Win32WindowHandle::new(
            NonZeroIsize::new(self.0 as isize).ok_or(HandleError::Unavailable)?,
        );
        Ok(unsafe { WindowHandle::borrow_raw(raw.into()) })
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct R(i32, i32, i32, i32);
impl R {
    fn has(self, x: i32, y: i32) -> bool {
        x >= self.0 && y >= self.1 && x < self.0 + self.2 && y < self.1 + self.3
    }
    fn bounds(self) -> wry::Rect {
        wry::Rect {
            position: wry::dpi::PhysicalPosition::new(self.0, self.1).into(),
            size: wry::dpi::PhysicalSize::new(self.2.max(1) as u32, self.3.max(1) as u32).into(),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum A {
    #[default]
    None,
    New,
    Close(usize),
    Select(usize),
    Cycle(bool),
    Back,
    Forward,
    Reload,
    Home,
    Focus,
    Enter,
    Escape,
    Min,
    Max,
    Quit,
    Theme,
    Panel(u8),
    Mark,
    Link(usize),
    Item(usize),
    Zoom(i32),
    Drag,
    Menu(Option<usize>),
    Undo,
    Pin(usize),
    Duplicate(usize),
    Release(usize, bool),
    Protect(usize),
    Option(usize),
    Download(usize, bool),
}
enum Event {
    Act(A),
    Open(String),
    Background(String),
    Title(u64, String),
    Source(u64),
    Busy(u64, bool),
    Resize,
    Hover(i32, i32),
    Blur,
    Scroll(i32),
    Tick,
    Suspended(u64),
    Capture(u64),
    Checked(u64, Instant, bool),
    RendererExited(u64),
    Favicon(u64),
    Icon(u64, String, web::Icon),
    Download(ICoreWebView2DownloadOperation),
    DropTab(usize, usize),
}
thread_local! {
 static QUEUE:RefCell<VecDeque<Event>>=RefCell::new(VecDeque::new());
 static APP:RefCell<Option<Browser>>=const{RefCell::new(None)};
}
fn send(h: HWND, e: Event) {
    QUEUE.with(|q| q.borrow_mut().push_back(e));
    unsafe {
        PostMessageW(h, WM_APP + 1, 0, 0);
    }
}
fn shortcut(key: u32) -> A {
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
    let alt = unsafe { GetKeyState(VK_MENU as i32) < 0 };
    if ctrl {
        match key {
            76 => A::Focus,
            84 if shift => A::Undo,
            74 => A::Panel(4),
            188 => A::Panel(5),
            84 => A::New,
            87 => A::Close(usize::MAX),
            82 => A::Reload,
            68 => A::Mark,
            72 => A::Panel(2),
            9 => A::Cycle(shift),
            49..=57 => A::Select(key as usize - 49),
            187 | 107 => A::Zoom(1),
            189 | 109 => A::Zoom(-1),
            48 => A::Zoom(0),
            _ => A::None,
        }
    } else {
        match key {
            27 if shift => A::Panel(6),
            116 => A::Reload,
            37 if alt => A::Back,
            39 if alt => A::Forward,
            36 if alt => A::Home,
            _ => A::None,
        }
    }
}
struct Tab {
    id: u64,
    title: String,
    url: String,
    web: Option<WebView>,
    busy: bool,
    idle: Instant,
    visited: bool,
    capture: bool,
    probe: Option<Instant>,
    pending: bool,
    asleep: bool,
    last_crash: Option<Instant>,
    pinned: bool,
    icon: Option<web::Icon>,
    zoom: i32,
}
impl Tab {
    fn blank(id: u64) -> Self {
        Self {
            id,
            title: "Новая вкладка".into(),
            url: String::new(),
            web: None,
            busy: false,
            idle: Instant::now(),
            visited: false,
            capture: false,
            probe: None,
            pending: false,
            asleep: false,
            last_crash: None,
            pinned: false,
            icon: None,
            zoom: 10,
        }
    }
}
type Links = Vec<(String, String)>;
struct Browser {
    h: HWND,
    edit: HWND,
    font: HFONT,
    motion: design::Motion,
    monitor: resources::Monitor,
    scale: f32,
    w: i32,
    hgt: i32,
    area: R,
    tabs: Vec<Tab>,
    active: usize,
    next: u64,
    context: WebContext,
    regions: Vec<(R, A)>,
    hover: A,
    panel: u8,
    offset: usize,
    prefs: Prefs,
    dirty: bool,
    closed: VecDeque<(Saved, usize)>,
    downloads: Vec<web::Download>,
    drag: Option<usize>,
    history: Links,
    marks: Links,
    scene: Vec<u32>,
    launching: bool,
    message: String,
    until: Option<Instant>,
    minute: u16,
    first: Instant,
}
impl Browser {
    fn current(&self) -> &Tab {
        &self.tabs[self.active]
    }
    fn px(&self, x: i32) -> i32 {
        (x as f32 * self.scale).round() as i32
    }
    fn at(&self, x: i32, y: i32) -> A {
        self.regions
            .iter()
            .rev()
            .find(|(r, _)| r.has(x, y))
            .map_or(A::None, |v| v.1)
    }
    fn items(&self) -> &Links {
        if self.panel == 1 {
            &self.marks
        } else {
            &self.history
        }
    }
    fn notify(&mut self, s: &str) {
        self.message = s.into();
        self.until = Some(Instant::now() + std::time::Duration::from_secs(3))
    }
    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
    }
    fn address(&self) {
        unsafe {
            SetWindowTextW(self.edit, wide(&self.current().url).as_ptr());
        }
    }
    fn layout(&mut self, force: bool) {
        unsafe {
            let mut r = RECT::default();
            GetClientRect(self.h, &mut r);
            if r.right < 1 || r.bottom < 1 {
                return;
            }
            let scale = GetDpiForWindow(self.h) as f32 / 96.;
            if self.scale != scale || self.font.is_null() {
                self.scale = scale;
                let new = paint::font(self.px(14), 400, "Segoe UI");
                SendMessageW(self.edit, WM_SETFONT, new as usize, 1);
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = new;
            }
            self.w = (r.right as f32 / scale).round() as i32;
            self.hgt = (r.bottom as f32 / scale).round() as i32;
            let x = self.px(if self.panel == 0 { 60 } else { 304 });
            let y = self.px(98);
            let area = R(
                x,
                y,
                (r.right - x - self.px(10)).max(1),
                (r.bottom - y - self.px(10)).max(1),
            );
            MoveWindow(
                self.edit,
                self.px(199),
                self.px(61),
                r.right - self.px(301),
                self.px(22),
                1,
            );
            if area != self.area || force {
                self.area = area;
                if let Some(web) = &self.current().web {
                    let _ = web.set_bounds(area.bounds());
                    let mut child = windows::Win32::Foundation::HWND::default();
                    if web.controller().ParentWindow(&mut child).is_ok()
                        && GetParent(child.0) == self.h
                    {
                        let d = self.px(28);
                        let clip = CreateRoundRectRgn(0, 0, area.2 + 1, area.3 + 1, d, d);
                        if SetWindowRgn(child.0, clip, 1) == 0 {
                            DeleteObject(clip);
                        }
                    }
                }
            }
        }
    }
    fn activate(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        unsafe {
            SetFocus(self.h);
        }
        if i != self.active {
            self.tabs[self.active].idle = Instant::now();
            if let Some(v) = &self.current().web {
                let _ = v.set_visible(false);
                if self.prefs.saver && !self.prefs.protected(&self.current().url) {
                    let _ = v.set_memory_usage_level(wry::MemoryUsageLevel::Low);
                }
            }
        }
        if self.active != i {
            self.motion.start(self.h, self.prefs.motion, false)
        }
        self.active = i;
        self.tabs[i].visited = true;
        self.tabs[i].wake();
        if self.current().web.is_none() && allowed(&self.current().url) {
            let url = self.current().url.clone();
            self.address();
            self.navigate(url);
            return;
        }
        self.layout(true);
        self.address();
        if let Some(v) = &self.current().web {
            let _ = v.set_memory_usage_level(wry::MemoryUsageLevel::Normal);
            let _ = v.set_visible(true);
            let _ = v.focus();
        }
    }
    fn new_tab(&mut self) {
        self.next += 1;
        self.tabs.push(Tab {
            zoom: self.prefs.zoom,
            ..Tab::blank(self.next)
        });
        self.activate(self.tabs.len() - 1);
    }
    fn navigate(&mut self, url: String) {
        if !allowed(&url) {
            return;
        }
        unsafe {
            SetFocus(self.h);
        }
        if let Some(v) = &self.current().web {
            if v.load_url(&url).is_err() {
                self.notify("Не удалось открыть адрес")
            } else {
                let _ = v.focus();
            }
            return;
        }
        self.create_view(self.active, url);
    }
    fn create_view(&mut self, index: usize, url: String) {
        let h = self.h;
        let id = self.tabs[index].id;
        let env = self
            .tabs
            .iter()
            .find_map(|t| t.web.as_ref().map(|v| v.environment()));
        let mut builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_bounds(self.area.bounds())
            .with_visible(false)
            .with_initialization_script(include_str!("guard.js"))
            .with_url(&url)
            .with_navigation_handler(|s| allowed(&s) || s == "about:blank")
            .with_new_window_req_handler(move |s, _| {
                if allowed(&s) {
                    send(h, Event::Open(s))
                }
                wry::NewWindowResponse::Deny
            })
            .with_document_title_changed_handler(move |s| send(h, Event::Title(id, s)))
            .with_on_page_load_handler(move |e, _| {
                send(h, Event::Busy(id, matches!(e, wry::PageLoadEvent::Started)))
            });
        if let Some(env) = env {
            builder = builder.with_environment(env);
        }
        let view = match builder.build_as_child(&Host(h)) {
            Ok(v) => v,
            Err(e) => {
                self.notify(&format!("WebView2: {e}"));
                return;
            }
        };
        unsafe {
            let mut token = 0;
            let _ = view.webview().add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |_, _| {
                    send(h, Event::Source(id));
                    Ok(())
                })),
                &mut token,
            );
            let _ = view.controller().add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut key = 0;
                        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                        args.VirtualKey(&mut key)?;
                        args.KeyEventKind(&mut kind)?;
                        if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                        {
                            let a = shortcut(key);
                            if a != A::None {
                                args.SetHandled(true)?;
                                send(h, Event::Act(a));
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        web::attach(&view, h, id);
        let t = &mut self.tabs[index];
        t.url = url;
        t.busy = true;
        if t.zoom != 10 {
            let _ = view.zoom(t.zoom as f64 / 10.);
        }
        if index != self.active && self.prefs.saver && !self.prefs.protected(&t.url) {
            let _ = view.set_memory_usage_level(wry::MemoryUsageLevel::Low);
        }
        t.web = Some(view);
        if index == self.active {
            self.activate(index);
        }
    }

    fn theme(&mut self) {
        unsafe {
            design::set_theme(&self.prefs);
            let dark = (!self.prefs.light) as i32;
            DwmSetWindowAttribute(self.h, 20, &dark as *const _ as _, 4);
            InvalidateRect(self.edit, null(), 1);
        }
    }
    fn field(&self) -> u32 {
        design::colors(&self.prefs).field
    }
    fn handle(&mut self, e: Event) {
        if matches!(
            e,
            Event::Act(_)
                | Event::Open(_)
                | Event::DropTab(..)
                | Event::Source(_)
                | Event::Title(..)
                | Event::Busy(..)
        ) {
            self.dirty = true
        }
        if matches!(e, Event::Act(A::Select(_)) | Event::Open(_)) {
            self.launching = false;
        }
        match e {
            Event::Background(url) => {
                self.next += 1;
                self.tabs.push(Tab {
                    zoom: self.prefs.zoom,
                    url: url.clone(),
                    ..Tab::blank(self.next)
                });
                self.create_view(self.tabs.len() - 1, url);
                self.dirty = true;
                return;
            }
            Event::RendererExited(id) => {
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                let t = &mut self.tabs[i];
                t.busy = false;
                t.asleep = false;
                t.pending = false;
                if i != self.active && allowed(&t.url) {
                    self.next += 1;
                    t.id = self.next;
                    t.web = None;
                } else if t.can_retry() && t.web.as_ref().is_some_and(|v| v.reload().is_ok()) {
                    self.notify("Сбой страницы · Перезагружаем");
                } else {
                    self.notify("Сбой страницы · Обновите через F5");
                }
            }
            Event::Capture(id) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    t.capture = true;
                    t.wake();
                }
            }
            Event::Checked(id, epoch, ok) => {
                if let Some((i, t)) = self.tabs.iter_mut().enumerate().find(|(_, t)| t.id == id) {
                    if epoch != t.idle {
                        return;
                    }
                    t.probe = None;
                    if i != self.active
                        && ok
                        && self.prefs.saver
                        && self.prefs.mode != policy::Mode::Fast
                        && !self.prefs.protected(&t.url)
                        && !self.downloads.iter().any(|d| d.running)
                        && t.suspend(self.h)
                    {
                        return;
                    }
                    t.idle = Instant::now();
                }
                return;
            }
            Event::Suspended(id) => {
                if let Some((i, t)) = self.tabs.iter_mut().enumerate().find(|(_, t)| t.id == id) {
                    t.pending = false;
                    if i == self.active
                        || t.pinned
                        || t.capture
                        || !self.prefs.saver
                        || self.prefs.protected(&t.url)
                        || t.busy
                        || self.downloads.iter().any(|d| d.running)
                    {
                        t.wake()
                    } else {
                        t.asleep = t.sleeping();
                        if !t.asleep {
                            t.idle = Instant::now()
                        }
                    }
                }
            }
            Event::DropTab(i, j) => reorder(&mut self.tabs, &mut self.active, i, j),
            Event::Download(op) => {
                self.downloads.insert(0, web::Download::new(op));
                self.notify("Загрузка начата   ·   Ctrl + J");
            }
            Event::Favicon(id) => {
                if self.prefs.icons {
                    if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                        web::request_icon(t, self.h)
                    }
                }
                return;
            }
            Event::Icon(id, url, icon) => {
                if self.prefs.icons {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.url == url) {
                        t.icon = Some(icon)
                    }
                }
            }
            Event::Act(a) => self.act(a),
            Event::Open(u) => {
                if self.current().web.is_some()
                    || !self.current().url.is_empty()
                    || self.current().pinned
                {
                    self.new_tab();
                }
                self.navigate(u);
            }
            Event::Blur => {
                if unsafe { GetFocus() } != self.edit {
                    self.address();
                }
            }
            Event::Scroll(lines) => {
                let len = match self.panel {
                    0 => return,
                    3 => self.tabs.len(),
                    4 => self.downloads.len(),
                    5 => self.options().len(),
                    6 => self.tabs.len() + 3,
                    _ => self.items().len(),
                };
                let limit = len.saturating_sub(((self.hgt - 158) / 44).max(1) as usize);
                self.offset = self.offset.saturating_add_signed(lines as isize).min(limit);
            }
            Event::Hover(x, y) => {
                let a = self.at(x, y);
                if self.hover == a {
                    return;
                }
                self.hover = a;
            }
            Event::Resize => self.layout(false),
            Event::Tick => {
                self.manage();
                if self.current().web.is_some() && !self.scene.is_empty() {
                    self.scene = vec![];
                }
                self.save();
                let mut changed = false;
                for d in &mut self.downloads {
                    if d.running || d.resumable {
                        let was = d.status.clone();
                        d.refresh();
                        changed |= was != d.status;
                    }
                }
                if changed && self.panel == 4 {
                    self.redraw()
                }
                let mut st = SYSTEMTIME::default();
                unsafe {
                    GetLocalTime(&mut st);
                }
                if self.until.is_some_and(|t| Instant::now() >= t) {
                    self.until = None;
                    self.message.clear();
                } else if self.minute == st.wMinute || self.current().web.is_some() {
                    return;
                }
                self.minute = st.wMinute;
            }
            Event::Source(id) | Event::Busy(id, _) | Event::Title(id, _) => {
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                let t = &mut self.tabs[i];
                if let Event::Title(_, s) = e {
                    if let Some((name, _)) = self.history.iter_mut().find(|(_, url)| url == &t.url)
                    {
                        if self.prefs.history {
                            *name = s.clone()
                        }
                    }
                    t.title = s
                } else {
                    if let Event::Busy(_, busy) = e {
                        t.busy = busy;
                        t.probe = None;
                        t.idle = Instant::now();
                    }
                    if let Some(url) = t.web.as_ref().and_then(|v| v.url().ok()) {
                        if url == "about:blank" && t.busy && allowed(&t.url) {
                            return;
                        }
                        if t.url != url {
                            t.icon = None
                        }
                        t.url = url;
                        if matches!(e, Event::Busy(_, false)) {
                            self.remember(i);
                            if self.prefs.icons {
                                web::request_icon(&self.tabs[i], self.h)
                            }
                        }
                        if self.active == i && unsafe { GetFocus() } != self.edit {
                            self.address();
                        }
                    }
                }
            }
        }
        self.redraw();
    }
    fn act(&mut self, a: A) {
        let i = self.active;
        match a {
            A::Protect(j) => {
                if let Some(host) = self.tabs.get(j).and_then(|t| policy::host(&t.url)) {
                    if self.prefs.exceptions.contains(&host) {
                        self.prefs.exceptions.retain(|h| h != &host);
                    } else {
                        self.prefs.exceptions.push(host);
                        self.apply_policy();
                    }
                    self.dirty = true;
                    self.save();
                }
            }
            A::Release(j, d) => self.release_tab(j, d),
            A::Option(j) => self.option(j),
            A::Menu(tab) => self.menu(tab),
            A::Download(j, cancel) => self.download_action(j, cancel),
            A::Pin(j) => {
                if let Some(t) = self.tabs.get_mut(j) {
                    t.pinned = !t.pinned;
                    if t.pinned {
                        t.wake()
                    }
                    let boundary = self
                        .tabs
                        .iter()
                        .enumerate()
                        .filter(|(k, t)| *k != j && t.pinned)
                        .count();
                    reorder(&mut self.tabs, &mut self.active, j, boundary)
                }
            }
            A::Duplicate(j) => {
                if let Some(t) = self.tabs.get(j) {
                    self.insert_saved(Saved::of(t), j + 1)
                }
            }
            A::Undo => {
                if let Some((tab, j)) = self.closed.pop_back() {
                    self.insert_saved(tab, j)
                } else {
                    self.notify("Нет закрытых вкладок")
                }
            }
            A::New => {
                self.new_tab();
                self.act(A::Focus)
            }
            A::Select(j) => self.activate(j),
            A::Cycle(reverse) => {
                self.activate((i + if reverse { self.tabs.len() - 1 } else { 1 }) % self.tabs.len())
            }
            A::Close(j) => {
                let j = if j == usize::MAX { i } else { j };
                if j >= self.tabs.len() {
                    return;
                }
                let closed = Saved::of(&self.tabs[j]);
                if !closed.url.is_empty() {
                    self.closed.push_back((closed, j));
                    if self.closed.len() > 25 {
                        self.closed.pop_front();
                    }
                }
                self.tabs.remove(j);
                if self.tabs.is_empty() {
                    self.next += 1;
                    self.tabs.push(Tab {
                        zoom: self.prefs.zoom,
                        ..Tab::blank(self.next)
                    });
                }
                self.active = if j < i {
                    i - 1
                } else {
                    i.min(self.tabs.len() - 1)
                };
                self.activate(self.active);
            }
            A::Back | A::Forward | A::Reload => {
                if let Some(v) = &self.current().web {
                    let _ = match a {
                        A::Back => v.go_back(),
                        A::Forward => v.go_forward(),
                        _ => v.reload(),
                    };
                }
            }
            A::Home => {
                self.next += 1;
                self.tabs[i] = Tab {
                    pinned: self.tabs[i].pinned,
                    zoom: self.prefs.zoom,
                    ..Tab::blank(self.next)
                };
                self.activate(i);
            }
            A::Focus => unsafe {
                SetFocus(self.edit);
                SendMessageW(self.edit, EM_SETSEL, 0, -1);
                InvalidateRect(self.edit, null(), 0);
            },
            A::Escape => {
                self.address();
                unsafe {
                    SetFocus(self.h);
                }
                if let Some(v) = &self.current().web {
                    let _ = v.focus();
                }
            }
            A::Enter => unsafe {
                let mut buf = vec![0u16; GetWindowTextLengthW(self.edit) as usize + 1];
                let n = GetWindowTextW(self.edit, buf.as_mut_ptr(), buf.len() as i32);
                let s = String::from_utf16_lossy(&buf[..n as usize]);
                if !s.trim().is_empty() {
                    self.navigate(resolve(&s, self.prefs.engine))
                }
            },
            A::Min => unsafe {
                ShowWindow(self.h, SW_MINIMIZE);
            },
            A::Max => unsafe {
                ShowWindow(
                    self.h,
                    if IsZoomed(self.h) != 0 {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            },
            A::Quit => unsafe {
                PostQuitMessage(0);
            },
            A::Theme => {
                self.prefs.light = !self.prefs.light;
                self.theme();
            }
            A::Panel(p) => {
                if p == 4 {
                    for d in &mut self.downloads {
                        d.refresh()
                    }
                }
                self.panel = if self.panel == p { 0 } else { p };
                self.monitor = Default::default();
                if self.panel == 6 {
                    self.monitor.update(&self.tabs);
                }
                self.motion
                    .start(self.h, self.prefs.motion && self.panel != 0, true);
                self.offset = 0;
                self.layout(false);
            }
            A::Mark => {
                let u = self.current().url.clone();
                if !allowed(&u) {
                    return;
                }
                if self.marks.iter().any(|(_, url)| url == &u) {
                    self.marks.retain(|(_, url)| url != &u);
                    self.notify("Закладка удалена")
                } else {
                    self.marks.insert(0, (self.current().title.clone(), u));
                    self.notify("Добавлено в закладки")
                }
                if write_json("bookmarks.json", &self.marks).is_err() {
                    self.notify("Ошибка записи закладок")
                }
            }
            A::Link(j) => self.navigate(LINKS[j].1.into()),
            A::Item(j) => {
                if let Some((_, s)) = self.items().get(j) {
                    let u = s.clone();
                    self.panel = 0;
                    self.layout(false);
                    self.navigate(u)
                }
            }
            A::Zoom(d) => {
                let t = &mut self.tabs[i];
                if let Some(v) = &t.web {
                    t.zoom = if d == 0 {
                        10
                    } else {
                        (t.zoom + d).clamp(3, 30)
                    };
                    let _ = v.zoom(t.zoom as f64 / 10.);
                }
            }
            _ => {}
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    let x = l as i16 as i32;
    let y = (l >> 16) as i16 as i32;
    match m {
        WM_NCCALCSIZE if w != 0 => {
            if IsZoomed(h) != 0 {
                let r = &mut *(l as *mut RECT);
                let dpi = GetDpiForWindow(h);
                let pad = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                    + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                r.top += pad;
                r.left += pad;
                r.bottom -= pad;
                r.right -= pad;
            }
            return 0;
        }
        WM_NCHITTEST => {
            let mut p = POINT { x, y };
            ScreenToClient(h, &mut p);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let edge = if IsZoomed(h) == 0 { 6 } else { 0 };
            let hit = match (
                p.x < edge,
                p.x >= r.right - edge,
                p.y < edge,
                p.y >= r.bottom - edge,
            ) {
                (true, _, true, _) => HTTOPLEFT,
                (_, true, true, _) => HTTOPRIGHT,
                (true, _, _, true) => HTBOTTOMLEFT,
                (_, true, _, true) => HTBOTTOMRIGHT,
                (true, _, _, _) => HTLEFT,
                (_, true, _, _) => HTRIGHT,
                (_, _, true, _) => HTTOP,
                (_, _, _, true) => HTBOTTOM,
                _ => {
                    if APP.with(|a| {
                        a.try_borrow()
                            .is_ok_and(|b| b.as_ref().is_some_and(|b| b.at(p.x, p.y) == A::Drag))
                    }) {
                        HTCAPTION
                    } else {
                        HTCLIENT
                    }
                }
            };
            return hit as isize;
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(l as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(h).max(96) as i32;
            info.ptMinTrackSize = POINT {
                x: 790 * dpi / 96,
                y: 540 * dpi / 96,
            };
            return 0;
        }
        WM_DPICHANGED => {
            let r = &*(l as *const RECT);
            SetWindowPos(
                h,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            send(h, Event::Resize);
            return 0;
        }
        WM_SIZE if w != SIZE_MINIMIZED as usize => {
            // The OS runs a nested message loop while a window edge is dragged.
            let applied = APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.layout(false);
                        b.redraw();
                        return true;
                    }
                }
                false
            });
            if !applied {
                send(h, Event::Resize);
            }
            return 0;
        }
        WM_COMMAND if w >> 16 == EN_KILLFOCUS as usize => {
            send(h, Event::Blur);
            return 0;
        }
        WM_COMMAND if w >> 16 == EN_SETFOCUS as usize => {
            InvalidateRect(h, null(), 0);
            return 0;
        }
        WM_MOUSEWHEEL => {
            send(h, Event::Scroll(-((w >> 16) as i16).signum() as i32 * 3));
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            APP.with(|a| {
                if let Ok(mut a) = a.try_borrow_mut() {
                    if let Some(b) = a.as_mut() {
                        b.paint(dc, ps.rcPaint);
                    }
                }
            });
            EndPaint(h, &ps);
            return 0;
        }
        WM_CTLCOLOREDIT if l != 0 => return design::edit_color(w as HDC),
        WM_MEASUREITEM | WM_DRAWITEM if w == 0 && l != 0 => {
            if design::menu_event(h, m, l) {
                return 1;
            }
        }
        WM_RBUTTONUP => {
            let tab = APP.with(|a| {
                a.try_borrow().ok().and_then(|b| {
                    b.as_ref().and_then(|b| match b.at(x, y) {
                        A::Select(j) | A::Close(j) => Some(j),
                        _ => None,
                    })
                })
            });
            if tab.is_some() {
                send(h, Event::Act(A::Menu(tab)))
            }
            return 0;
        }
        WM_LBUTTONUP => {
            let drag = APP.with(|a| {
                a.try_borrow_mut().ok().and_then(|mut b| {
                    let b = b.as_mut()?;
                    let i = b.drag.take()?;
                    let j = match b.at(x, y) {
                        A::Select(j) | A::Close(j) => j,
                        _ => i,
                    };
                    Some((i, j))
                })
            });
            if let Some((i, j)) = drag {
                ReleaseCapture();
                if i != j {
                    send(h, Event::DropTab(i, j))
                }
                InvalidateRect(h, null(), 0);
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            APP.with(|a| {
                if let Ok(mut b) = a.try_borrow_mut() {
                    if let Some(b) = b.as_mut() {
                        b.drag = None;
                    }
                }
            });
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
            let a = APP.with(|a| {
                a.try_borrow()
                    .ok()
                    .and_then(|a| a.as_ref().map(|b| b.at(x, y)))
                    .unwrap_or_default()
            });
            if m == WM_MBUTTONDOWN {
                if let A::Select(i) = a {
                    send(h, Event::Act(A::Close(i)));
                }
            } else {
                SetFocus(h);
                if let A::Select(i) = a {
                    if APP.with(|a| a.borrow().as_ref().is_some_and(|b| y < b.px(48))) {
                        SetCapture(h);
                        APP.with(|a| {
                            if let Some(b) = a.borrow_mut().as_mut() {
                                b.drag = Some(i)
                            }
                        });
                    }
                }
                send(h, Event::Act(a));
            }
            return 0;
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut t);
            send(h, Event::Hover(x, y));
            return 0;
        }
        0x2a3 => {
            send(h, Event::Hover(-1, -1));
            return 0;
        }
        WM_TIMER if w == 2 => {
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.animate_frame()
                    }
                }
            });
            return 0;
        }
        WM_TIMER => {
            send(h, Event::Tick);
            return 0;
        }
        WM_CLOSE | WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn main() {
    unsafe {
        let first = Instant::now();
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        if std::fs::create_dir_all(path()).is_err() {
            return;
        }
        use std::os::windows::fs::OpenOptionsExt;
        let Ok(_lock) = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(path().join("instance.lock"))
        else {
            MessageBoxW(
                null_mut(),
                wide("Профиль уже открыт или недоступен.").as_ptr(),
                wide("Avello Native").as_ptr(),
                MB_OK,
            );
            return;
        };
        let instance = GetModuleHandleW(null());
        let cls = wide("AvelloNativeFrame");
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1 as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cls.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let h = CreateWindowExW(
            0,
            cls.as_ptr(),
            wide("Avello Native").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1340,
            860,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return;
        }
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            0,
            0,
            1,
            1,
            h,
            null_mut(),
            instance,
            null(),
        );
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            1,
            wide("Поиск или адрес сайта").as_ptr() as isize,
        );
        let marks = std::fs::read(path().join("bookmarks.json"))
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default();
        let mut profile = Profile::load();
        let (mut tabs, active) = profile.restore();
        let next = tabs.iter().map(|t| t.id).max().unwrap_or(1);
        for t in &mut tabs {
            if t.url.is_empty() {
                t.zoom = profile.prefs.zoom
            }
        }
        let mut b = Browser {
            h,
            edit,
            font: null_mut(),
            motion: Default::default(),
            monitor: Default::default(),
            scale: 1.,
            w: 0,
            hgt: 0,
            area: R::default(),
            tabs,
            active,
            next,
            context: WebContext::new(Some(path().join("WebView"))),
            regions: vec![],
            hover: A::None,
            panel: 0,
            offset: 0,
            scene: vec![],
            launching: true,
            prefs: profile.prefs,
            dirty: false,
            closed: VecDeque::new(),
            downloads: vec![],
            drag: None,
            history: profile.history,
            marks,

            message: String::new(),
            until: None,
            minute: 61,
            first,
        };
        b.layout(true);
        b.theme();
        APP.with(|a| *a.borrow_mut() = Some(b));
        ShowWindow(h, SW_SHOWMAXIMIZED);
        SetTimer(h, 1, 1000, None);
        let mut urls = std::env::args().skip(1).filter(|s| allowed(s)).peekable();
        if urls.peek().is_none() {
            send(h, Event::Act(A::Select(active)))
        }
        if let Some(first) = urls.next() {
            send(h, Event::Open(first));
        }
        for url in urls {
            send(h, Event::Background(url));
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let mut action = A::None;
            if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                action = match msg.wParam {
                    13 if msg.hwnd == edit => A::Enter,
                    65 if msg.hwnd == edit && GetKeyState(VK_CONTROL as i32) < 0 => A::Focus,
                    27 if msg.hwnd == edit && GetKeyState(VK_SHIFT as i32) >= 0 => A::Escape,
                    _ => shortcut(msg.wParam as u32),
                };
            }
            if action != A::None {
                send(h, Event::Act(action));
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                APP.with(|a| {
                    if let Some(b) = a.borrow_mut().as_mut() {
                        b.handle(e)
                    }
                });
            }
        }
        let mut b = APP.with(|a| a.borrow_mut().take()).unwrap();
        b.save();
        let font = b.font;
        drop(b);
        DestroyWindow(h);
        DeleteObject(font);

        CoUninitialize();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(resolve("example.org", 0), "https://example.org");
        assert_eq!(resolve("localhost:8080", 0), "http://localhost:8080");
        assert!(resolve("погода сегодня", 0).contains("search?q="));
        assert!(!allowed("javascript:alert(1)"));
        assert!(!allowed("file:///c:/"));
    }
    #[test]
    fn art() {
        assert_eq!(landscape::scene().len(), landscape::W * landscape::H)
    }
    #[test]
    fn edges() {
        let r = R(5, 4, 15, 10);
        assert!(r.has(5, 4));
        assert!(!r.has(20, 6));
    }
}
