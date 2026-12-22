use super::*;
use landscape::mix;
use std::cell::Cell;

// Name, window, raised field, text, secondary text, hover, light mode.
pub const THEMES:[(&str,u32,u32,u32,u32,u32,bool);9]=[
    ("Avello Dark",0x0d0f14,0x161922,0xf3f5f9,0x8f97a8,0x222633,false),
    ("Avello Light",0xeaf0f8,0xffffff,0x15203b,0x485a74,0xd6e1ef,true),
    ("Графит",0x141416,0x252528,0xf6f5f8,0xbdbcc5,0x37373b,false),
    ("Океан",0x081d29,0x113346,0xe9fbff,0xa1c8d7,0x1c465a,false),
    ("Шалфей",0xe3ede7,0xf8fcf9,0x152f27,0x415e53,0xcddfd5,true),
    ("Песок",0xf2e9da,0xfffaf2,0x362b23,0x685848,0xe6d8c5,true),
    ("Арктика",0xe6e7e9,0xffffff,0x111216,0x474c55,0xd2d6da,true),
    ("Вольт",0x08090b,0x18191c,0xf6f6f4,0xb3b6bb,0x2d3034,false),
    ("Сакура",0xf5eaff,0xffffff,0x412861,0x705389,0xf9cfe9,true),
];
pub const ROOM:usize=8;
pub fn cyber(p:&Prefs)->bool{p.skin().map_or(matches!(p.palette,6|7),|s|s.layout==themes::Layout::Arcade)}
pub fn theme_index(p:&Prefs)->usize{
    if p.palette<2 || p.palette>=THEMES.len(){usize::from(p.light)}else{p.palette}
}

