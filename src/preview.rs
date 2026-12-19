use super::*;
#[derive(Default)]
pub struct State {
    pub shown: Option<u64>,
    pub images: VecDeque<(u64, String, web::Thumb)>,
    pub capture: Option<(u64, Instant)>,
    pub window: HWND,
}
impl Browser {
    pub fn preview_hover(&mut self, a: A) {
        if a != self.hover {
            self.clear_preview();
            if cfg_preview(self, a) {
                unsafe {
                    SetTimer(self.h, 6, 480, None);
                }
            }
        }
    }
    pub fn clear_preview(&mut self) {
        unsafe {
            KillTimer(self.h, 6);
            if self.preview.shown.take().is_some() {
                ShowWindow(self.preview.window, SW_HIDE);
            }
        }
    }
    pub fn show_preview(&mut self) {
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
            } else {
                self.area.0
            };
            pt.y = if pt.y < self.px(38) {
                self.px(39)
            } else {
                pt.y.min(self.px(self.hgt) - height)
            };
            ClientToScreen(self.h, &mut pt);
            self.preview.shown = Some(id);
            if self.preview.window.is_null() {
                self.preview.window = suggest::create(self.h, GetModuleHandleW(null()));
            }
            let win = self.preview.window;
            if win.is_null() {
                self.preview.shown = None;
                return;
            }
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
    b.prefs.preview
        && matches!(a,A::Select(i) if i!=b.active)
        && b.drag.is_none()
        && b.popup.list.is_empty()
}
