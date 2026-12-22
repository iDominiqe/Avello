#![windows_subsystem = "windows"]
mod actions;
mod address;
mod batch;
mod design;
mod chrome;
mod pages;
mod preview;
mod downloads;
mod media;
mod menu;
mod extensions;
mod find;
mod i18n;
mod first_frame;
mod link_search;
mod library;
mod google;
mod passwords;
mod policy;
mod preconnect;
mod profile;
mod profiles;
mod resources;
#[cfg(test)]
mod runtime_test;
mod shield;
mod suggest;
mod themes;
mod tools;
mod transfer;
mod translate;
mod turbo;
mod updater;
mod web;
mod view_state;
mod ytdlp;
use profile::*;
mod appearance;
mod landscape;
mod start;
mod split;
mod limits;
mod paint;
use raw_window_handle::*;
use std::{
    cell::RefCell,
    collections::VecDeque,
    num::NonZeroIsize,
    path::PathBuf,
    ptr::*,
    sync::{atomic::AtomicUsize, Arc},
    time::Instant,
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

const WEB_ARGS:&str="--enable-smooth-scrolling --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
static WEB_BROWSER_ARGS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
fn init_web_args(lang: i18n::Lang) {
    WEB_BROWSER_ARGS.get_or_init(|| format!("{WEB_ARGS} --lang={}", lang.bcp47()));
}
fn web_args() -> &'static str {
    WEB_BROWSER_ARGS.get().map_or(WEB_ARGS, String::as_str)
}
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
    profiles::active_dir()
}
fn website_scheme(view:&WebView, prefs:&Prefs)->windows::core::Result<()> {
    use windows::core::Interface;
    let preferred=prefs.sites.preferred(prefs.light);
    unsafe {view.webview().cast::<ICoreWebView2_13>()?.Profile()?.SetPreferredColorScheme(preferred)}
}
fn allowed(s: &str) -> bool {
    url::Url::parse(s).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host())
}
fn navigable(s: &str) -> bool {
    allowed(s) || extensions::is_extension_url(s)
}
fn resolve(s: &str, engine: usize) -> String {
    let s = s.trim();
    if s.to_ascii_lowercase().starts_with("avello:") || allowed(s) {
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
    Incognito,
    IncognitoLink,
    Close(usize),
    Select(usize),
    Cycle(bool),
    Back,
    Forward,
    Reload,
    Home,
    Focus,
    HomeSearch,
    MoreTools,
    Tip(u32, Option<usize>),
    Enter,
    Escape,
    Min,
    Max,
    Quit,
    Theme,
    Palette(usize),
    Look(appearance::Choice),
    Page(u8),
    Shield(shield::Action),
    Password(u8),
    PasswordEntry(u64, u8),
    PasswordOffer(bool),
    DevTools,
    ViewSource,
    Print,
    SavePage,
    Extension(u8),
    ExtensionItem(usize, u8),
    Profile(u8),
    ProfileItem(usize, u8),
    Update(u8),
    Mark,
    BookmarksMenu,
    BookmarkOp(u8),
    LinkEdit(usize),
    LinkRemove(u8, usize),
    LinkMenu(u8, usize),
    CopyLink(u8, usize),
    Link(usize),
    EditLink(usize),
    NextLinks,
    Item(usize),
    Zoom(i32),
    Drag,
    Group(usize),
    Divider,
    Split(Option<usize>),
    AdjustPair(usize),
    PairMenu,
    CopyClean(usize),
    Menu(Option<usize>),
    Undo,
    UndoLink,
    Pin(usize),
    Duplicate(usize),
    Release(usize, bool),
    Protect(usize),
    Option(usize),
    Download(usize, u8),
    DownloadMenu(usize),
    Downloads(downloads::Control),
    DownloadPopup,
    Media(media::Control),
    Mute(usize),
    Find(u8),
    TrimRam,
    TranslateMenu,
    Translate(u64),
    TranslateOriginal(u64),
}
enum Event {
    FirstFrame(u64),
    Repaint,
    PaneFocus(u64),
    Cleared(passwords::Kind, bool),
    VaultMessage(u64, String, passwords::PageMsg),
    TranslateScan {
        tab_id: u64,
        job: u64,
        kind: String,
        target: String,
        source: String,
        items: Vec<(u64, String)>,
    },
    TranslateReady,
    PasswordSearch,
    FindQuery,
    FindResult(u64, u64, usize, usize),
    ClipboardClear,
    ExtSynced(Vec<extensions::LiveExt>),
    PageCode(Option<(String, bool)>),
    ThemeReady,
    SystemColors,
    ExtDownloaded,
    ExtAdded(Result<(extensions::ExtensionMeta, ICoreWebView2BrowserExtension), String>),
    ExtToggled(String, bool, bool),
    ExtRemoved(String, bool),
    AutoUpdateCheck,
    UpdateResult,
    UpdateProgress,
    Act(A),
    Open(String),
    Background(Vec<String>),
    AdvanceBatch,
    Title(u64, String),
    Source(u64),
    Busy(u64, bool),
    Resize,
    Hover(i32, i32),
    Blur,
    Edited,
    Online,
    Tips,
    Scroll(i32),
    Tick,
    PreviewTimer,
    Thumbnail(u64, String, web::Thumb),
    Suspended(u64),
    Capture(u64),
    Permission(u64, web::PermissionReq),
    PermissionsReady(bool),
    PermissionStorageFailed,
    Checked(u64, Instant, bool),
    RendererExited(u64),
    RendererStalled(u64),
    RendererResponsive(u64, Instant),
    EnvReady(Option<ICoreWebView2Environment>),
    TurboReady(u64, Option<turbo::Blank>),
    TurboDwell,
    WebMenu(u64, menu::WebMenu),
    Favicon(u64),
    Icon(u64, String, web::Icon,Vec<u8>),
    Audio(u64, bool, bool),
    Media(u64,media::Update),
    MediaDownload(u64, media::DownloadReq),
    MediaDownloadReady(Result<Arc<downloads::Job>, String>),
    Mini(HWND,media::Control),
    Full(u64,bool),
    ExitFull(u64),
    Download(ICoreWebView2DownloadOperation),
    DownloadProbe,
    DropTab(usize, usize),
    FinishStartup,
}
struct BgStartup {
    vault: (passwords::VaultData, bool),
    updater: updater::Manager,
    downloads: Option<downloads::Loaded>,
}
thread_local! {
 static QUEUE:RefCell<VecDeque<Event>>=RefCell::new(VecDeque::new());
 static APP:RefCell<Option<Browser>>=const{RefCell::new(None)};
}
fn send(h: HWND, e: Event) {
    // Adjacent updates for the same tab supersede one another. Keep
    // navigation, input and lifecycle events as ordering barriers.
    let wake=QUEUE.with(|q|{
        let mut queue=q.borrow_mut();
        match (queue.back_mut(),&e) {
            (Some(Event::Title(a,_)),Event::Title(b,_)) if a==b => { *queue.back_mut().unwrap()=e; return false; }
            (Some(Event::Source(a)),Event::Source(b)) if a==b => return false,
            (Some(Event::Resize), Event::Resize) | (Some(Event::Repaint), Event::Repaint) => return false,
            (Some(last @ Event::Hover(..)), Event::Hover(..)) => {
                *last = e;
                return false;
            }
            _=>{}
        }
        let empty = queue.is_empty();
        queue.push_back(e);
        empty
    });
    if !wake {return;}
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
            80 if !shift && !alt => A::Print,
            80 if shift => A::Page(8),
            69 if shift => A::Page(9),
            83 if !shift && !alt => A::SavePage,
            83 if shift => A::Split(None),
            85 if shift => A::Page(10),
            85 if !alt => A::ViewSource,
            73 if shift && !alt => A::DevTools,
            66 if shift => A::Page(1),
            89 if shift => A::Page(3),
            76 => A::Focus,
            70 if !shift => A::Find(3),
            84 if shift => A::Undo,
            78 if shift => A::Incognito,
            74 => A::Page(pages::DOWNLOADS),
            188 => A::Page(5),
            84 => A::New,
            87 => A::Close(usize::MAX),
            82 => A::Reload,
            68 => A::Mark,
            77 if shift => A::Media(media::Control::Panel),
            77 if !shift => A::Mute(usize::MAX),
            72 => A::Page(2),
            9 => A::Cycle(shift),
            49..=57 => A::Select(key as usize - 49),
            187 | 107 => A::Zoom(1),
            189 | 109 => A::Zoom(-1),
            48 => A::Zoom(0),
            _ => A::None,
        }
    } else {
        match key {
            114 => A::Find(if shift { 1 } else { 2 }),
            27 if shift => A::Page(6),
            123 if !alt && !shift => A::DevTools,
            116 => A::Reload,
            37 if alt => A::Back,
            39 if alt => A::Forward,
            36 if alt => A::Home,
            _ => A::None,
        }
    }
}
struct Tab {
    batch: batch::State,
    source_id:Option<u64>,
    page: shield::State,
    id: u64,
    title: String,
    url: String,
    web: Option<WebView>,
    view_state: view_state::ViewState,
    busy: bool,
    idle: Instant,
    visited: bool,
    presentation: first_frame::Presentation,
    capture: bool,
    probe: Option<Instant>,
    pending: bool,
    asleep: bool,
    last_crash: Option<Instant>,
    health: resources::Health,
    pinned: bool,
    media:media::State,
    audible: bool,
    muted: bool,
    icon: Option<web::Icon>,
    zoom: i32,
    translate: translate::TabState,
}
impl Tab {
    fn blank(id: u64) -> Self {
        Self {
            batch: batch::State::Idle,
            source_id:None,
            page: Default::default(),
            id,
            title: "Новая вкладка".into(),
            url: String::new(),
            web: None,
            view_state: Default::default(),
            busy: false,
            idle: Instant::now(),
            visited: false,
            presentation: Default::default(),
            capture: false,
            probe: None,
            pending: false,
            asleep: false,
            last_crash: None,
            health: Default::default(),
            pinned: false,
            media:Default::default(),
            audible: false,
            muted: false,
            icon: None,
            zoom: 10,
            translate: Default::default(),
        }
    }
}
type Links = Vec<(String, String)>;
struct RemovedLink {
    page: u8,
    index: usize,
    entry: (String, String),
    expires: Instant,
}
struct Browser {
    first_frame: Option<first_frame::Cover>,
    split:Option<split::Pair>,
    h: HWND,
    edit: HWND,
    home_input: bool,
    theme_job: Option<themes::Job>,
    child_state: [Option<(bool, R)>; 3],
    shown_id: u64,
    recent_view: Option<view_state::Recent>,
    warm_env: Option<ICoreWebView2Environment>,
    warming_env: bool,
    turbo: turbo::State,
    full:Option<media::full::Full>,
    mini:Option<media::Mini>,
    popup: suggest::Popup,
    font: HFONT,
    paint_buf: paint::BackBuffer,
    home_preview: RefCell<Option<paint::HomePreview>>,
    motion: design::Motion,
    preview: preview::State,
    style_drag: Option<appearance::Choice>,
    edit_family: &'static str,
    settings_group:usize,
    settings_query:String,
    settings_cache:Option<pages::Rows>,
    link_search: link_search::LinkSearch,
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
    cursor_px: (i32, i32),
    internal_page: u8,
    offset: usize,
    scroll: pages::Scroll,
    shield: shield::Engine,
    passwords: passwords::Manager,
    find: find::State,
    extensions: extensions::Manager,
    profiles: profiles::Manager,
    session_perms: Vec<profile::SitePerm>,
    permission_gate: web::permissions::Gate,
    recovery: Recovery,
    updater: updater::Manager,
    prefs: Prefs,
    dirty: bool,
    closed: VecDeque<(Saved, usize)>,
    downloads: Vec<web::Download>,
    transfers: downloads::Manager,
    download_threads: Arc<AtomicUsize>,
    drag: Option<usize>,
    history: Links,
    marks: Links,
    scene: Vec<u32>,
    tile_page:usize,
    tile_drag: Option<(usize,i32,i32)>,
    tile_icons: start::Icons,
    game_active: bool,
    budget:limits::Budget,
    launching: bool,
    message: String,
    until: Option<Instant>,
    link_undo: Option<RemovedLink>,
    minute: u16,
    first: Instant,
    startup_job: Option<std::thread::JoinHandle<BgStartup>>,
    wallpaper_job: Option<std::thread::JoinHandle<Option<(String, Vec<u32>)>>>,
}
impl Browser {
    fn current(&self) -> &Tab {
        &self.tabs[self.active]
    }
    pub(crate) fn finish_startup(&mut self) {
        if let Some(job) = self.startup_job.take() {
            if let Ok(bg) = job.join() {
                self.passwords.vault = bg.vault.0;
                self.passwords.vault_error = bg.vault.1;
                self.updater = bg.updater;
                if let Some(raw_dl) = bg.downloads {
                    let entries = self.transfers.build_entries(raw_dl);
                    if !entries.is_empty() {
                        self.downloads = entries;
                        if self.internal_page == pages::DOWNLOADS || self.popup.downloads {
                            self.redraw();
                        }
                    }
                }
            }
        }
        self.shield.start_background();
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
        if self.internal_page == 1 {
            &self.marks
        } else {
            &self.history
        }
    }
    fn notify(&mut self, s: &str) {
        self.link_undo = None;
        self.message = i18n::tr(s).into_owned();
        self.until = Some(Instant::now() + std::time::Duration::from_secs(3));
        self.motion.start_toast(self.h, self.prefs.motion);
    }
    fn notify_link_undo(&mut self, s: &str, page: u8, index: usize, entry: (String, String)) {
        let expires = Instant::now() + std::time::Duration::from_secs(5);
        self.link_undo = Some(RemovedLink {
            page,
            index,
            entry,
            expires,
        });
        self.message = i18n::tr(s).into_owned();
        self.until = Some(expires);
        self.motion.start_toast(self.h, self.prefs.motion);
    }
    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.h, null(), 0);
        }
    }
    fn redraw_list(&self) {
        let R(x,y,w,h) = self.physical(self.geometry().content);
        let rect = RECT { left:x, top:y, right:x+w, bottom:y+h };
        unsafe { InvalidateRect(self.h, &rect, 0); }
    }
    fn redraw_hover(&self) {
        if self.motion.header_hover {
            let rect = RECT { left: 0, top: 0, right: self.px(self.w), bottom: self.px(76) };
            unsafe { InvalidateRect(self.h, &rect, 0); }
        } else if self.current().web.is_some() && self.split.is_none() {
            // Include find/update bars. Nothing below the header has a native
            // hover target in a single WebView.
            let rect = RECT { left:0, top:0, right:self.px(self.w), bottom:self.area.1 };
            unsafe { InvalidateRect(self.h, &rect, 0); }
        } else {
            self.redraw();
        }
    }
    fn address(&self) {
        unsafe {
            SetWindowTextW(self.edit, wide(&self.current().url).as_ptr());
        }
    }
    fn layout(&mut self, force: bool) {
        if self.popup.media || self.popup.downloads || !self.popup.list.is_empty() {
            self.hide_popup();
        }
        unsafe {
            let mut r = RECT::default();
            GetClientRect(self.h, &mut r);
            if r.right < 1 || r.bottom < 1 {
                return;
            }
            let scale = GetDpiForWindow(self.h) as f32 / 96.;
            if self.scale != scale || self.font.is_null() || self.edit_family != self.prefs.ui_family() {
                self.scale = scale;
                paint::clear_font_cache();
                self.paint_buf.release();
                self.home_preview.take();
                paint::release_studio_layers();
                self.edit_family = self.prefs.ui_family();
                let new = paint::font(self.px(13), 400, self.edit_family);
                SendMessageW(self.edit, WM_SETFONT, new as usize, 1);
                if !self.passwords.search_edit.is_null() {
                    SendMessageW(self.passwords.search_edit, WM_SETFONT, new as usize, 1);
                }
                if !self.find.edit.is_null() {
                    SendMessageW(self.find.edit, WM_SETFONT, new as usize, 1);
                }
                if !self.font.is_null() {
                    DeleteObject(self.font);
                }
                self.font = new;
                self.child_state = [None; 3];
            }
            self.w = (r.right as f32 / scale).round() as i32;
            self.hgt = (r.bottom as f32 / scale).round() as i32;
            if self.full.is_some(){
                self.area=R(0,0,r.right,r.bottom);
                self.tabs[self.active].resize_view(self.area);
                return;
            }
            let geo = self.geometry();
            let page = geo.page;
            let x = self.px(page.0);
            let y = self.px(page.1);
            let area = R(
                x,
                y,
                (self.px(page.0 + page.2) - x).max(1),
                (self.px(page.1 + page.3) - y).max(1),
            );
            let edit_rect = if self.home_input {
                let R(x,y,w,_)=self.search_box();
                R(self.px(x+56),self.px(y+19),self.px((w-146).max(30)),self.px(20))
            } else {
                self.physical(chrome::Toolbar::new(self.w).edit)
            };
            let search_rect = if self.internal_page==pages::DOWNLOADS {
                R(self.px(geo.content.0+geo.content.2-187),self.px(geo.content.1+66),self.px(160),self.px(20))
            } else {
                R(self.px(geo.content.0+104),self.px(geo.content.1+56),
                  self.px((geo.content.2-126).max(40)),self.px(22))
            };
            let fw = 340.min(geo.page.2);
            let fx = geo.page.0 + geo.page.2 - fw;
            let fy = geo.page.1 - 36;
            let find_rect = R(
                self.px(fx + 32),
                self.px(fy + 7),
                self.px((fw - 178).max(40)),
                self.px(18),
            );
            let search_shown = matches!(self.internal_page,1|2|3|4|5|8);
            let find_shown = self.has_find_bar();
            let place_child =
                |slot: &mut Option<(bool, R)>, hwnd: HWND, shown: bool, rect: R| {
                    if hwnd.is_null() {
                        return;
                    }
                    let prev_shown = slot.map(|(s, _)| s);
                    let prev_rect = slot.map(|(_, rr)| rr);
                    if shown && prev_rect != Some(rect) {
                        MoveWindow(hwnd, rect.0, rect.1, rect.2, rect.3, 1);
                    }
                    if prev_shown != Some(shown) {
                        if !shown && GetFocus() == hwnd {
                            SetFocus(self.h);
                        }
                        ShowWindow(hwnd, if shown { SW_SHOW } else { SW_HIDE });
                    }
                    *slot = Some((shown, if shown { rect } else { prev_rect.unwrap_or(rect) }));
                };
            place_child(&mut self.child_state[0], self.edit, true, edit_rect);
            place_child(
                &mut self.child_state[1],
                self.passwords.search_edit,
                search_shown,
                search_rect,
            );
            place_child(
                &mut self.child_state[2],
                self.find.edit,
                find_shown,
                find_rect,
            );
            if self.split.is_some() {
                self.first_frame = None;
            } else if area != self.area {
                if let Some(cover) = &self.first_frame {
                    cover.resize(area);
                }
            }
            if area != self.area || force {
                self.area = area;
                if let Some(pair)=self.split {
                    let parts=pair.parts(page);
                    for (side,id) in pair.ids.iter().enumerate(){
                        let bounds = self.physical(parts[side]);
                        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == *id) {
                            t.resize_view(bounds);
                        }
                    }
                } else {
                    self.tabs[self.active].resize_view(area);
                }
            }
        }
    }
    fn activate(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        if self.full.is_some() && self.current().id!=self.tabs[i].id {self.exit_fullscreen(true);}
        view_state::count_activate();
        unsafe {
            SetFocus(self.h);
        }
        if let Some(pair) = self.split.filter(|p| !p.has(self.tabs[i].id)) {
            self.split = None;
            for t in &mut self.tabs {
                if pair.has(t.id) {
                    t.idle = Instant::now();
                }
            }
        }
        self.before_switch(i);
        let switched = self.shown_id != self.tabs[i].id;
        if i != self.active {
            self.tabs[self.active].idle = Instant::now();
            self.clear_find_highlights(&self.tabs[self.active]);
        }
        let moved=std::mem::take(&mut self.home_input);
        if switched { self.stop_hints(); self.release_blank(); }
        self.active = i;
        self.update_priority();
        let next_page=if self.current().web.is_none(){pages::route(&self.current().url)}else{0};
        let changed_page=self.internal_page!=next_page;
        if changed_page {self.enter_page(next_page);}
        self.motion
            .sync_loading(self.h, self.prefs.motion, self.tabs[i].busy);
        self.preview.capture = (self.prefs.preview && self.internal_page==0).then(|| (self.tabs[i].id, Instant::now()));
        if self.internal_page == 3 && self.drag.is_none() {
            let rows = self.visible_rows();
            self.offset = self.offset.min(i).max((i + 1).saturating_sub(rows));
            self.scroll.target=self.offset as f32;
        }
        if switched || self.split.is_some() || self.tabs[i].web.is_none() {
            self.first_frame = None;
        }
        self.tabs[i].visited = true;
        if self.tabs[i].asleep || self.tabs[i].pending {
            self.tabs[i].wake();
        } else {
            self.tabs[i].probe = None;
            self.tabs[i].idle = Instant::now();
        }
        if self.current().web.is_none() && allowed(&self.current().url) {
            let url = self.current().url.clone();
            self.address();
            self.navigate(url);
            return;
        }
        // Only run full native control layout when split, suggestions, or page bounds changed.
        if !moved && !changed_page && self.split.is_none()
            && self.popup.list.is_empty()
            && self.physical(self.geometry().page) == self.area
        {
            self.tabs[i].resize_view(self.area);
        } else {
            self.layout(true);
        }
        self.address();
        if self.tabs[i].web.is_some() && self.split.is_none() && self.first_frame.is_none() {
            if let Some(wait) = self.tabs[i].presentation.remaining(Instant::now()) {
                self.first_frame = first_frame::Cover::show(self.h, self.tabs[i].id, self.area, wait);
            }
        }
        self.tabs[i].reveal();
        if let Some(v) = &self.current().web {
            let _ = v.focus();
        } else {
            self.redraw();
        }
        self.update_recent(switched);
        let saves = self.effective_mode().saves_memory();
        for (idx, t) in self.tabs.iter_mut().enumerate() {
            if idx == i || t.media.floating.is_some() {
                continue;
            }
            if self.split.is_some_and(|p| p.has(t.id)) {
                t.reveal();
            } else {
                let recent = self.recent_view.is_some_and(|last| last.id == t.id);
                t.hide(saves && !recent, &self.prefs);
            }
        }
        self.shown_id = self.tabs[i].id;
        if self.has_find_bar() && !self.find.query.is_empty() && switched {
            self.run_find(0);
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
    fn webview_env(&self) -> Option<ICoreWebView2Environment> {
        self.tabs
            .iter()
            .find_map(|t| t.web.as_ref().map(|v| v.environment()))
            .or_else(|| {
                self.extensions
                    .temporary
                    .as_ref()
                    .map(|v| v.environment())
            })
            .or_else(|| self.passwords.env())
            .or_else(|| self.warm_env.clone())
    }
    fn start_env_warmup(&mut self) {
        if self.warm_env.is_some() || self.warming_env || self.webview_env().is_some() {
            return;
        }
        self.warming_env = true;
        let h = self.h;
        if turbo::create_environment(&path().join("WebView"), move |env| {
            send(h, Event::EnvReady(env))
        }).is_err() {
            self.warming_env = false;
        }
    }
    fn navigate(&mut self, url: String) {
        let route=pages::route(&url);
        if route!=0 {self.open_page(route);return;}
        if url.trim().to_ascii_lowercase().starts_with("avello:"){
            self.notify("Неизвестная страница Avello");return;
        }
        if !navigable(&url) {
            return;
        }
        unsafe {
            SetFocus(self.h);
        }
        if self.current().web.is_some() && self.permission_gate.queue(self.tabs[self.active].id, &url) {
            self.tabs[self.active].url = url;
            self.address();
            return;
        }
        if let Some(v) = &self.current().web {
            if shield::load_url(v, &self.current().page, &url).is_err() {
                self.notify("Не удалось открыть адрес")
            } else {
                let _ = v.focus();
            }
            return;
        }
        self.create_view(self.active, url);
    }
    fn create_view(&mut self, index: usize, url: String) {
        self.finish_startup();
        let h = self.h;
        self.tabs[index].batch = batch::State::Idle;
        let id = self.tabs[index].id;
        preconnect::warm_dns(&url);
        let used_warm_env = self.warm_env.is_some()
            && self.tabs.iter().all(|t| t.web.is_none());
        let env = self.webview_env();
        let page = self.tabs[index].page.clone();
        let media_key=format!("av-media:{}:",passwords::random_nonce());
        let nonce = passwords::random_nonce();
        let tr_nonce = passwords::random_nonce();
        self.tabs[index].translate.reset();
        self.tabs[index].translate.nonce = tr_nonce.clone();
        self.passwords.set_nonce(id, nonce.clone());
        let init_js = format!(
            "{}\n{}",
            include_str!("guard.js"),
            passwords::init_script(&nonce)
        );
        // Configure the initial surface before WebView2 creates its first frame.
        // A later SetDefaultBackgroundColor alone can expose the runtime default.

        let mut builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_additional_browser_args(web_args())
            .with_background_color((255,255,255,255))
            .with_focused(false)
            .with_bounds(self.area.bounds())
            .with_visible(false)
            .with_browser_extensions_enabled(true)
            .with_general_autofill_enabled(self.prefs.forms && !self.profiles.guest)
            .with_incognito(self.profiles.guest)
            .with_initialization_script_for_main_only(media::script(&media_key),false)
            .with_initialization_script(init_js)
            .with_navigation_handler(shield::navigation_handler(page, self.shield.rules.clone()))
            .with_document_title_changed_handler(move |s| send(h, Event::Title(id, s)))
            .with_on_page_load_handler(move |e, _| {
                send(h, Event::Busy(id, matches!(e, wry::PageLoadEvent::Started)))
            });
        if let Some(env) = env {
            builder = builder.with_environment(env);
        }
        let t_build = Instant::now();
        let built = builder.build_as_child(&Host(h));
        self.release_blank();
        let view = match built {
            Ok(v) => v,
            Err(e) => {
                self.notify(&format!("WebView2: {e}"));
                return;
            }
        };
        tools::enable(&view);
        menu::attach(&view,h,id);
        if website_scheme(&view,&self.prefs).is_err(){self.notify("WebView2 не поддерживает выбор темы сайтов");}
        preconnect::record_view_build(t_build.elapsed(), used_warm_env);
        unsafe {
            // Wry creates the host with WS_CLIPCHILDREN only. Exclude higher
            // siblings as well, so Chromium cannot overpaint the first-frame cover.
            let mut host = windows::Win32::Foundation::HWND::default();
            if view.controller().ParentWindow(&mut host).is_ok()
                && !host.0.is_null() && GetParent(host.0) == h
            {
                let style = GetWindowLongW(host.0, GWL_STYLE);
                SetWindowLongW(host.0, GWL_STYLE, style | WS_CLIPSIBLINGS as i32);
            }
            let mut token = 0;
            let _ = view.webview().add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |_, _| {
                    send(h, Event::Source(id));
                    Ok(())
                })),
                &mut token,
            );
            let _=view.controller().add_GotFocus(
                &webview2_com::FocusChangedEventHandler::create(Box::new(move|_,_|{
                    send(h,Event::PaneFocus(id));Ok(())
                })),&mut token);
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
                            if key==27 {send(h,Event::ExitFull(id));}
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
        web::attach(&view, h, id, self.download_threads.clone());
        media::attach(&view,h,id,media_key);
        passwords::attach_ipc(&view, h, id, nonce);
        translate::attach_ipc(&view, h, id, tr_nonce);
        self.passwords.unavailable =
            passwords::configure(&view, false, self.prefs.forms).is_err();
        if self.passwords.unavailable {
            self.notify("Настройки паролей недоступны")
        }
        self.shield.poll();
        if shield::attach(
            &view,
            h,
            self.tabs[index].page.clone(),
            self.shield.rules.clone(),
        )
        .is_err()
        {
            self.notify("Не удалось подключить Shield");
            return;
        }
        self.permission_gate.prepare(&view, h);
        if !self.permission_gate.queue(id, &url) {
            let t_load = Instant::now();
            if shield::load_url(&view, &self.tabs[index].page, &url).is_err() {
                self.notify("Не удалось открыть адрес");
                return;
            }
            preconnect::record_load_url(t_load.elapsed());
        }
        let saves = self.effective_mode().saves_memory();
        let t = &mut self.tabs[index];
        t.url = url;
        t.busy = true;
        t.health.loading(true);
        if t.zoom != 10 {
            let _ = view.zoom(t.zoom as f64 / 10.);
        }
        t.source_id=None;
        t.web = Some(view);
        t.view_state = view_state::ViewState::hidden(self.area);
        t.presentation = first_frame::Presentation::New;
        if index != self.active
            && saves
            && !self.prefs.protected(&t.url)
        {
            t.memory_target(true);
        }
        // All views share one extension profile. Sync on foreground creation;
        // background members of the same batch would repeat the same request.
        if index == self.active && !self.extensions.synced {
            if let Some(v) = t.web.as_ref() {
                let _ = extensions::sync_from_view(v, h);
            }
        }
        if index == self.active {
            self.activate(index);
        }
    }

    fn sync_site_appearance(&self) -> windows::core::Result<()> {
        // All tabs in this window share the same WebView2 profile. Set the
        // preference once so already open documents also receive the change.
        if let Some(view)=self.tabs.iter().find_map(|t|t.web.as_ref()){
            website_scheme(view,&self.prefs)?;
        }
        Ok(())
    }
    fn theme(&mut self) {
        if self.sync_site_appearance().is_err(){self.notify("Не удалось применить тему сайтов");}
        unsafe {
            init_web_args(self.prefs.lang);
            design::set_theme(&self.prefs);
            let c = design::colors(&self.prefs);
            design::apply_dwm(
                self.h,
                self.prefs.light,
                landscape::mix(c.base, c.accent, 0.28),
            );
            InvalidateRect(self.edit, null(), 1);
            if !self.passwords.search_edit.is_null() {
                InvalidateRect(self.passwords.search_edit, null(), 1);
            }
            if !self.find.edit.is_null() {
                InvalidateRect(self.find.edit, null(), 1);
            }
        }
        self.sync_ambient_timer();
    }
    fn handle(&mut self, e: Event) {
        // Hover, animation and scrolling only change presentation. All other
        // events can update the query, preferences, history or device values.
        if !matches!(e, Event::Hover(..) | Event::Scroll(_) | Event::PreviewTimer) {
            self.settings_cache = None;
        }
        if matches!(
            e,
            Event::Act(
                A::Select(_)
                    | A::New
                    | A::Close(_)
                    | A::Pin(_)
                    | A::Duplicate(_)
                    | A::Undo
                    | A::Cycle(_)
                    | A::Home
                    | A::Zoom(_)
                    | A::Palette(_)
                    | A::Theme
                    | A::Menu(_)
            ) | Event::Open(_)
                | Event::DropTab(..)
                | Event::Source(_)
                | Event::Busy(..)
        ) {
            self.dirty = true
        }
        if matches!(e, Event::Act(A::Select(_)) | Event::Open(_)) {
            self.launching = false;
        }
        if self.full.is_some() && matches!(e,Event::Open(_)|Event::RendererExited(_) |Event::Busy(_,true)) {
            let leave=match &e {Event::RendererExited(id)|Event::Busy(id,_)=>*id==self.current().id,_=>true};
            if leave{self.exit_fullscreen(true);}
        }
        match e {
            Event::FinishStartup => {
                self.finish_startup();
                if self.tabs.iter().all(|t| t.web.is_none()) {
                    self.start_env_warmup();
                }
                return;
            }
            Event::Full(id,enabled)=>{self.fullscreen_changed(id,enabled);return;}
            Event::ExitFull(id)=>{if self.full.as_ref().is_some_and(|s|s.id==id){self.exit_fullscreen(true);}return;}
            Event::TurboReady(id, blank) => { self.turbo_ready(id, blank); return; }
            Event::WebMenu(id, mut request) => {
                let active_tr = self
                    .tabs
                    .iter()
                    .find(|t| t.id == id && t.web.is_some())
                    .map(|t| t.translate.active);
                let visible = (self.current().id == id
                    || self.split.is_some_and(|pair| pair.has(id)))
                    && active_tr.is_some();
                if visible {
                    self.clear_preview();
                    self.hide_popup();
                    let link_url = request.take_link();
                    request.append_separator();
                    if link_url.is_some() {
                        request.append_action("Открыть в окне инкогнито", A::IncognitoLink);
                    }
                    if active_tr == Some(true) {
                        request.append_action("Показать оригинал", A::TranslateOriginal(id));
                        request.append_action("Перевести на другой язык…", A::Translate(id));
                    } else {
                        request.append_action("Перевести страницу…", A::Translate(id));
                    }
                    let Some(view) = self.tabs.iter().find(|t| t.id == id).and_then(|t| t.web.as_ref()) else { return };
                    match request.show(self.h, view) {
                        Some(A::IncognitoLink) => {
                            if profiles::spawn_incognito(link_url.as_deref()).is_ok() {
                                self.notify("Открыто окно инкогнито");
                            } else {
                                self.notify("Не удалось открыть окно инкогнито");
                            }
                        }
                        Some(a) => self.act(a),
                        None => {}
                    }
                }
                return;
            }
            Event::TranslateScan {
                tab_id,
                job,
                kind,
                target,
                source,
                items,
            } => {
                self.on_translate_scan(tab_id, job, kind, target, source, items);
                return;
            }
            Event::TranslateReady => {
                for idx in 0..self.tabs.len() {
                    for reply in self.tabs[idx].translate.take_ready() {
                        self.on_translate_batch(idx, reply);
                    }
                }
                return;
            }
            Event::TurboDwell => { self.turbo_dwell(); return; }
            Event::EnvReady(env) => {
                self.warming_env = false;
                let Some(env) = env else { return };
                if self.warm_env.is_none() {
                    self.warm_env = Some(env);
                    preconnect::record_warm_env(self.first.elapsed());
                }
                return;
            }
            Event::FirstFrame(id) => {
                if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                    tab.presentation = first_frame::Presentation::Ready;
                }
                if self.first_frame.as_ref().is_some_and(|cover| cover.id == id) {
                    self.first_frame = None;
                }
                return;
            }
            Event::PaneFocus(id)=>{self.pane_focus(id);return}
            Event::Cleared(kind, ok) => self.cleared(kind, ok),
            Event::VaultMessage(tab_id, source, msg) => {
                self.handle_vault_message(tab_id, source, msg);
            }
            Event::PasswordSearch => {
                unsafe {
                    let h = self.passwords.search_edit;
                    let len = GetWindowTextLengthW(h);
                    let mut buf = vec![0u16; len.max(0) as usize + 1];
                    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
                    let input=String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                    match self.internal_page {
                        4=>self.transfers.query=input,
                        5=>self.settings_query=input,
                        8=>self.passwords.query=input,
                        1|2|3=>self.link_search.set_query(self.internal_page,input),
                        _=>return,
                    }
                }
                self.offset = 0;
                self.scroll=Default::default();
            }
            Event::FindQuery => self.find_query_changed(),
            Event::FindResult(tab_id, gen, cur, tot) => {
                self.on_find_result(tab_id, gen, cur, tot);
            }
            Event::ClipboardClear => {
                passwords::maybe_clear_clipboard(self.h, &mut self.passwords.clipboard_seq);
                return;
            }
            Event::ExtSynced(live) => self.on_ext_synced(live),
            Event::PageCode(result) => {
                if !result.is_some_and(|(code, dom)| tools::show(self.h, &code, dom)) {
                    self.notify("Код недоступен. Откройте F12 → Elements");
                }
            }
            Event::ThemeReady=>self.theme_ready(),
            Event::SystemColors => {
                if !self.prefs.sync_system_theme() { return; }
                self.theme();
                self.dirty = true;
                self.save();
            }
            Event::ExtDownloaded => {
                let res = self.extensions.inbox.lock().unwrap().take();
                if let Some(res) = res {
                    self.on_ext_downloaded(res);
                }
            }
            Event::ExtAdded(res) => self.on_ext_added(res),
            Event::ExtToggled(id, enabled, ok) => self.on_ext_toggled(id, enabled, ok),
            Event::ExtRemoved(id, ok) => self.on_ext_removed(id, ok),
            Event::AutoUpdateCheck => {
                self.finish_startup();
                self.start_update_check(false);
            }
            Event::UpdateResult => self.on_update_result(),
            Event::UpdateProgress => self.on_update_progress(),
            Event::AdvanceBatch => {self.advance_batch(); return;}
            Event::Background(urls) => {self.queue_background(urls); return;}
            Event::RendererStalled(id) => self.check_stalled_renderer(id),
            Event::RendererResponsive(id, epoch) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    if t.health.responded(epoch) && self.tabs[self.active].id == id {
                        self.notify("Страница снова отвечает");
                    }
                }
            }
            Event::RendererExited(id) => {
                if self.mini.as_ref().is_some_and(|m|m.id==id){self.close_mini();}
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                let t = &mut self.tabs[i];
                t.busy = false;
                t.translate.reset();
                t.health = Default::default();
                t.asleep = false;
                t.pending = false;
                t.media=Default::default();
                t.audible = false;
                t.muted = false;
                if i != self.active && !self.split.is_some_and(|p|p.has(id)) && allowed(&t.url) {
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
            Event::PermissionsReady(ok) => {
                use web::permissions::Gate;
                let next = if ok { Gate::Ready } else { Gate::Failed };
                if let Gate::Pending(loads) = std::mem::replace(&mut self.permission_gate, next) {
                    for (id, url) in loads {
                        let Some(t) = self.tabs.iter().find(|t| t.id == id && t.url == url) else {continue};
                        let Some(view) = &t.web else {continue};
                        let start = Instant::now();
                        if shield::load_url(view, &t.page, &url).is_err() {
                            self.notify("Не удалось открыть адрес");
                        }
                        preconnect::record_load_url(start.elapsed());
                    }
                }
                if !ok { self.notify("Не удалось сбросить разрешения WebView2"); }
            }
            Event::PermissionStorageFailed => {
                if !matches!(self.permission_gate, web::permissions::Gate::Pending(_)) {
                    self.permission_gate = web::permissions::Gate::Failed;
                }
                self.notify("Не удалось сбросить разрешения WebView2");
            }
            Event::Permission(id, req) => self.handle_permission_request(id, req),
            Event::Checked(id, epoch, ok) => {
                let saves = self.effective_mode().saves_memory();
                if let Some((i, t)) = self.tabs.iter_mut().enumerate().find(|(_, t)| t.id == id) {
                    if epoch != t.idle {
                        return;
                    }
                    t.probe = None;
                    if i != self.active && !self.split.is_some_and(|p|p.has(id))
                        && ok
                        && saves
                        && !self.prefs.protected(&t.url)
                        && !self.downloads.iter().any(|d| d.running)
                        && !web::has_pending_downloads()
                        && t.suspend(self.h)
                    {
                        return;
                    }
                    t.idle = Instant::now();
                }
                return;
            }
            Event::Suspended(id) => {
                let saves = self.effective_mode().saves_memory();
                if let Some((i, t)) = self.tabs.iter_mut().enumerate().find(|(_, t)| t.id == id) {
                    t.pending = false;
                    if i == self.active || self.split.is_some_and(|p|p.has(id))
                        || t.pinned
                        || t.capture || t.media.protected()
                        || !saves
                        || self.prefs.protected(&t.url)
                        || t.busy
                        || self.downloads.iter().any(|d| d.running)
                        || web::has_pending_downloads()
                    {
                        t.wake()
                    } else {
                        t.asleep = t.sleeping();
                        if t.asleep {
                            t.memory_target(true);
                        } else {
                            t.idle = Instant::now()
                        }
                    }
                }
            }
            Event::DropTab(i, j) => reorder(&mut self.tabs, &mut self.active, i, j),
            Event::Download(op) => {
                self.add_download(web::Download::new(op));
            }
            Event::DownloadProbe => {
                for res in web::take_probe_results() {
                    let Some(pending) = web::take_pending_probe(res.id) else {
                        continue;
                    };
                    if let Some(info) = res.probe {
                        if let Ok(job) = downloads::Job::prepare(
                            info,
                            pending.dest,
                            res.threads,
                            self.transfers.limiter.clone(),
                        ) {
                            unsafe {
                                let _ = pending.args.SetCancel(true);
                                let _ = pending.args.SetHandled(true);
                                let _ = pending.deferral.Complete();
                            }
                            self.add_download(web::Download::multi(job));
                            continue;
                        }
                    }
                    unsafe {
                        let _ = pending.deferral.Complete();
                    }
                    self.add_download(web::Download::new(pending.op));
                }
            }
            Event::Favicon(id) => {
                if self.prefs.icons {
                    if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                        web::request_icon(t, self.h)
                    }
                }
                return;
            }
            Event::Icon(id, url, icon,png) => {
                if self.prefs.icons {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id && t.url == url) {
                        self.tile_icons.remember(&self.prefs.tiles,&url,&png);
                        t.icon = Some(icon)
                    }
                }
            }
            Event::Media(id,u)=>{self.media_update(id,u);return;}
            Event::MediaDownload(id, dl) => { self.on_media_download(id, dl); return; }
            Event::MediaDownloadReady(res) => { self.on_media_download_ready(res); return; }
            Event::Mini(w,op)=>{self.mini_event(w,op);return;}
            Event::Audio(id, audible, muted) => {
                if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                    if t.audible==audible && t.muted==muted {return;}
                    if t.audible && !audible {
                        t.idle = Instant::now();
                    }
                    t.audible = audible;
                    t.muted = muted;
                    if audible {t.memory_target(false);}
                    if self.popup.media {self.refresh_media();}
                }
            }
            Event::Act(a) => {
                self.act(a);
                if matches!(a, A::Option(6 | 49 | 50)) { self.turbo_tick(); }
                if matches!(a, A::Look(choice) if choice.slider()) && self.style_drag.is_none() {
                    self.save();
                }
                if self.internal_page==0 && matches!(a, A::Select(_)) && self.tabs.iter().all(|t| t.web.is_none()) {
                    self.start_env_warmup();
                    self.turbo_tick();
                }
            }
            Event::Open(u) => {
                if self.current().web.is_some()
                    || !self.current().url.is_empty()
                    || self.current().pinned
                {
                    self.new_tab();
                }
                self.navigate(u);
            }
            Event::Edited => {
                self.suggest();
                return;
            }
            Event::Tips => {
                self.receive_tips();
                return;
            }
            Event::Online => {
                self.internet();
                return;
            }
            Event::Blur => {
                if !self.popup.downloads && !self.popup.media {self.hide_popup();}
                if unsafe { GetFocus() } != self.edit {
                    if std::mem::take(&mut self.home_input){self.layout(true);}
                    self.address();
                }
            }
            Event::Scroll(lines) => {
                let len = match self.internal_page {
                    0 => return,
                    1|2 => self.link_rows().len(),
                    3 => self.tab_rows().len(),
                    4 => self.download_rows().len(),
                    5 if self.appearance_open() => self.appearance_rows(),
                    5 => self.settings_rows().len(),
                    6 => self.tabs.len() + 4,
                    7 => self.shield_rows().len(),
                    8 => self.password_panel_rows().len(),
                    9 => self.extension_rows().len(),
                    10 => self.profile_rows().len(),
                    11 => self.update_rows().len(),
                    _ => self.items().len(),
                };
                let limit = len.saturating_sub(self.visible_rows());
                if self.scroll.wheel(lines, limit, self.prefs.motion) {
                    if self.scroll.start.is_some() {
                        self.motion.ensure_timer(self.h, true);
                    }
                    self.redraw_list();
                }
                return;
            }
            Event::PreviewTimer => {
                self.show_preview();
                return;
            }
            Event::Thumbnail(id, url, img) => {
                if !self.prefs.preview || !self.tabs.iter().any(|t| t.id == id && t.url == url)
                {
                    return;
                }
                self.preview.images.retain(|(k, _, _)| *k != id);
                self.preview.images.push_front((id, url, img));
                self.preview.images.truncate(8);
                if self.preview.shown == Some(id) {
                    unsafe {
                        InvalidateRect(self.preview.window, null(), 0);
                    }
                }
                return;
            }
            Event::Hover(x, y) => {
                if let Some(drag) = self.style_drag {
                    if x >= 0 {
                        if let Some(choice) = self.slider_at(drag, x) {
                            self.change_appearance(choice);
                            self.redraw_list();
                        }
                    }
                    return;
                }
                if self.split.is_some_and(|p|p.dragging){
                    if x>=0 && y>=0 {
                        let area=self.geometry().page;
                        self.split.as_mut().unwrap().resize(area,(x as f32/self.scale) as i32,(y as f32/self.scale) as i32);
                        self.layout(true);self.redraw();
                    }
                    return
                }
                let prev_cursor = self.cursor_px;
                self.cursor_px = (x, y);
                let a = self.at(x, y);
                self.preview_hover(a);
                if prev_cursor != self.cursor_px && self.ambient_home_active() {
                    self.motion.ensure_timer(self.h, true);
                }
                if self.hover == a {
                    if self.prefs.motion && self.motion.header_hover && prev_cursor.0 != x && design::glow() >= 20 {
                        let rect = RECT {
                            left: 0,
                            top: 0,
                            right: (self.w as f32 * self.scale).ceil() as i32,
                            bottom: (38. * self.scale).ceil() as i32,
                        };
                        unsafe {
                            InvalidateRect(self.h, &rect, 0);
                        }
                    }
                    return;
                }
                let was_header = self.motion.header_hover;
                self.motion.header_hover = y >= 0 && y < self.px(76);
                if self.motion.header_hover && !was_header && self.hover != A::None {
                    self.redraw(); // Clear the previous page target once.
                }
                self.hover = a;
                self.turbo_hover(a);
                self.motion.start_hover(self.h, self.prefs.motion);
                self.redraw_hover();
                return;
            }
            Event::Resize => self.layout(false),
            Event::Repaint => {}
            Event::Tick => {
                self.recovery.tick();
                self.shield.poll();
                if self.internal_page == 7 {
                    self.redraw()
                }
                if !self.is_gaming_throttled() && self.preview.capture.is_some_and(|(id, start)| {
                    id == self.current().id
                        && start.elapsed().as_millis() > 450
                        && !self.current().busy
                }) {
                    self.preview.capture = None;
                    if self.prefs.preview
                        && !self.current().capture
                        && self.current().web.is_some()
                        && unsafe { IsIconic(self.h) } == 0
                    {
                        unsafe {
                            web::thumbnail(self.current(), self.h);
                        }
                    }
                }
                self.manage();
                if !self.appearance_open() && (self.internal_page!=0 || self.current().web.is_some()) && !self.scene.is_empty() {
                    self.scene = vec![];
                    paint::release_studio_layers();
                }
                self.save();
                self.tick_downloads();
                self.turbo_tick();
                if self.popup.media {self.refresh_media();}
                let mut st = SYSTEMTIME::default();
                unsafe {
                    GetLocalTime(&mut st);
                }
                if self.until.is_some_and(|t| Instant::now() >= t) {
                    self.until = None;
                    self.message.clear();
                    self.link_undo = None;
                } else {
                    if !self.message.is_empty()
                        && self.until.is_some_and(|u| {
                            u.saturating_duration_since(Instant::now()).as_millis() <= 1100
                        })
                    {
                        self.motion.ensure_timer(self.h, self.prefs.motion);
                    }
                    if self.minute == st.wMinute || self.current().web.is_some() {
                        return;
                    }
                }
                self.minute = st.wMinute;
            }
            Event::Source(id) | Event::Busy(id, _) | Event::Title(id, _) => {
                if matches!(e, Event::Busy(_,true)) && self.current().id == id {
                    self.stop_hints();
                }
                if matches!(e,Event::Busy(_,true)) && self.mini.as_ref().is_some_and(|m|m.id==id){self.close_mini();}
                let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                let t = &mut self.tabs[i];
                if let Event::Title(_, s) = e {
                    if s==t.title {return;}
                    self.dirty=true;
                    if let Some((name, _)) = self.history.iter_mut().find(|(_, url)| url == &t.url)
                    {
                        if self.prefs.history {
                            *name = s.clone();
                            self.link_search.invalidate(2);
                        }
                    }
                    t.title = s;
                    if !matches!(self.internal_page,2|3|6) {
                        let strip=RECT{left:0,top:0,right:self.px(self.w),bottom:self.px(38)};
                        unsafe { InvalidateRect(self.h,&strip,0); }
                        return;
                    }
                } else {
                    if let Event::Busy(_, busy) = e {
                        preconnect::record_first_busy(self.first.elapsed(), busy);
                        t.busy = busy;
                        if busy {
                            t.media=Default::default();
                            t.translate.reset();
                        }
                        t.health.loading(busy);
                        if !busy { t.batch = batch::State::Idle; }
                        if busy {
                            self.preview.images.retain(|(key, _, _)| *key != id);
                            self.passwords.clear_autofilled(id);
                        }
                        if !busy && self.active == i {
                            self.preview.capture = self.prefs.preview.then(||(id, Instant::now()));
                        }
                        t.probe = None;
                        t.idle = Instant::now();
                        if self.active == i {
                            self.motion.sync_loading(self.h, self.prefs.motion, busy);
                        }
                    }
                    if let Some(url) = t.web.as_ref().and_then(|v| v.url().ok()) {
                        if url == "about:blank" && t.busy && allowed(&t.url) {
                            return;
                        }
                        if matches!(e,Event::Source(_)) && t.url==url {return;}
                        if t.url != url {
                            t.icon = None;
                            self.passwords.clear_autofilled(id);
                        }
                        t.url = url;
                        if matches!(e, Event::Busy(_, false)) {
                            self.remember(i);
                            if self.prefs.icons {
                                web::request_icon(&self.tabs[i], self.h)
                            }
                            if self.active == i && self.find.open && !self.find.query.is_empty() {
                                self.run_find(0);
                            }
                        }
                        if self.active == i && unsafe { GetFocus() } != self.edit {
                            self.address();
                        }
                    }
                    if matches!(e, Event::Busy(..)) && self.current().id == id {
                        self.update_priority();
                    }
                }
            }
        }
        self.redraw();
    }
    fn handle_permission_request(&mut self, id: u64, req: web::PermissionReq) {
        let existing = if self.profiles.guest {
            self.session_perms
                .iter()
                .find(|p| p.origin == req.origin && p.kind == req.kind)
                .map(|p| p.allow)
        } else {
            self.prefs
                .site_perms
                .iter()
                .find(|p| p.origin == req.origin && p.kind == req.kind)
                .map(|p| p.allow)
        };
        let decision = match existing {
            Some(allow) => Some(allow),
            None => {
                let kind_tr = i18n::tr(web::permission_kind_label(req.kind));
                let prompt = i18n::tr("Разрешить сайту {} доступ к {}?")
                    .replacen("{}", &req.origin, 1)
                    .replacen("{}", &kind_tr, 1);
                let ans = unsafe {
                    MessageBoxW(
                        self.h,
                        wide(&prompt).as_ptr(),
                        i18n::wide_tr("Avello · Разрешения сайта").as_ptr(),
                        MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2,
                    )
                };
                match ans {
                    IDYES => Some(true),
                    IDNO => Some(false),
                    _ => None,
                }
            }
        };
        unsafe {
            if let Some(allow) = decision {
                if existing.is_none() {
                    let rule = profile::SitePerm {
                        origin: req.origin.clone(),
                        kind: req.kind.to_string(),
                        allow,
                    };
                    if self.profiles.guest {
                        self.session_perms.push(rule);
                    } else {
                        self.prefs.site_perms.push(rule);
                        self.dirty = true;
                        self.save();
                    }
                }
                let state = if allow {
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW
                } else {
                    COREWEBVIEW2_PERMISSION_STATE_DENY
                };
                let _ = req.args.SetState(state);
                if allow && req.capture {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                        t.capture = true;
                        t.wake();
                    }
                }
            } else {
                // Cancel is a one-time refusal, without a second runtime prompt.
                // Older runtimes would persist a denial, so defer to their own UI.
                let _ = req.args.SetState(if req.transient {
                    COREWEBVIEW2_PERMISSION_STATE_DENY
                } else {
                    COREWEBVIEW2_PERMISSION_STATE_DEFAULT
                });
            }
        }
    }
    fn act(&mut self, a: A) {
        self.settings_cache = None;
        self.clear_preview();
        if self.full.is_some() && !matches!(a,A::Mute(_) | A::None){self.exit_fullscreen(true);}
        if let A::Media(op)=a {self.media_action(op);return;}
        if a==A::DownloadPopup {
            if self.popup.downloads {self.hide_popup();} else {self.show_download_popup();}
            return;
        }
        if let A::Tip(key, index) = a {
            self.tip_key(key, index);
            return;
        }
        if a == A::Enter && self.popup.selected.is_some() {
            self.tip_key(13, None);
            return;
        }
        self.hide_popup();
        let i = self.active;
        match a {
            A::Protect(j) => {
                if let Some(host) = self.tabs.get(j).and_then(|t| policy::host(&t.url)) {
                    if self.prefs.exceptions.contains(&host) {
                        self.prefs.exceptions.retain(|h| h != &host);
                        self.apply_policy();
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
            A::Split(other)=>self.split_action(other),
            A::AdjustPair(op)=>self.adjust_pair(op),
            A::PairMenu=>self.pair_menu(),
            A::CopyClean(j)=>self.copy_clean(j),
            A::TranslateMenu => self.translate_menu_for(self.current().id),
            A::Translate(id) => self.translate_menu_for(id),
            A::TranslateOriginal(id) => self.restore_translate(id),
            A::Menu(tab) => self.menu(tab),
            A::Download(j, op) => self.download_action(j, op),
            A::DownloadMenu(j) => self.download_menu(j),
            A::Downloads(control) => self.download_control(control),
            A::Mute(j) => {
                let idx = if j == usize::MAX { i } else { j };
                if let Some(t) = self.tabs.get_mut(idx) {
                    if let Some(v) = &t.web {
                        let next = !t.muted;
                        if web::set_muted(v, next) {
                            t.muted = next;
                            self.notify(if next {
                                "Звук отключён"
                            } else {
                                "Звук включён"
                            });
                        }
                    }
                }
            }
            A::Find(3) if matches!(self.internal_page,1|2|3|4|5|8)=> unsafe{
                SetFocus(self.passwords.search_edit);
                SendMessageW(self.passwords.search_edit,EM_SETSEL,0,-1);
            },
            A::Find(op) => self.find_action(op),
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
                    if pages::route(&t.url)!=0 {self.activate(j);return;}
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
            A::UndoLink => self.undo_link_removal(),
            A::New => {
                self.new_tab();
                self.act(A::Focus)
            }
            A::Incognito | A::IncognitoLink => {
                if profiles::spawn_incognito(None).is_ok() {
                    self.notify("Открыто окно инкогнито");
                } else {
                    self.notify("Не удалось открыть окно инкогнито");
                }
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
                    if self.closed.len() > CLOSED_LIMIT {
                        self.closed.pop_front();
                    }
                }
                let return_to = if self.active==j && self.internal_page!=0 {self.current().source_id} else {None};
                if self.tabs[j].media.floating.is_some(){self.close_mini();}
                let closed_id = self.tabs.remove(j).id;
                let mut survivor=return_to.and_then(|id|self.tabs.iter().position(|t|t.id==id));
                if let Some(pair)=self.split.filter(|p|p.has(closed_id)){
                    self.split=None;
                    survivor=self.tabs.iter().position(|t|pair.has(t.id));
                }
                self.preview.images.retain(|(id, _, _)| *id != closed_id);
                self.passwords.on_tab_closed(closed_id);
                if self.tabs.is_empty() {
                    self.next += 1;
                    self.tabs.push(Tab {
                        zoom: self.prefs.zoom,
                        ..Tab::blank(self.next)
                    });
                }
                self.active = if let Some(other)=survivor{other}else if j < i {
                    i - 1
                } else {
                    i.min(self.tabs.len() - 1)
                };
                self.activate(self.active);
            }
            A::Back if self.internal_page!=0 => {
                if let Some(j)=self.current().source_id.and_then(|id| self.tabs.iter().position(|t|t.id==id)) {
                    self.activate(j);
                } else if i>0 {self.activate(i-1);}
            }
            A::Reload if self.internal_page == 7 => self.shield_action(shield::Action::Reload),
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
            A::MoreTools=>self.tools_menu(),
            A::Focus | A::HomeSearch => unsafe {
                let center=a==A::HomeSearch && self.current().url.is_empty() && self.current().web.is_none();
                if self.home_input!=center {self.home_input=center;self.layout(true);}

                SetFocus(self.edit);
                // Focus notifications can arrive while the action dispatcher holds APP.
                self.motion.start_focus(self.h, self.prefs.motion, true);
                SendMessageW(self.edit, EM_SETSEL, 0, -1);
                InvalidateRect(self.edit, null(), 0);
            },
            A::Escape => {
                self.address();
                if std::mem::take(&mut self.home_input){self.layout(true);}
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
                let entries = [
                    ("Авто · Windows", A::Look(appearance::Choice::Mode(0))),
                    ("Avello Light", A::Palette(1)), ("Avello Dark", A::Palette(0)),
                    ("",A::None), ("Галерея тем…",A::Option(40))
                ];
                let choice=actions::choose(self.h,&entries);
                if choice!=A::None { self.act(choice); }
                return;
            }
            A::Look(choice) => self.change_appearance(choice),
            A::Palette(i) if i<2 => self.change_appearance(appearance::Choice::Mode(2-i)),
            A::Shield(i) => self.shield_action(i),
            A::Password(op) => self.password_action(op),
            A::PasswordEntry(id, op) => self.password_entry_action(id, op),
            A::PasswordOffer(save) => self.password_offer_action(save),
            A::DevTools | A::ViewSource => {
                if let Some(view) = &self.current().web {
                    if a == A::DevTools {
                        if unsafe { view.webview().OpenDevToolsWindow() }.is_err() {
                            self.notify("Не удалось открыть DevTools");
                        }
                    } else {
                        tools::request(view, self.h);
                    }
                } else {
                    self.notify("Сначала откройте сайт");
                }
            }
            A::Print => {
                if let Some(view) = &self.current().web {
                    if !tools::print_page(view) {
                        self.notify("Печать недоступна для этой страницы");
                    }
                } else {
                    self.notify("Сначала откройте сайт");
                }
            }
            A::SavePage => {
                if let Some(view) = &self.current().web {
                    if !tools::save_page(view) {
                        self.notify("Сохранение страницы недоступно");
                    }
                } else {
                    self.notify("Сначала откройте сайт");
                }
            }
            A::Extension(op) => self.extension_action(op),
            A::ExtensionItem(idx, op) => self.extension_item_action(idx, op),
            A::Profile(op) => self.profile_action(op),
            A::ProfileItem(idx, op) => self.profile_item_action(idx, op),
            A::Update(op) => self.update_action(op),
            A::BookmarksMenu => self.bookmarks_menu(),
            A::BookmarkOp(_) => {}
            A::LinkEdit(index) if self.internal_page == 1 => self.edit_bookmark(index),
            A::LinkRemove(page, index) if self.internal_page == page => {
                self.remove_link_entry(page, index)
            }
            A::LinkMenu(page, index) if self.internal_page == page => {
                self.link_context_menu(page, index)
            }
            A::CopyLink(page, index) if self.internal_page == page => {
                self.copy_link_entry(page, index)
            }
            A::Page(p) => self.open_page(p),
            A::Group(g) if g<pages::GROUPS.len() && self.internal_page!=0 => {
                if self.internal_page!=5 {self.open_page(5);}
                self.scroll=Default::default();
                self.settings_group = g;
                self.offset=0;
                self.settings_query.clear();
                unsafe { SetWindowTextW(self.passwords.search_edit,wide("").as_ptr()); }
            }
            A::Mark => {
                let u = self.current().url.clone();
                if !allowed(&u) {
                    return;
                }
                if let Some(index) = self.marks.iter().position(|(_, url)| url == &u) {
                    self.remove_link_entry(1, index);
                } else {
                    self.marks.insert(0, (self.current().title.clone(), u));
                    if self.recovery.save_marks(&self.marks).is_err() {
                        self.marks.remove(0);
                        self.notify("Ошибка записи закладок");
                    } else {
                        self.link_search.invalidate(1);
                        self.notify("Добавлено в закладки");
                    }
                }
            }
            A::Link(j) => if let Some(tile)=self.prefs.tiles.get(j){self.navigate(tile.url.clone())}else{self.edit_link(None)},
            A::EditLink(j)=>self.link_menu(j),
            A::NextLinks=>self.tile_page=self.tile_page.wrapping_add(1),
            A::Item(j) => {
                if let Some((_, s)) = self.items().get(j) {
                    let u = s.clone();
                    self.new_tab();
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
            A::TrimRam => self.trim_memory(true),
            _ => {}
        }
    }
    fn trim_memory(&mut self, manual: bool) {
        self.recent_view = None;
        unsafe {
            self.paint_buf.release();
        }
        self.home_preview.take();
        paint::release_studio_layers();
        self.preview.images.clear();
        if self.current().web.is_some() {
            self.scene = Vec::new();
        }
        let mut slept = 0usize;
        if manual {
            let downloading =
                self.downloads.iter().any(|d| d.running) || web::has_pending_downloads();
            for (idx, t) in self.tabs.iter_mut().enumerate() {
                if idx == self.active || self.split.is_some_and(|p|p.has(t.id))
                    || t.pinned
                    || t.capture || t.audible || t.media.protected()
                    || t.busy
                    || self.prefs.protected(&t.url)
                {
                    continue;
                }
                if t.web.is_some() {
                    t.memory_target(true);
                    if !downloading && !t.asleep && !t.pending && t.suspend(self.h) {
                        slept += 1;
                    }
                }
            }
        }
        resources::trim_working_set();
        if manual {
            self.monitor = Default::default();
            self.monitor.update(&self.tabs);
            self.notify(&if slept > 0 {
                format!("ОЗУ очищено · усыплено вкладок: {slept}")
            } else {
                "Рабочая память освобождена".into()
            });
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
        WM_SETTINGCHANGE | WM_THEMECHANGED => { send(h, Event::SystemColors); }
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
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.motion.sync_refresh(h, b.prefs.target_hz);
                    }
                }
            });
            send(h, Event::Resize);
            return 0;
        }
        0x007E => {
            // WM_DISPLAYCHANGE: re-read monitor refresh rate.
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.motion.sync_refresh(h, b.prefs.target_hz);
                    }
                }
            });
            return 0;
        }
        WM_SIZE if w == SIZE_MINIMIZED as usize => {
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.motion.stop_timer(h);
                        b.paint_buf.release();
                        b.home_preview.take();
                        paint::release_studio_layers();
                        b.scene = Vec::new();
                        resources::trim_working_set();
                    }
                }
            });
            return 0;
        }
        WM_SIZE if w != SIZE_MINIMIZED as usize => {
            // The OS runs a nested message loop while a window edge is dragged.
            let applied = APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.layout(false);
                        b.sync_ambient_timer();
                        b.updater.overlay.reposition(h);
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
        WM_MOVE | WM_ENTERSIZEMOVE | WM_ACTIVATEAPP if m != WM_ACTIVATEAPP || w == 0 => {
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        b.hide_popup();
                        b.clear_preview();
                        if m == WM_MOVE {
                            b.updater.overlay.reposition(h);
                        }
                    }
                }
            });
        }
        WM_COMMAND if w >> 16 == EN_CHANGE as usize => {
            let target = l as HWND;
            let ev = APP.with(|a| {
                a.try_borrow().ok().and_then(|b| {
                    let b = b.as_ref()?;
                    if target == b.edit && GetFocus() == target {
                        Some(Event::Edited)
                    } else if target == b.passwords.search_edit {
                        Some(Event::PasswordSearch)
                    } else if target == b.find.edit {
                        Some(Event::FindQuery)
                    } else {
                        None
                    }
                })
            });
            if let Some(ev) = ev {
                send(h, ev);
            }
            return 0;
        }
        WM_COMMAND if w >> 16 == EN_KILLFOCUS as usize => {
            let target = l as HWND;
            let is_edit = APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        if b.edit == target {
                            b.motion.start_focus(h, b.prefs.motion, false);
                            return true;
                        }
                    }
                }
                false
            });
            if is_edit {
                send(h, Event::Blur);
            }
            return 0;
        }
        WM_COMMAND if w >> 16 == EN_SETFOCUS as usize => {
            let target = l as HWND;
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        if b.edit == target {
                            b.motion.start_focus(h, b.prefs.motion, true);
                        }
                    }
                }
            });
            InvalidateRect(h, null(), 0);
            return 0;
        }
        WM_MOUSEWHEEL => {
            send(h, Event::Scroll(-((w >> 16) as i16 as i32)));
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let deferred = APP.with(|a| {
                let Ok(mut state) = a.try_borrow_mut() else { return true };
                if let Some(b) = state.as_mut() {
                    b.paint(dc, ps.rcPaint);
                }
                false
            });
            EndPaint(h, &ps);
            // WebView creation can pump a nested window loop. BeginPaint
            // already validated the damage, so retry outside the borrow.
            if deferred { send(h, Event::Repaint); }
            return 0;
        }
        WM_CTLCOLORSTATIC if l != 0 && GetDlgCtrlID(l as HWND) == first_frame::CONTROL => {
            return design::page_brush(w as HDC);
        }
        WM_CTLCOLOREDIT if l != 0 => return design::edit_color(w as HDC),
        WM_RBUTTONUP => {
            let download = APP.with(|a| a.try_borrow().ok().and_then(|app| {
                match app.as_ref()?.at(x,y) {
                    A::Download(id,_) | A::DownloadMenu(id) => Some(id),
                    _ => None,
                }
            }));
            if let Some(id) = download {
                send(h,Event::Act(A::DownloadMenu(id)));
                return 0;
            }
            if APP.with(|a| a.try_borrow().ok().is_some_and(|b|b.as_ref().is_some_and(|b|b.at(x,y)==A::Divider))){
                send(h,Event::Act(A::PairMenu));return 0;
            }
            if let Some(A::Link(j))=APP.with(|a|a.try_borrow().ok().and_then(|b|b.as_ref().map(|b|b.at(x,y)))){
              send(h,Event::Act(A::EditLink(j)));return 0
            }
            let link_row = APP.with(|a| {
                a.try_borrow().ok().and_then(|b| {
                    b.as_ref().and_then(|b| {
                        if matches!(b.internal_page, 1 | 2) {
                            if let A::Item(j) = b.at(x, y) {
                                return Some((b.internal_page, j));
                            }
                        }
                        None
                    })
                })
            });
            if let Some((page, j)) = link_row {
                send(h, Event::Act(A::LinkMenu(page, j)));
                return 0;
            }
            let tab = APP.with(|a| {
                a.try_borrow().ok().and_then(|b| {
                    b.as_ref().and_then(|b| match b.at(x, y) {
                        A::Select(j) | A::Close(j) | A::Mute(j) => Some(j),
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
            let picked = APP.with(|a| {
                let mut app = a.try_borrow_mut().ok()?;
                let b = app.as_mut()?;
                if let Some(drag) = b.style_drag.take() {
                    return Some(b.slider_at(drag, x).map_or(A::None, A::Look));
                }
                if let Some(p)=b.split.as_mut().filter(|p|p.dragging){
                    p.dragging=false;b.redraw();return Some(A::None)
                }
                if let Some((from,sx,sy))=b.tile_drag.take(){
                    let target=b.at(x,y);
                    b.redraw();
                    if target==A::Link(from) && (x-sx).abs()+(y-sy).abs()<=b.px(6){
                        return Some(target);
                    }
                    if let A::Link(to)=target{
                        if start::reorder(&mut b.prefs.tiles,from,to){b.dirty=true;b.save();}
                    }
                    return Some(A::None)
                }
                None
            });
            if let Some(a) = picked {
                ReleaseCapture();
                send(h, Event::Act(a));
                return 0;
            }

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
                        b.style_drag = None;
                        b.drag = None;
                        if let Some(p)=b.split.as_mut(){p.dragging=false;}
                        if b.tile_drag.take().is_some(){b.redraw();}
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
                if !matches!(a,A::HomeSearch|A::Focus){SetFocus(h);}
                if let A::Look(choice) = a {
                    if choice.slider() {
                        SetCapture(h);
                        APP.with(|app| if let Some(b) = app.borrow_mut().as_mut() {
                            b.style_drag = Some(choice);
                        });
                    }
                }
                if a==A::Divider{
                    SetCapture(h);
                    APP.with(|app|if let Some(p)=app.borrow_mut().as_mut().and_then(|b|b.split.as_mut()){p.dragging=true;});
                    return 0
                }
                if let A::Link(i)=a{
                    if i!=usize::MAX {
                        SetCapture(h);
                        APP.with(|app|if let Some(b)=app.borrow_mut().as_mut(){
                            b.tile_drag=Some((i,x,y));
                        });
                        return 0
                    }
                }
                if let A::Select(i) = a {
                    if APP.with(|a| {
                        a.borrow()
                            .as_ref()
                            .is_some_and(|b| y < b.px(38) || b.internal_page == 3)
                    }) {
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
        translate::READY => {
            send(h, Event::TranslateReady);
            return 0;
        }
        n if n == WM_APP + 5 => {
            send(h, Event::Tips);
            return 0;
        }
        n if n == WM_APP + 6 => {
            send(h, Event::ExtDownloaded);
            return 0;
        }
        n if n == WM_APP + 7 => {
            send(h, Event::UpdateResult);
            return 0;
        }
        n if n == WM_APP + 10 => {
            send(h, Event::UpdateProgress);
            return 0;
        }
        n if n == WM_APP + 11 => {
            send(h, Event::Act(A::Update(w as u8)));
            return 0;
        }
        n if n == WM_APP + 9 => {send(h,Event::ThemeReady);return 0;}
        n if n == WM_APP + 8 => {
            send(h, Event::DownloadProbe);
            return 0;
        }
        WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
            let mut pos = POINT::default();
            GetCursorPos(&mut pos);
            ScreenToClient(h, &mut pos);
            if APP.with(|a| {
                a.try_borrow()
                    .ok()
                    .and_then(|app| app.as_ref().map(|b| b.at(pos.x, pos.y) == A::UndoLink))
                    .unwrap_or(false)
            }) {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            if let Some(vertical)=APP.with(|a|{
                let app=a.try_borrow().ok()?;
                let b=app.as_ref()?;let p=b.split?;
                (p.dragging||b.at(pos.x,pos.y)==A::Divider).then(||p.vertical(b.geometry().page))
            }){
                SetCursor(LoadCursorW(null_mut(),if vertical{IDC_SIZENS}else{IDC_SIZEWE}));return 1;
            }
        }
        WM_TIMER if w==media::full::TIMER=>{
            KillTimer(h,w);
            APP.with(|a|if let Ok(mut state)=a.try_borrow_mut(){
                if let Some(s)=state.as_mut().and_then(|b|b.full.as_mut()){s.hide_banner();}
            });
            return 0;
        }
        WM_TIMER if w == turbo::HOVER_TIMER => {
            KillTimer(h,w);
            send(h, Event::TurboDwell);
            return 0;
        }
        WM_TIMER if w == batch::TIMER => {
            KillTimer(h,w);
            send(h,Event::AdvanceBatch);
            return 0;
        }
        WM_TIMER if w == 8 => {
            KillTimer(h, 8);
            send(h, Event::AutoUpdateCheck);
            return 0;
        }
        WM_TIMER if w == 7 => {
            KillTimer(h, 7);
            send(h, Event::ClipboardClear);
            return 0;
        }
        WM_TIMER if w == 6 => {
            KillTimer(h, w);
            send(h, Event::PreviewTimer);
            return 0;
        }
        WM_TIMER if w == 3 => {
            KillTimer(h, 3);
            send(h, Event::Online);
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
        let active_ctx = profiles::init_from_args();
        let bg_dir = path();
        if std::fs::create_dir_all(&bg_dir).is_err() {
            return;
        }
        let bg_root = profiles::active_root();
        let bg_guest = active_ctx.guest;
        let dl_limiter = downloads::Limiter::new(0);
        let startup_job = Some(std::thread::spawn(move || BgStartup {
            vault: if bg_guest {
                (Default::default(), false)
            } else {
                passwords::load_vault(&bg_dir)
            },
            updater: updater::Manager::load(&bg_root),
            downloads: (!bg_guest).then(|| downloads::Manager::load_records(&bg_dir)),
        }));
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
        address::attach(edit);
        let search_edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | ES_AUTOHSCROLL as u32,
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
            search_edit,
            EM_SETCUEBANNER,
            1,
            wide("Поиск паролей...").as_ptr() as isize,
        );
        let find_edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            null(),
            WS_CHILD | ES_AUTOHSCROLL as u32,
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
            find_edit,
            EM_SETCUEBANNER,
            1,
            wide("Найти на странице...").as_ptr() as isize,
        );
        let (recovery, mut profile, marks) = Recovery::open(path(), active_ctx.guest);
        if active_ctx.incognito {
            let reg = profiles::Registry::load(&active_ctx.root);
            let src_dir = profiles::profile_dir(&active_ctx.root, &reg.active);
            if let Ok(bytes) = std::fs::read(src_dir.join("profile.json")) {
                if let Ok(src) = serde_json::from_slice::<Profile>(&bytes) {
                    profile.prefs.lang = src.prefs.lang;
                    profile.prefs.engine = src.prefs.engine;
                    profile.prefs.shield = src.prefs.shield.for_incognito();
                    profile.prefs.zoom = src.prefs.zoom;
                    profile.prefs.motion = src.prefs.motion;
                    profile.prefs.target_hz = src.prefs.target_hz;
                    profile.prefs.cpu_count = src.prefs.cpu_count;
                    profile.prefs.ram_gb = src.prefs.ram_gb;
                    profile.prefs.appearance.density = src.prefs.appearance.density;
                    profile.prefs.appearance.font = src.prefs.appearance.font;
                    profile.prefs.appearance.radius = src.prefs.appearance.radius;
                    profile.prefs.appearance.dividers = src.prefs.appearance.dividers;
                    profile.prefs.appearance.compact_nav = src.prefs.appearance.compact_nav;
                    profile.prefs.appearance.strong_focus = src.prefs.appearance.strong_focus;
                }
            }
            profile.prefs.light = false;
            profile.prefs.palette = 0;
            profile.prefs.accent = 1;
            profile.prefs.wallpaper = start::PLAIN;
            profile.prefs.glass = false;
            profile.prefs.theme_id.clear();
            profile.prefs.applied = Default::default();
            profile.prefs.history = false;
            profile.prefs.passwords = false;
            profile.prefs.forms = false;
            profile.prefs.restore = false;
            profile.prefs.google_tips = false;
            profile.prefs.preview = false;
            profile.prefs.preload = turbo::Preload::Off;
        }
        profile.prefs.restore_theme();
        if !active_ctx.incognito {
            profile.prefs.sync_system_theme();
        }
        let budget=limits::Budget::apply(&mut profile.prefs);
        let (mut tabs, active) = recovery.restore(&mut profile);
        let cli_urls: Vec<String> = std::env::args().skip(1).filter(|s| allowed(s)).collect();
        let launching = !cli_urls.is_empty() || allowed(&tabs[active].url);
        let wallpaper_job = if !launching
            && profile.prefs.wallpaper == themes::IMPORTED
            && !profile.prefs.theme_id.is_empty()
        {
            let theme_id = profile.prefs.theme_id.clone();
            Some(std::thread::spawn(move || {
                themes::image(&theme_id).map(|pixels| (theme_id, pixels))
            }))
        } else {
            None
        };
        let next = tabs.iter().map(|t| t.id).max().unwrap_or(1);
        for t in &mut tabs {
            if t.url.is_empty() {
                t.zoom = profile.prefs.zoom
            }
        }
        let dl_threads = Arc::new(AtomicUsize::new(profile.prefs.valid_threads()));
        dl_limiter.set(profile.prefs.download_kib);
        let transfers = downloads::Manager::empty(dl_limiter, active_ctx.guest);
        let downloads = Vec::new();
        let mut b = Browser {
            first_frame: None,
            split:None,
            h,
            edit,
            home_input:false,
            theme_job:None,
            child_state: [None; 3],
            shown_id: 0,
            recent_view: None,
            warm_env: None,
            warming_env: false,
            turbo: Default::default(),
            full:None,
            mini:None,
            popup: suggest::Popup {
                window: suggest::create(h, instance),
                ..Default::default()
            },
            font: null_mut(),
            paint_buf: Default::default(),
            home_preview: Default::default(),
            motion: Default::default(),
            style_drag:None,edit_family:"",settings_group:0,settings_query:String::new(),settings_cache:None,
            link_search: Default::default(),
            preview: Default::default(),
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
            cursor_px: (-1, -1),
            internal_page: 0,
            offset: 0,
            scroll: Default::default(),
            scene: vec![],
            tile_page:0,budget,
            tile_drag: None,
            tile_icons: start::Icons::default(),
            game_active: false,
            launching,
            passwords: passwords::Manager::new(Default::default(), false, search_edit),
            find: find::State::new(find_edit),
            extensions: extensions::Manager::load(&path()),
            profiles: profiles::Manager::new(active_ctx),
            session_perms: vec![],
            permission_gate: Default::default(),
            recovery,
            updater: updater::Manager::default(),
            shield: shield::Engine::deferred(profile.prefs.shield.clone()),
            prefs: profile.prefs,
            dirty: false,
            closed: profile.closed,
            downloads,
            transfers,
            download_threads: dl_threads,
            drag: None,
            history: profile.history,
            marks,

            message: String::new(),
            until: None,
            link_undo: None,
            minute: 61,
            first,
            startup_job,
            wallpaper_job,
        };
        b.layout(false);
        b.motion.sync_refresh(h, b.prefs.target_hz);
        b.dirty = false;
        b.theme();
        SendMessageW(
            search_edit,
            EM_SETCUEBANNER,
            1,
            i18n::wide_tr("Поиск паролей...").as_ptr() as isize,
        );
        SendMessageW(
            find_edit,
            EM_SETCUEBANNER,
            1,
            i18n::wide_tr("Найти на странице...").as_ptr() as isize,
        );
        b.update_window_title();
        if std::env::args().any(|s| s == "--update-reverted") {
            b.notify("Обновление не удалось. Возвращена предыдущая версия");
        } else if let Some(message) = b.recovery.notice {
            b.notify(message);
        }
        let start_auto_update = !active_ctx.guest && b.prefs.auto_update;
        APP.with(|a| *a.borrow_mut() = Some(b));
        ShowWindow(h, SW_SHOWMAXIMIZED);
        UpdateWindow(h);
        preconnect::record_native_show(first.elapsed());
        SetTimer(h, 1, 1000, None);
        if start_auto_update {
            SetTimer(h, 8, 4000, None);
        }
        send(h, Event::FinishStartup);
        let mut urls = cli_urls.into_iter().peekable();
        if urls.peek().is_none() {
            send(h, Event::Act(A::Select(active)))
        }
        if let Some(first) = urls.next() {
            send(h, Event::Open(first));
        }
        if urls.peek().is_some() {
            send(h, Event::Background(urls.collect()));
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let mut action = A::None;
            let mut handled = false;
            if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
                if tools::source_key(&msg) { continue; }
                if msg.hwnd == find_edit {
                    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
                    let shift = GetKeyState(VK_SHIFT as i32) < 0;
                    match msg.wParam {
                        65 | 70 if ctrl => {
                            SendMessageW(find_edit, EM_SETSEL, 0, -1);
                            handled = true;
                        }
                        27 if !shift => {
                            action = A::Find(0);
                            handled = true;
                        }
                        13 | 114 => {
                            action = A::Find(if shift { 1 } else { 2 });
                            handled = true;
                        }
                        _ => action = shortcut(msg.wParam as u32),
                    }
                } else if msg.hwnd == search_edit {
                    match msg.wParam {
                        65 if GetKeyState(VK_CONTROL as i32) < 0 => {
                            SendMessageW(search_edit, EM_SETSEL, 0, -1);
                            handled = true;
                        }
                        27 if GetKeyState(VK_SHIFT as i32) >= 0 => {
                            if GetWindowTextLengthW(search_edit) > 0 {
                                SetWindowTextW(search_edit, wide("").as_ptr());
                            } else {
                                SetFocus(h);
                            }
                            handled = true;
                        }
                        13 => handled = true,
                        _ => action = shortcut(msg.wParam as u32),
                    }
                } else {
                    let tips = msg.hwnd == edit
                        && APP.with(|a| {
                            a.borrow()
                                .as_ref()
                                .is_some_and(|b| !b.popup.list.is_empty())
                        });
                    action = match msg.wParam {
                        27 if APP.with(|a|a.borrow().as_ref().is_some_and(|b|b.popup.media))=>A::Media(media::Control::Panel),
                        27 if APP.with(|a|a.borrow().as_ref().is_some_and(|b|b.popup.downloads))=>A::DownloadPopup,
                        38 | 40 | 27 if tips => A::Tip(msg.wParam as u32, None),
                        9 if tips && GetKeyState(VK_CONTROL as i32) >= 0 => A::Tip(9, None),
                        46 if tips && GetKeyState(VK_SHIFT as i32) < 0 => A::Tip(46, None),
                        13 if msg.hwnd == edit => A::Enter,
                        65 if msg.hwnd == edit && GetKeyState(VK_CONTROL as i32) < 0 => {SendMessageW(edit,EM_SETSEL,0,-1);A::None},
                        27 if msg.hwnd == edit && GetKeyState(VK_SHIFT as i32) >= 0 => A::Escape,
                        _ => shortcut(msg.wParam as u32),
                    };
                }
            }
            if action != A::None {
                send(h, Event::Act(action));
            } else if !handled {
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
        b.exit_fullscreen(false);
        b.close_mini();
        b.finish_startup();
        b.finish_downloads();
        b.recovery.force_backup();
        b.dirty = true;
        b.save();
        if !b.dirty {
            b.recovery.clean_exit();
        }
        passwords::maybe_clear_clipboard(h, &mut b.passwords.clipboard_seq);
        let font = b.font;
        drop(b);
        view_state::write_trace_if_requested();
        shield::write_trace_if_requested();
        preconnect::write_trace_if_requested();
        DestroyWindow(h);
        paint::shutdown_layers();
        paint::clear_font_cache();
        DeleteObject(font);
        drop(_lock);
        profiles::cleanup_guest_dir();

        CoUninitialize();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queued_pointer_updates_preserve_input_barriers() {
        // Null HWND posts only to this test thread, never to another app.
        let h = null_mut();
        send(h, Event::Hover(1, 2));
        send(h, Event::Hover(3, 4));
        send(h, Event::Act(A::New));
        send(h, Event::Hover(5, 6));
        send(h, Event::Resize);
        send(h, Event::Resize);
        send(h, Event::Repaint);
        send(h, Event::Repaint);
        QUEUE.with(|q| {
            let events = q.take().into_iter().collect::<Vec<_>>();
            assert!(matches!(&events[..], [Event::Hover(3,4), Event::Act(A::New),
                Event::Hover(5,6), Event::Resize, Event::Repaint]));
        });
    }
    #[test]
    fn addresses() {
        assert_eq!(resolve("example.org", 0), "https://example.org");
        assert_eq!(resolve("localhost:8080", 0), "http://localhost:8080");
        assert!(resolve("погода сегодня", 0).contains("search?q="));
        assert!(!allowed("javascript:alert(1)"));
        assert!(!allowed("file:///c:/"));
    }
    #[test]
    fn edges() {
        let r = R(5, 4, 15, 10);
        assert!(r.has(5, 4));
        assert!(!r.has(20, 6));
    }
}
