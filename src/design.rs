use super::*;
use landscape::mix;
use std::cell::Cell;

// Name, window, raised field, text, secondary text, hover, light mode.
pub const THEMES:[(&str,u32,u32,u32,u32,u32,bool);9]=[
    ("Avello Dark",0x121725,0x242c40,0xf1f5ff,0xb3bfd7,0x333e55,false),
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
pub fn colors(p: &Prefs) -> Colors {
    let (_,base,field,ink,dim,surface,light)=THEMES[theme_index(p)];
    let accents=if light {
        [0x00645e, 0x633caa, 0x155796, 0x933818, 0x0a693f, 0xa52759, 0x805700, 0xb51b33, 0xac352b]
    }else{
        [0x78ead5, 0xc6a7ff, 0x80caff, 0xffb493, 0x5eeea0, 0xff9bc2, 0xffd451, 0xff818d, 0xff9a87]
    };
    let mut palette=Colors {
        base,
        field,
        ink,
        dim,
        surface,
        accent: match (p.palette, p.accent) {
            (ROOM,5) => 0xb32678,
            (6,6) => 0xc43809,
            (7,6) => 0xf4fa24,
            _ => accents[p.accent % ACCENTS],
        },
    };
    if let Some(style)=p.skin(){
        let mut styled=style.palette();
        if p.accent!=p.applied.accent {styled.accent=palette.accent;}
        palette=styled;
    }
    palette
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
 static STYLE:Cell<Option<themes::Style>>=const{Cell::new(None)};
 static PALETTE:Cell<Colors>=Cell::new(colors(&Prefs::default()));
 static LABELS:RefCell<Vec<(String,char)>>=const{RefCell::new(Vec::new())};
}
pub fn style()->Option<themes::Style>{STYLE.with(Cell::get)}
pub fn family()->&'static str{FONT.with(Cell::get)}
pub fn radius()->u8{RADIUS.with(Cell::get)}
pub fn set_theme(p: &Prefs) {
    FONT.with(|v|v.set(p.ui_family()));
    RADIUS.with(|v|v.set(p.appearance.radius));
    STYLE.with(|v|v.set(p.skin()));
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
pub unsafe fn edit_color(dc: HDC) -> isize {
    let c = PALETTE.with(Cell::get);
    SetBkMode(dc, OPAQUE as i32);
    SetTextColor(dc, rgb(c.ink));
    SetBkColor(dc, rgb(c.field));
    SetDCBrushColor(dc, rgb(c.field));
    GetStockObject(DC_BRUSH) as isize
}

fn menu_glyph(a:A,title:&str)->char{
    for (prefix,icon) in [("Киберпанк · Арктика",'\u{f2dc}'),("Киберпанк · Вольт",'\u{f0e7}'),("Аниме · Поезд",'\u{f238}'),("Аниме · Летняя",'\u{f6fc}'),("Офис",'\u{f0b1}'),("Игры",'\u{f11b}'),
        ("С GitHub",'\u{f0c2}'),("Из файла",'\u{f56f}'),("Галерея",'\u{f53f}'),
        ("Вернуть закрытую",'\u{f0e2}'),("Не усыплять",'\u{f3ed}'),("Копировать",'\u{f0c1}'),("Поменять",'\u{f362}')]{
        if title.starts_with(prefix){return icon}
    }
    match a{
        A::New=>'\u{f067}', A::Undo=>'\u{f0e2}',A::Page(n)=>match n{
            1=>'\u{f02e}',2=>'\u{f1da}',3=>'\u{f24d}',4=>'\u{f019}',5=>'\u{f013}',6=>'\u{f201}',
            7=>'\u{f3ed}',8=>'\u{f084}',9=>'\u{f12e}',10=>'\u{f007}',_=>'\u{f021}'},
        A::MoreTools=>'\u{f7d9}',A::Find(_)=>'\u{f002}',A::Quit=>'\u{f011}',A::Split(_)=>'\u{f0db}',
        A::AdjustPair(_)=>'\u{f362}',A::CopyClean(_)=>'\u{f0c1}',A::Zoom(1)=>'\u{f00e}',A::Zoom(0)=>'\u{f010}',
        A::Zoom(_)=>'\u{f068}',A::DevTools=>'\u{f188}',A::ViewSource=>'\u{f121}',A::Pin(_)=>'\u{f08d}',
        A::Close(_)=>'\u{f00d}',A::Mute(_)=>'\u{f028}',A::Duplicate(_)=>'\u{f0c5}',A::Release(..)=>'\u{f186}',
        A::Extension(_)=>'\u{f12e}',A::Option(_)=>'\u{f1de}',A::Item(_)=>'\u{f111}',_=>'\u{f105}'
    }
}
pub struct MenuStyle(HBRUSH);
impl MenuStyle {
    pub unsafe fn install(menu: HMENU, items: &[(&str, A)]) -> Self {
        static INIT:std::sync::Once=std::sync::Once::new();
        INIT.call_once(||{
            let data=include_bytes!("../assets/fa-solid-900.ttf");
            let mut count=0;
            AddFontMemResourceEx(data.as_ptr() as _,data.len() as u32,null_mut(),&mut count);
        });
        LABELS.with(|list| *list.borrow_mut() = items.iter().map(|i| (i.0.to_owned(),menu_glyph(i.1,i.0))).collect());
        let brush = CreateSolidBrush(rgb(PALETTE.with(Cell::get).field));
        let info = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as _,
            fMask: MIM_BACKGROUND,
            hbrBack: brush,
            ..Default::default()
        };
        SetMenuInfo(menu, &info);
        Self(brush)
    }
    pub unsafe fn owner_draw(&self, menu: HMENU, i: usize) {
        let info = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as _,
            fMask: MIIM_FTYPE | MIIM_DATA,
            fType: MFT_OWNERDRAW,
            dwItemData: i + 1,
            ..Default::default()
        };
        SetMenuItemInfoW(menu, i as u32, 1, &info);
    }
}
impl Drop for MenuStyle {
    fn drop(&mut self) {
        LABELS.with(|l| l.borrow_mut().clear());
        unsafe {
            DeleteObject(self.0);
        }
    }
}
pub unsafe fn menu_event(h: HWND, m: u32, l: isize) -> bool {
    let k = GetDpiForWindow(h) as f32 / 96.;
    let px = |n: i32| (n as f32 * k).round() as i32;
    let (kind, key) = if m == WM_MEASUREITEM {
        let a = &*(l as *const MEASUREITEMSTRUCT);
        (a.CtlType, a.itemData)
    } else {
        let a = &*(l as *const DRAWITEMSTRUCT);
        (a.CtlType, a.itemData)
    };
    if kind != ODT_MENU || key == 0 {
        return false;
    }
    let Some((label,glyph)) = LABELS.with(|list| list.borrow().get(key - 1).cloned()) else {
        return false;
    };
    if m == WM_MEASUREITEM {
        let a = &mut *(l as *mut MEASUREITEMSTRUCT);
        a.itemWidth = px(308) as u32;
        a.itemHeight = px(if label.is_empty() { 9 } else { 34 }) as u32;
        return true;
    }
    let a = &*(l as *const DRAWITEMSTRUCT);
    let dc = a.hDC;
    let saved = SaveDC(dc);
    let c = PALETTE.with(Cell::get);
    let mut r = a.rcItem;
    let disabled = a.itemState & (ODS_GRAYED | ODS_DISABLED) != 0;
    let selected = a.itemState & ODS_SELECTED != 0 && !disabled;
    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, rgb(c.field));
    FillRect(dc, &r, brush);
    if label.is_empty() {
        r.top += px(4);
        r.bottom = r.top + 1;
        r.left += px(14);
        r.right -= px(14);
        SetDCBrushColor(dc, rgb(c.surface));
        FillRect(dc, &r, brush);
    } else {
        if selected {
            SelectObject(dc, GetStockObject(NULL_PEN));
            SelectObject(dc, brush);
            SetDCBrushColor(dc, rgb(mix(c.surface, c.accent, 0.12)));
            RoundRect(
                dc,
                r.left + px(4),
                r.top + 1,
                r.right - px(4),
                r.bottom - 1,
                px(style().map_or(14, |s|i32::from(s.radius))),
                px(style().map_or(14, |s|i32::from(s.radius))),
            );
        }
        let (title, hint) = label.split_once('\t').unwrap_or((&label, ""));
        r.left += px(16);
        r.right -= px(16);
        let f = paint::font(px(14), 500, family());
        let old = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(
            dc,
            rgb(if disabled {
                mix(c.dim, c.field, 0.32)
            } else if selected {
                c.accent
            } else {
                c.ink
            }),
        );
        let flags = DT_NOPREFIX | DT_VCENTER | DT_SINGLELINE;
        let icon=paint::font(px(13),900,"Font Awesome 6 Free Solid");
        SelectObject(dc,icon);
        DrawTextW(dc,wide(&glyph.to_string()).as_ptr(),-1,&mut r,flags);
        SelectObject(dc,f);
        DeleteObject(icon);
        r.left+=px(26);
        DrawTextW(dc, wide(title).as_ptr(), -1, &mut r, flags|DT_END_ELLIPSIS);
        SetTextColor(dc, rgb(c.dim));
        DrawTextW(dc, wide(hint).as_ptr(), -1, &mut r, flags | DT_RIGHT);
        SelectObject(dc, old);
        DeleteObject(f);
    }
    RestoreDC(dc, saved);
    true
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

#[derive(Default)]
pub struct Motion {
    pub tab: Option<Instant>,
    pub tab_from: i32,
    pub tab_to: i32,
    pub hover: Option<Instant>,
    pub focus: Option<Instant>,
    pub focus_in: bool,
    pub toast: Option<Instant>,
    pub theme: Option<(Instant, Colors)>,
    pub loading: Option<Instant>,
    pub monitor_hz: u32,
    pub target_hz: u32,
    high_res: bool,
    timer_interval: u32,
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
    pub fn start_tab_glide(&mut self, h: HWND, enabled: bool, from_x: i32, to_x: i32) {
        if !enabled {
            self.tab = None;
            return;
        }
        self.tab = Some(Instant::now());
        self.tab_from = from_x;
        self.tab_to = to_x;
        self.ensure_timer(h, true);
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
        if !self.motion.has_interactive()
            && self.motion.loading.is_none()
            && self.scroll.start.is_none()
            && !toast_exit
        {
            self.motion.stop_timer(self.h);
        } else if !self.motion.has_interactive() && self.motion.loading.is_some() {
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
            assert_eq!(PALETTE.with(Cell::get).field, 0x242c40);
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