pub const ACCENTS: usize = 9;
pub const DEFAULT_ACCENT: usize = 2;
pub const ACCENT_NAMES: [&str; ACCENTS] =
    ["Мята", "Сирень", "Небо", "Персик", "Изумруд", "Роза", "Солнце", "Красный", "Коралл"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Colors {
    pub field: u32,
    pub ink: u32,
    pub dim: u32,
    pub accent: u32,
    pub base: u32,
    pub surface: u32,
}
impl Colors {
    pub fn blend(a: Self, b: Self, t: f32) -> Self {
        Self {
            field: mix(a.field, b.field, t),
            ink: mix(a.ink, b.ink, t),
            dim: mix(a.dim, b.dim, t),
            accent: mix(a.accent, b.accent, t),
            base: mix(a.base, b.base, t),
            surface: mix(a.surface, b.surface, t),
        }
    }
}
pub fn accent_color(p: &Prefs, index: usize) -> u32 {
    if let Some(style) = p.skin().filter(|_| index == p.applied.accent) {
        return style.palette().accent;
    }
    let light = THEMES[theme_index(p)].6;
    let accents=if light {
        [0x00645e, 0x633caa, 0x155796, 0x933818, 0x0a693f, 0xa52759, 0x805700, 0xb51b33, 0xac352b]
    }else{
        [0x5ee0d4, 0xb89cff, 0x73b7ff, 0xf5a97f, 0x56dca0, 0xf28eb2, 0xf5ca5c, 0xf27482, 0xf08c7a]
    };
    match (p.palette, index) {
        (ROOM, 5) => 0xb32678,
        (6, 6) => 0xc43809,
        (7, 6) => 0xf4fa24,
        _ => accents[index % ACCENTS],
    }
}
pub fn colors(p: &Prefs) -> Colors {
    if let Some(style) = p.skin() {
        let mut palette = style.palette();
        if p.accent != p.applied.accent {
            palette.accent = accent_color(p, p.accent);
        }
        return palette;
    }
    let (_,base,field,ink,dim,surface,_)=THEMES[theme_index(p)];
    Colors {
        base,
        field,
        ink,
        dim,
        surface,
        accent: accent_color(p, p.accent),
    }
}
pub unsafe fn apply_dwm(h: HWND, light: bool, border_rgb: u32) {
    let dark = (!light) as i32;
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    let round = 2i32; // DWMWCP_ROUND on Windows 11
    let _ = DwmSetWindowAttribute(h, 33, &round as *const _ as _, 4);
    let border = rgb(border_rgb);
    let _ = DwmSetWindowAttribute(h, 34, &border as *const _ as _, 4);
}
// EDIT asks for its colours synchronously during EM_SETSEL and WM_SETTEXT.
// Never borrow APP here: it is already borrowed by the command dispatcher.
thread_local! {
 static FONT:Cell<&'static str>=const{Cell::new("Segoe UI")};
 static RADIUS:Cell<u8>=const{Cell::new(0)};
 static MENU_DENSITY:Cell<usize>=const{Cell::new(1)};
 static STYLE:Cell<Option<themes::Style>>=const{Cell::new(None)};
 static PALETTE:Cell<Colors>=Cell::new(colors(&Prefs::default()));
 static MENU_MOTION:Cell<bool>=const{Cell::new(true)};
 static MENU_LAYOUT:Cell<themes::Layout>=const{Cell::new(themes::Layout::Classic)};
 static UI_SHAPE:Cell<themes::Shape>=const{Cell::new(themes::Shape::Rounded)};
 static UI_BACKDROP:Cell<themes::Backdrop>=const{Cell::new(themes::Backdrop::Solid)};
 static UI_GLOW:Cell<u8>=const{Cell::new(15)};
 static UI_EFFECT:Cell<themes::Effect>=const{Cell::new(themes::Effect::None)};
}
pub fn style()->Option<themes::Style>{STYLE.with(Cell::get)}
pub fn menu_layout()->themes::Layout{MENU_LAYOUT.with(Cell::get)}
pub fn shape()->themes::Shape{UI_SHAPE.with(Cell::get)}
pub fn backdrop()->themes::Backdrop{UI_BACKDROP.with(Cell::get)}
pub fn glow()->u8{UI_GLOW.with(Cell::get)}
pub fn effect()->themes::Effect{UI_EFFECT.with(Cell::get)}
pub fn family()->&'static str{FONT.with(Cell::get)}
pub fn radius()->u8{RADIUS.with(Cell::get)}
pub fn set_theme(p: &Prefs) {
    i18n::set(p.lang);
    FONT.with(|v|v.set(p.ui_family()));
    RADIUS.with(|v|v.set(p.appearance.radius));
    MENU_DENSITY.with(|v|v.set(p.appearance.density));
    STYLE.with(|v|v.set(p.skin()));
    let layout = if let Some(s) = p.skin() {
        s.layout
    } else if matches!(p.palette, 6 | 7) {
        themes::Layout::Arcade
    } else if p.palette == ROOM {
        themes::Layout::Sakura
    } else if p.glass {
        themes::Layout::Glass
    } else {
        themes::Layout::Classic
    };
    MENU_LAYOUT.with(|v| v.set(layout));
    UI_SHAPE.with(|v| v.set(p.skin().map_or_else(
        || if matches!(p.palette, 6 | 7) {
            themes::Shape::Chamfer
        } else if p.glass {
            themes::Shape::Pill
        } else {
            themes::Shape::Rounded
        },
        |s| s.effective_shape(),
    )));
    UI_BACKDROP.with(|v| v.set(p.skin().map_or_else(
        || if matches!(p.palette, 6 | 7) {
            themes::Backdrop::Mesh
        } else if p.glass || p.palette == ROOM {
            themes::Backdrop::Aurora
        } else {
            themes::Backdrop::Solid
        },
        |s| s.effective_backdrop(),
    )));
    UI_GLOW.with(|v| v.set(p.skin().map_or_else(
        || if matches!(p.palette, 6 | 7) {
            65
        } else if p.glass || p.palette == ROOM {
            35
        } else {
            15
        },
        |s| s.effective_glow(),
    )));
    let eff = if let Some(e) = p.skin().and_then(|s| s.effect) {
        e
    } else if p.applied.name.contains("Сакура") || p.applied.name.contains("Sakura") {
        themes::Effect::Sakura
    } else if p.applied.name.contains("Киберпанк") || p.applied.name.contains("Cyber") {
        themes::Effect::Rain
    } else if let Some(s) = p.skin() {
        s.effective_effect()
    } else if p.palette == ROOM {
        themes::Effect::Sakura
    } else {
        themes::Effect::None
    };
    UI_EFFECT.with(|v| v.set(eff));
    MENU_MOTION.with(|v|v.set(p.motion));
    PALETTE.with(|v| v.set(colors(p)))
}
pub unsafe fn page_brush(dc: HDC) -> isize {
    // Only used by the temporary first-frame child. The WebView keeps
    // its own opaque white default for pages without a background.
    let base = rgb(PALETTE.with(Cell::get).base);
    SetBkColor(dc, base);
    SetDCBrushColor(dc, base);
    GetStockObject(DC_BRUSH) as isize
}
pub fn edit_palette() -> Colors {
    PALETTE.with(Cell::get)
}
pub unsafe fn edit_color(dc: HDC) -> isize {
    let c = edit_palette();
    SetBkMode(dc, OPAQUE as i32);
    SetTextColor(dc, rgb(c.ink));
    SetBkColor(dc, rgb(c.field));
    SetDCBrushColor(dc, rgb(c.field));
    GetStockObject(DC_BRUSH) as isize
}

pub(crate) fn menu_glyph(a:A,title:&str)->char{
    let title=title.trim_start();
    if title.starts_with("✓  ") {return '\u{f00c}'}
    for (prefix,icon) in [
        ("Примерить",'\u{f06e}'),("Аниме · Комната",'\u{f004}'),("Avello Vision",'\u{f5aa}'),
        ("Изменить",'\u{f304}'),("Удалить",'\u{f2ed}'),("Очистить",'\u{f2ed}'),
        ("Переместить влево",'\u{f060}'),("Переместить вправо",'\u{f061}'),
        ("Светлое",'\u{f185}'),("Тёмное",'\u{f186}'),("Как в Windows",'\u{f108}'),
        ("Как в Avello",'\u{f5aa}'),("Не усыплять",'\u{f3ed}'),("Разрешить сон",'\u{f186}'),
        ("Включить звук",'\u{f028}'),("Отключить звук",'\u{f6a9}'),
        ("Усыпить",'\u{f186}'),("Выгрузить",'\u{f538}'),("Киберпанк · Арктика",'\u{f2dc}'),("Киберпанк · Вольт",'\u{f0e7}'),("Аниме · Поезд",'\u{f238}'),("Аниме · Летняя",'\u{f6fc}'),("Офис",'\u{f0b1}'),("Игры",'\u{f11b}'),
        ("С GitHub",'\u{f0c2}'),("Из файла",'\u{f56f}'),("Галерея",'\u{f53f}'),
        ("Вернуть закрытую",'\u{f0e2}'),("Не усыплять",'\u{f3ed}'),("Копировать",'\u{f0c1}'),("Поменять",'\u{f362}')]{
        if title.starts_with(prefix){return icon}
    }
    match a{
        A::New=>'\u{f067}', A::Incognito|A::IncognitoLink=>'\u{f21b}', A::Undo=>'\u{f0e2}',A::Page(n)=>match n{
            1=>'\u{f02e}',2=>'\u{f1da}',3=>'\u{f24d}',4=>'\u{f019}',5=>'\u{f013}',6=>'\u{f201}',
            7=>'\u{f3ed}',8=>'\u{f084}',9=>'\u{f12e}',10=>'\u{f007}',_=>'\u{f021}'},
        A::MoreTools=>'\u{f7d9}',A::Find(_)=>'\u{f002}',A::Quit=>'\u{f011}',A::Split(_)=>'\u{f0db}',
        A::TranslateMenu|A::Translate(_)|A::TranslateOriginal(_)=>'\u{f1ab}',
        A::AdjustPair(_)=>'\u{f362}',A::CopyClean(_)=>'\u{f0c1}',A::Zoom(1)=>'\u{f00e}',A::Zoom(0)=>'\u{f010}',
        A::Zoom(_)=>'\u{f068}',A::DevTools=>'\u{f188}',A::ViewSource=>'\u{f121}',A::Print=>'\u{f02f}',A::SavePage=>'\u{f0c7}',A::Pin(_)=>'\u{f08d}',
        A::Close(_)=>'\u{f00d}',A::Mute(_)=>'\u{f028}',A::Duplicate(_)=>'\u{f0c5}',A::Release(..)=>'\u{f186}',
        A::Extension(_)|A::ExtensionItem(..)=>'\u{f12e}',A::Option(_)=>'\u{f1de}',
        A::BookmarkOp(101)=>'\u{f56e}',A::BookmarkOp(_)=>'\u{f56f}',
        A::Download(_,0) if title.starts_with("Приостановить")=>'\u{f04c}',
        A::Download(_,0)=>'\u{f04b}', A::Download(_,1)=>'\u{f05e}',
        A::Download(_,2)=>'\u{f15b}', A::Download(_,3)=>'\u{f07c}', A::Download(_,4)=>'\u{f2ed}',
        A::Downloads(downloads::Control::Limit(_))=>'\u{f625}',
        A::Downloads(downloads::Control::Parallel(_))=>'\u{f0c9}',
        A::Downloads(downloads::Control::Filter(_))=>'\u{f0b0}',
        A::Item(_) if title.starts_with("Открыть в новой")=>'\u{f35d}',
        A::Downloads(_)=>'\u{f019}', A::PasswordEntry(..)=>'\u{f084}', A::ProfileItem(..)=>'\u{f007}',
        A::Palette(0)=>'\u{f186}', A::Palette(_)=>'\u{f185}', A::Look(appearance::Choice::Font(_))=>'\u{f031}',
        A::Look(_)=>'\u{f53f}', A::Item(_)=>'\u{f105}',A::None=>'\u{f05a}',_=>'\u{f105}'
    }
}
pub(crate) fn menu_label(label: &str) -> (&str, &str, bool) {
    let (title, hint) = label.split_once('\t').unwrap_or((label, ""));
    let checked=title.starts_with("✓  ");
    (title.strip_prefix("✓  ").unwrap_or(title).trim_start(),hint,checked)
}
pub fn menu_height(density:usize)->i32 { [42,38,33][density.min(2)] }
pub fn menu_density()->usize { MENU_DENSITY.with(Cell::get) }
pub fn menu_motion()->bool { MENU_MOTION.with(Cell::get) }
pub fn menu_radius()->i32 {
    match radius() {
        0 => style().map_or(14,|s|i32::from(s.radius)),
        n => i32::from(n),
    }.clamp(0,18)
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(uPeriod: u32) -> u32;
    fn timeEndPeriod(uPeriod: u32) -> u32;
}

pub fn detect_refresh_hz(h: HWND) -> u32 {
    unsafe {
        if h.is_null() {
            return 60;
        }
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        if mon.is_null() {
            return 60;
        }
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(mon, &mut mi as *mut _ as *mut MONITORINFO) == 0 {
            return 60;
        }
        let mut dm = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(mi.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut dm) != 0
            && (30..=480).contains(&dm.dmDisplayFrequency)
        {
            return dm.dmDisplayFrequency;
        }
    }
    60
}

pub fn effective_hz(detected: u32, target: u32) -> u32 {
    if target == 0 {
        detected.clamp(60, 240)
    } else {
        target.clamp(60, 240)
    }
}

pub fn frame_interval_ms(hz: u32) -> u32 {
    (1000 / hz.max(60)).clamp(4, 16)
}

pub struct Motion {
    pub tab: Option<Instant>,
    pub strip: chrome::Strip,
    pub header_hover: bool,
    pub hover: Option<Instant>,
    pub focus: Option<Instant>,
    pub focus_in: bool,
    pub toast: Option<Instant>,
    pub theme: Option<(Instant, Colors)>,
    pub loading: Option<Instant>,
    pub monitor_hz: u32,
    pub target_hz: u32,
    pub epoch: Instant,
    high_res: bool,
    timer_interval: u32,
}
impl Default for Motion {
    fn default() -> Self {
        Self {
            tab: None,
            strip: chrome::Strip::default(),
            header_hover: false,
            hover: None,
            focus: None,
            focus_in: false,
            toast: None,
            theme: None,
            loading: None,
            monitor_hz: 0,
            target_hz: 0,
            epoch: Instant::now(),
            high_res: false,
            timer_interval: 0,
        }
    }
}
impl Drop for Motion {
    fn drop(&mut self) {
        if self.high_res {
            self.high_res = false;
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}
#[cfg(test)]
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub fn ease_out_quart(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(4)
}
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let c1 = 1.45;
    let c3 = c1 + 1.;
    1. + c3 * (t - 1.).powi(3) + c1 * (t - 1.).powi(2)
}
pub fn progress(t: Option<Instant>) -> f32 {
    progress_ms(t, 220.)
}
pub fn progress_ms(t: Option<Instant>, ms: f32) -> f32 {
    t.map_or(1., |start| {
        ease_out_quart(start.elapsed().as_secs_f32() * 1000. / ms)
    })
}
impl Motion {
    pub fn has_interactive(&self) -> bool {
        self.tab.is_some()
            || self.hover.is_some()
            || self.focus.is_some()
            || self.toast.is_some()
            || self.theme.is_some()
    }
    pub fn active_hz(&self) -> u32 {
        effective_hz(self.monitor_hz.max(60), self.target_hz)
    }
    pub fn sync_refresh(&mut self, h: HWND, target_hz: u32) {
        let detected = detect_refresh_hz(h);
        let changed = self.monitor_hz != detected || self.target_hz != target_hz;
        self.monitor_hz = detected;
        self.target_hz = target_hz;
        if changed && self.timer_interval > 0 && !h.is_null() {
            self.ensure_timer(h, true);
        }
    }
    pub fn stop_timer(&mut self, h: HWND) {
        if !h.is_null() {
            unsafe {
                KillTimer(h, 2);
            }
        }
        self.timer_interval = 0;
        if self.high_res {
            self.high_res = false;
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
    pub fn ensure_timer(&mut self, h: HWND, enabled: bool) {
        if enabled && !h.is_null() {
            let interval = if !self.has_interactive() && self.loading.is_some() {
                33
            } else {
                frame_interval_ms(self.active_hz())
            };
            unsafe {
                if interval < 15 && !self.high_res {
                    timeBeginPeriod(1);
                    self.high_res = true;
                } else if interval >= 15 && self.high_res {
                    timeEndPeriod(1);
                    self.high_res = false;
                }
                if self.timer_interval != interval {
                    SetTimer(h, 2, interval, None);
                    self.timer_interval = interval;
                }
            }
        }
    }
    pub fn update_strip(&mut self, h: HWND, enabled: bool, width: i32, tabs: &[Tab], active: usize) {
        if self.strip.update(width, tabs, active, enabled) {
            self.tab = Some(Instant::now());
            self.ensure_timer(h, true);
        } else if !enabled {
            self.tab = None;
        }
        self.strip.sample(progress(self.tab));
    }
    pub fn start_hover(&mut self, h: HWND, enabled: bool) {
        self.hover = enabled.then(Instant::now);
        self.ensure_timer(h, enabled);
    }
    pub fn start_focus(&mut self, h: HWND, enabled: bool, focused: bool) {
        self.focus_in = focused;
        self.focus = enabled.then(Instant::now);
        self.ensure_timer(h, enabled);
    }
    pub fn start_toast(&mut self, h: HWND, enabled: bool) {
        self.toast = enabled.then(Instant::now);
        self.ensure_timer(h, enabled);
    }
    pub fn start_theme(&mut self, h: HWND, enabled: bool, from: Colors) {
        self.theme = enabled.then_some((Instant::now(), from));
        self.ensure_timer(h, enabled);
    }
    pub fn sync_loading(&mut self, h: HWND, enabled: bool, busy: bool) {
        if enabled && busy {
            if self.loading.is_none() {
                self.loading = Some(Instant::now());
                self.ensure_timer(h, true);
            }
        } else {
            self.loading = None;
        }
    }
    pub fn focus_level(&self, focused: bool) -> f32 {
        let p = progress_ms(self.focus, 160.);
        if self.focus.is_none() {
            if focused { 1. } else { 0. }
        } else if self.focus_in {
            p
        } else {
            1. - p
        }
    }
    pub fn hover_level(&self) -> f32 {
        progress_ms(self.hover, 120.)
    }
    pub fn loading_phase(&self) -> Option<f32> {
        self.loading
            .map(|start| (start.elapsed().as_secs_f32() / 1.1) % 1.0)
    }
    pub fn ambient_secs(&self) -> f32 {
        self.epoch.elapsed().as_secs_f32()
    }
    pub fn ambient_pulse(&self) -> f32 {
        0.65 + 0.35 * (self.ambient_secs() * 2.2).sin().abs()
    }
    fn clear_all(&mut self) {
        self.tab = None;
        self.hover = None;
        self.focus = None;
        self.toast = None;
        self.theme = None;
        self.loading = None;
    }
}
impl Browser {
    pub fn ambient_home_active(&self) -> bool {
        self.prefs.motion
            && unsafe { IsIconic(self.h) == 0 }
            && self.internal_page == 0
            && self.site_tab().web.is_none()
            && effect() != themes::Effect::None
    }
    pub fn sync_ambient_timer(&mut self) {
        if self.ambient_home_active() {
            self.motion.ensure_timer(self.h, true);
        }
    }
    pub fn home_cursor_norm(&self) -> (f32, f32) {
        if !self.prefs.motion || self.cursor_px.0 < 0 || self.cursor_px.1 < 0 {
            return (0., 0.);
        }
        let R(left, top, pw, ph) = self.geometry().page;
        if pw <= 0 || ph <= 0 {
            return (0., 0.);
        }
        let cx = self.cursor_px.0 as f32 / self.scale.max(0.1);
        let cy = self.cursor_px.1 as f32 / self.scale.max(0.1);
        if cx < left as f32
            || cx > (left + pw) as f32
            || cy < top as f32
            || cy > (top + ph) as f32
        {
            return (0., 0.);
        }
        let nx = ((cx - (left + pw / 2) as f32) / (pw as f32 * 0.5)).clamp(-1., 1.);
        let ny = ((cy - (top + ph / 2) as f32) / (ph as f32 * 0.5)).clamp(-1., 1.);
        (nx, ny)
    }
    pub fn active_colors(&self) -> Colors {
        let target = colors(&self.prefs);
        let Some((start, prev)) = self.motion.theme else {
            return target;
        };
        if !self.prefs.motion {
            return target;
        }
        let t = progress_ms(Some(start), 240.);
        if t >= 1. {
            target
        } else {
            Colors::blend(prev, target, t)
        }
    }
    pub unsafe fn animate_frame(&mut self) {
        if IsIconic(self.h) != 0 || !self.prefs.motion {
            self.scroll.start=None;
            self.motion.clear_all();
            self.motion.stop_timer(self.h);
            return;
        }
        if self.scroll.start.is_some(){
            self.scroll.finish_if_due();
            self.redraw_list();
        }
        let full_w = (self.w as f32 * self.scale).ceil() as i32;
        let invalidate_rect = |l: i32, t: i32, r: i32, b: i32| {
            let rect = RECT {
                left: l,
                top: t,
                right: r,
                bottom: b,
            };
            InvalidateRect(self.h, &rect, 0);
        };

        if let Some((start, _)) = self.motion.theme {
            if progress_ms(Some(start), 240.) >= 1. {
                self.motion.theme = None;
            }
            InvalidateRect(self.h, null(), 0);
        }
        if self.motion.tab.is_some() {
            if progress_ms(self.motion.tab, 220.) >= 1. {
                self.motion.tab = None;
            }
            invalidate_rect(0, 0, full_w, (38. * self.scale).ceil() as i32);
        }
        if self.motion.hover.is_some() {
            if progress_ms(self.motion.hover, 120.) >= 1. {
                self.motion.hover = None;
            }
            self.redraw_hover();
        }
        if self.motion.focus.is_some() || self.motion.loading.is_some() {
            if self.motion.focus.is_some() && progress_ms(self.motion.focus, 160.) >= 1. {
                self.motion.focus = None;
            }
            if !self.current().busy {
                self.motion.loading = None;
            }
            invalidate_rect(
                0,
                (38. * self.scale).floor() as i32,
                full_w,
                (76. * self.scale).ceil() as i32,
            );
        }
        let toast_exit = !self.message.is_empty()
            && self
                .until
                .is_some_and(|u| u.saturating_duration_since(Instant::now()).as_millis() <= 240);
        if self.motion.toast.is_some() || toast_exit {
            if self.motion.toast.is_some() && progress_ms(self.motion.toast, 220.) >= 1. {
                self.motion.toast = None;
            }
            invalidate_rect(
                (full_w / 2 - (200. * self.scale) as i32).max(0),
                0,
                (full_w / 2 + (200. * self.scale) as i32).min(full_w),
                (48. * self.scale).ceil() as i32,
            );
        }
        let ambient = self.ambient_home_active();
        if ambient {
            let R(pl, pt, pw, ph) = self.geometry().page;
            invalidate_rect(
                (pl as f32 * self.scale).floor() as i32,
                (pt as f32 * self.scale).floor() as i32,
                ((pl + pw) as f32 * self.scale).ceil() as i32,
                ((pt + ph) as f32 * self.scale).ceil() as i32,
            );
        }
        if !self.motion.has_interactive()
            && self.motion.loading.is_none()
            && self.scroll.start.is_none()
            && !toast_exit
            && !ambient
        {
            self.motion.stop_timer(self.h);
        } else if !self.motion.has_interactive() && !ambient && self.motion.loading.is_some() {
            self.motion.ensure_timer(self.h, true);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_profiles_keep_their_theme() {
        let p: Prefs = serde_json::from_str(r#"{"light":true}"#).unwrap();
        assert!(p.motion && !p.glass);
        assert_eq!(colors(&p).field, 0xffffff)
    }
    #[test]
    fn selection_can_reenter() {
        let _borrow = APP.with(|a| {
            let _lock = a.borrow_mut();
            set_theme(&Prefs::default());
            assert_eq!(PALETTE.with(Cell::get).field, THEMES[0].2);
        });
    }
    #[test]
    fn animation_ends() {
        assert_eq!(ease(0.), 0.);
        assert_eq!(ease(2.), 1.);
        assert!(ease(0.5) > 0.5);
    }
    #[test]
    fn palette_roundtrip_and_legacy_light() {
        for (palette,t) in THEMES.iter().enumerate() {
            let p=Prefs{palette,light:t.6,..Default::default()};
            let restored:Prefs=serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
            assert_eq!(colors(&restored).base,t.1);
            assert_eq!(theme_index(&restored),palette);
        }
        assert_eq!(theme_index(&serde_json::from_str(r#"{"light":true}"#).unwrap()),1);
    }
    #[test]
    fn theme_blend_endpoints() {
        let dark = colors(&Prefs::default());
        let light = colors(&Prefs {
            light: true,
            ..Default::default()
        });
        assert_eq!(Colors::blend(dark, light, 0.), dark);
        assert_eq!(Colors::blend(dark, light, 1.), light);
        let mid = Colors::blend(dark, light, 0.5);
        assert_ne!(mid, dark);
        assert_ne!(mid, light);
    }
    #[test]
    fn popup_labels_keep_check_and_shortcut_separate() {
        assert_eq!(menu_label("✓  Как в Avello"), ("Как в Avello","",true));
        assert_eq!(menu_label("     Tahoma"), ("Tahoma","",false));
        assert_eq!(menu_label("Вернуть закрытую\tCtrl+Shift+T"), ("Вернуть закрытую","Ctrl+Shift+T",false));
        assert_eq!(menu_glyph(A::Item(1),"✓  Как в Windows"), '\u{f00c}');
        assert!(menu_height(2)<menu_height(1) && menu_height(1)<menu_height(0));
    }
    #[test]
    fn accents_and_curves() {
        assert_eq!(ACCENT_NAMES.len(), ACCENTS);
        for i in 0..ACCENTS {
            let p = Prefs {
                accent: i,
                ..Default::default()
            };
            assert_ne!(colors(&p).accent, 0);
        }
        assert!((ease_out_quart(0.) - 0.).abs() < 1e-6);
        assert!((ease_out_quart(1.) - 1.).abs() < 1e-6);
        assert!((ease_out_back(0.) - 0.).abs() < 1e-5);
        assert!((ease_out_back(1.) - 1.).abs() < 1e-5);
    }
    #[test]
    fn refresh_rates_and_intervals() {
        assert_eq!(effective_hz(60, 0), 60);
        assert_eq!(effective_hz(144, 0), 144);
        assert_eq!(effective_hz(360, 0), 240);
        assert_eq!(effective_hz(60, 120), 120);
        assert_eq!(effective_hz(144, 240), 240);
        assert_eq!(frame_interval_ms(60), 16);
        assert_eq!(frame_interval_ms(120), 8);
        assert_eq!(frame_interval_ms(144), 6);
        assert_eq!(frame_interval_ms(240), 4);
    }
}
