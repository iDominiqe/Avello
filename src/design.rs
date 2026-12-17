use super::*;
use landscape::mix;
use std::cell::Cell;

#[derive(Clone, Copy)]
pub struct Colors {
    pub field: u32,
    pub ink: u32,
    pub dim: u32,
    pub accent: u32,
    pub base: u32,
    pub surface: u32,
}
pub fn colors(p: &Prefs) -> Colors {
    let (base, field, ink, dim, surface, accents) = if p.light {
        (
            0xeaf0f8,
            0xffffff,
            0x15203b,
            0x485a74,
            0xd6e1ef,
            [0x006862, 0x6741ac, 0x185faa, 0xa54023],
        )
    } else {
        (
            0x121725,
            0x242c40,
            0xf1f5ff,
            0xb3bfd7,
            0x333e55,
            [0x78ead5, 0xc6a7ff, 0x80caff, 0xffb493],
        )
    };
    Colors {
        base,
        field,
        ink,
        dim,
        surface,
        accent: accents[p.accent % 4],
    }
}
// EDIT asks for its colours synchronously during EM_SETSEL and WM_SETTEXT.
// Never borrow APP here: it is already borrowed by the command dispatcher.
thread_local! {
 static PALETTE:Cell<Colors>=Cell::new(colors(&Prefs::default()));
 static LABELS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
}
pub fn set_theme(p: &Prefs) {
    PALETTE.with(|v| v.set(colors(p)))
}
pub unsafe fn edit_color(dc: HDC) -> isize {
    let c = PALETTE.with(Cell::get);
    SetBkMode(dc, OPAQUE as i32);
    SetTextColor(dc, rgb(c.ink));
    SetBkColor(dc, rgb(c.field));
    SetDCBrushColor(dc, rgb(c.field));
    GetStockObject(DC_BRUSH) as isize
}

pub struct MenuStyle(HBRUSH);
impl MenuStyle {
    pub unsafe fn install(menu: HMENU, items: &[(&str, A)]) -> Self {
        LABELS.with(|list| *list.borrow_mut() = items.iter().map(|i| i.0.to_owned()).collect());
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
    let Some(label) = LABELS.with(|list| list.borrow().get(key - 1).cloned()) else {
        return false;
    };
    if m == WM_MEASUREITEM {
        let a = &mut *(l as *mut MEASUREITEMSTRUCT);
        a.itemWidth = px(268) as u32;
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
                px(14),
                px(14),
            );
        }
        let (title, hint) = label.split_once('\t').unwrap_or((&label, ""));
        r.left += px(16);
        r.right -= px(16);
        let f = paint::font(px(14), 500, "Segoe UI");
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
        DrawTextW(dc, wide(title).as_ptr(), -1, &mut r, flags);
        SetTextColor(dc, rgb(c.dim));
        DrawTextW(dc, wide(hint).as_ptr(), -1, &mut r, flags | DT_RIGHT);
        SelectObject(dc, old);
        DeleteObject(f);
    }
    RestoreDC(dc, saved);
    true
}

#[derive(Default)]
pub struct Motion {
    pub panel: Option<Instant>,
    pub tab: Option<Instant>,
}
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub fn progress(t: Option<Instant>) -> f32 {
    t.map_or(1., |start| ease(start.elapsed().as_secs_f32() / 0.19))
}
impl Motion {
    pub fn start(&mut self, h: HWND, enabled: bool, panel: bool) {
        let slot = if panel {
            &mut self.panel
        } else {
            &mut self.tab
        };
        *slot = enabled.then(Instant::now);
        if enabled {
            unsafe {
                SetTimer(h, 2, 16, None);
            }
        }
    }
}
impl Browser {
    pub unsafe fn animate_frame(&mut self) {
        for (time, r) in [
            (
                &mut self.motion.panel,
                RECT {
                    left: 0,
                    top: self.area.1,
                    right: self.area.0,
                    bottom: self.area.1 + self.area.3,
                },
            ),
            (
                &mut self.motion.tab,
                RECT {
                    left: 0,
                    top: 0,
                    right: (self.w as f32 * self.scale) as i32,
                    bottom: (48. * self.scale).ceil() as i32,
                },
            ),
        ] {
            if time.is_some() {
                if progress(*time) >= 1. || !self.prefs.motion {
                    *time = None;
                }
                InvalidateRect(self.h, &r, 0);
            }
        }
        if self.motion.tab.is_none() && self.motion.panel.is_none() {
            KillTimer(self.h, 2);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_profiles_keep_their_theme() {
        let p: Prefs = serde_json::from_str(r#"{"light":true}"#).unwrap();
        assert!(p.motion && p.glass);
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
}
