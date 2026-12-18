use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
pub enum Side {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}
impl Side {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Слева",
            Self::Right => "Справа",
            Self::Top => "Сверху",
            Self::Bottom => "Снизу",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Top,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Left,
        }
    }
    pub fn horizontal(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub side: Side,
    pub hidden: bool,
    pub auto: bool,
    pub compact: bool,
    pub vertical: bool,
    pub width: i32,
    pub order: [usize; 7],
    pub preview: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            side: Side::Left,
            hidden: true,
            auto: false,
            compact: false,
            vertical: false,
            width: 244,
            order: [0, 1, 2, 3, 4, 5, 6],
            preview: true,
        }
    }
}
impl Config {
    pub fn validate(&mut self) {
        let mut order = self.order;
        order.sort_unstable();
        if order != Self::default().order {
            self.order = Self::default().order
        }
        self.width = self.width.clamp(244, 480);
    }
}
#[derive(Default)]
pub struct State {
    pub fraction: f32,
    pub target: bool,
    pub edge: bool,
    pub resize: Option<(i32, i32)>,
    pub press: Option<(usize, i32, i32)>,
    pub preview: Option<u64>,
    pub images: VecDeque<(u64, String, web::Thumb)>,
    pub capture: Option<(u64, Instant)>,
    pub window: HWND,
    pub animation: Option<(Instant, f32)>,
}
pub struct Layout {
    pub bar: R,
    pub page: R,
    pub drawer: R,
    pub step: i32,
    pub right: bool,
}
impl Config {
    pub fn layout(&self, w: i32, h: i32, open: bool, fraction: f32) -> Layout {
        let step = if self.compact { 32 } else { 40 };
        let size = if self.hidden {
            0
        } else {
            ((step + 4) as f32 * fraction.clamp(0., 1.)).round() as i32
        };
        let mut page = R(6, 76, w - 12, h - 82);
        let right = self.side == Side::Right;
        let bar = match self.side {
            Side::Left => {
                page.0 += size;
                page.2 -= size;
                R(6 + size - step - 4, 76, step, h - 82)
            }
            Side::Right => {
                page.2 -= size;
                R(w - 2 - size, 76, step, h - 82)
            }
            Side::Top => {
                page.1 += size;
                page.3 -= size;
                R(6, 76 + size - step - 4, w - 12, step)
            }
            Side::Bottom => {
                page.3 -= size;
                R(6, h - 2 - size, w - 12, step)
            }
        };
        let width = if open {
            self.width.clamp(244, 480).min((page.2 - 360).max(244))
        } else {
            0
        };
        let drawer = R(
            if right {
                page.0 + page.2 - width
            } else {
                page.0
            },
            page.1,
            width,
            page.3,
        );
        if !right {
            page.0 += width
        }
        page.2 -= width;
        Layout {
            bar,
            page,
            drawer,
            step,
            right,
        }
    }
}
impl Browser {
    pub fn geometry(&self) -> Layout {
        let mut geo = self
            .prefs
            .dock
            .layout(self.w, self.hgt, self.panel != 0, self.dock.fraction);
        if self.has_password_offer() || self.has_update_banner() {
            geo.page.1 += 44;
            geo.page.3 = (geo.page.3 - 44).max(1);
        }
        if self.has_find_bar() {
            geo.page.1 += 38;
            geo.page.3 = (geo.page.3 - 38).max(1);
        }
        geo
    }
    pub fn sync_dock(&mut self) {
        let shown = !self.prefs.dock.hidden && (!self.prefs.dock.auto || self.panel != 0);
        self.dock.target = shown;
        self.dock.fraction = if shown { 1. } else { 0. };
        self.dock.animation = None;
        self.dock.edge = false;
        unsafe {
            KillTimer(self.h, 4);
            KillTimer(self.h, 5);
        }
        self.offset = 0;
        self.layout(true);
        self.dirty = true;
    }
    pub fn dock_hover(&mut self, x: i32, y: i32, a: A) {
        let cfg = &self.prefs.dock;
        if cfg.auto && !cfg.hidden && self.panel == 0 && self.dock.press.is_none() {
            let x = (x as f32 / self.scale) as i32;
            let y = (y as f32 / self.scale) as i32;
            let range = if self.dock.target {
                self.geometry().step + 18
            } else {
                12
            };
            let near = x >= 0
                && y >= 0
                && match cfg.side {
                    Side::Left => x < range && y >= 76,
                    Side::Right => x >= self.w - range && y >= 76,
                    Side::Top => y >= 72 && y < 76 + range,
                    Side::Bottom => y >= self.hgt - range,
                };
            if near != self.dock.edge {
                self.dock.edge = near;
                unsafe {
                    KillTimer(self.h, 4);
                    if near != self.dock.target {
                        SetTimer(self.h, 4, if near { 350 } else { 520 }, None);
                    }
                }
            }
        }
        if a != self.hover {
            self.clear_preview();
            if cfg_preview(self, a) {
                unsafe {
                    SetTimer(self.h, 6, 480, None);
                }
            }
        }
    }
    pub fn dock_timer(&mut self, id: usize) {
        unsafe {
            KillTimer(self.h, id);
        }
        match id {
            4 => {
                if self.panel != 0
                    || self.prefs.dock.hidden
                    || !self.prefs.dock.auto
                    || self.dock.press.is_some()
                {
                    return;
                }
                self.dock.target = self.dock.edge;
                self.dock.animation = Some((Instant::now(), self.dock.fraction));
                self.dock_timer(5);
            }
            5 => {
                let Some((start, from)) = self.dock.animation else {
                    return;
                };
                let f = if self.prefs.motion {
                    design::progress(Some(start))
                } else {
                    1.
                };
                self.dock.fraction = from + ((if self.dock.target { 1. } else { 0. }) - from) * f;
                if f < 1. {
                    unsafe {
                        SetTimer(self.h, 5, 16, None);
                    }
                } else {
                    self.dock.animation = None;
                }
                self.layout(false);
                self.redraw();
            }
            6 => self.show_preview(),
            _ => {}
        }
    }
    pub fn clear_preview(&mut self) {
        unsafe {
            KillTimer(self.h, 6);
            if self.dock.preview.take().is_some() {
                ShowWindow(self.dock.window, SW_HIDE);
            }
        }
    }
    fn show_preview(&mut self) {
        if !cfg_preview(self, self.hover) {
            return;
        }
        let A::Select(i) = self.hover else { return };
        let Some(t) = self.tabs.get(i) else { return };
        let id = t.id;
        unsafe {
            if GetForegroundWindow() != self.h {
                return;
            }
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(self.h, &mut pt);
            if self.at(pt.x, pt.y) != self.hover {
                return;
            }
            let width = self.px(284);
            let height = self.px(178);
            pt.x = if pt.y < self.px(38) {
                (pt.x - width / 2).clamp(0, (self.px(self.w) - width).max(0))
            } else if self.geometry().right {
                self.area.0 + self.area.2 - width
            } else {
                self.area.0
            };
            pt.y = if pt.y < self.px(38) {
                self.px(39)
            } else {
                pt.y.min(self.px(self.hgt) - height)
            };
            ClientToScreen(self.h, &mut pt);
            self.dock.preview = Some(id);
            let win = self.dock.window;
            let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, self.px(24), self.px(24));
            if SetWindowRgn(win, region, 0) == 0 {
                DeleteObject(region);
            }
            SetWindowPos(
                win,
                HWND_TOP,
                pt.x,
                pt.y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(win, null(), 0);
        }
    }
}
fn cfg_preview(b: &Browser, a: A) -> bool {
    b.prefs.dock.preview
        && matches!(a,A::Select(i) if i!=b.active)
        && b.drag.is_none()
        && b.dock.press.is_none()
        && b.dock.resize.is_none()
        && b.popup.list.is_empty()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit() {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            for w in [790, 1100, 1920] {
                for f in [0., 0.5, 1.] {
                    let cfg = Config {
                        side,
                        hidden: false,
                        width: 480,
                        ..Default::default()
                    };
                    let l = cfg.layout(w, 540, true, f);
                    assert!(l.page.2 >= 360 && l.page.3 >= 382);
                    assert!(l.page.0 >= 6 && l.page.0 + l.page.2 <= w - 6);
                    assert!(l.page.1 >= 76 && l.page.1 + l.page.3 <= 534);
                    assert!(
                        l.drawer.0 + l.drawer.2 <= l.page.0 || l.page.0 + l.page.2 <= l.drawer.0
                    );
                }
            }
        }
    }
    #[test]
    fn hidden() {
        assert!(Prefs::default().dock.hidden);
        let existing: Prefs = serde_json::from_str(r#"{"dock":{"hidden":false}}"#).unwrap();
        assert!(!existing.dock.hidden);
        let mut c = Config {
            order: [999; 7],
            hidden: true,
            ..Default::default()
        };
        c.validate();
        assert_eq!(c.order, Config::default().order);
        assert_eq!(c.layout(800, 600, false, 1.).page, R(6, 76, 788, 518));
    }
}
