use super::*;

pub struct Full {
    pub id: u64,
    style: i32,
    placement: WINDOWPLACEMENT,
    banner: HWND,
}
pub const TIMER: usize = 49;
const SS_CENTER: u32 = 0x0001;
const SS_CENTERIMAGE: u32 = 0x0200;
impl Full {
    pub fn hide_banner(&mut self) {
        if !self.banner.is_null() {
            unsafe {
                DestroyWindow(self.banner);
            }
            self.banner = null_mut();
        }
    }
}
impl Drop for Full {
    fn drop(&mut self) {
        self.hide_banner();
    }
}

impl Browser {
    pub fn fullscreen_changed(&mut self, id: u64, enabled: bool) {
        if !enabled {
            if self.full.as_ref().is_some_and(|s| s.id == id) {
                self.exit_fullscreen(false);
            }
            return;
        }
        if id != self.current().id
            || self.full.is_some()
            || self.split.is_some()
            || self.current().web.is_none()
            || unsafe { GetForegroundWindow() } != self.h
        {
            return;
        }
        unsafe {
            let mut placement = WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            let mut mon = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetWindowPlacement(self.h, &mut placement) == 0
                || GetMonitorInfoW(
                    MonitorFromWindow(self.h, MONITOR_DEFAULTTONEAREST),
                    &mut mon,
                ) == 0
            {
                return;
            }
            self.hide_popup();
            self.clear_preview();
            self.first_frame = None;
            let style = GetWindowLongW(self.h, GWL_STYLE);
            let r = mon.rcMonitor;
            let host = policy::host(&self.current().url).unwrap_or_else(|| "Avello".to_string());
            self.full = Some(Full {
                id,
                style,
                placement,
                banner: null_mut(),
            });
            for edit in [self.edit, self.find.edit, self.passwords.search_edit] {
                if !edit.is_null() {
                    ShowWindow(edit, SW_HIDE);
                }
            }
            self.child_state = [None; 3];
            SetWindowLongW(
                self.h,
                GWL_STYLE,
                ((style as u32 & !(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE)) | WS_POPUP) as i32,
            );
            if SetWindowPos(
                self.h,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOACTIVATE,
            ) == 0
            {
                self.exit_fullscreen(true);
                return;
            }
            self.layout(true);
            let width = self.px(450).min(r.right - r.left);
            let banner = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
                wide("STATIC").as_ptr(),
                wide(&format!(
                    "Esc — выйти из полноэкранного режима   ·   {host}"
                ))
                .as_ptr(),
                WS_POPUP | SS_CENTER | SS_CENTERIMAGE,
                r.left + (r.right - r.left - width) / 2,
                r.top + self.px(18),
                width,
                self.px(38),
                self.h,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if !banner.is_null() {
                if let Some(f) = &mut self.full {
                    f.banner = banner;
                }
                SendMessageW(
                    banner,
                    WM_SETFONT,
                    GetStockObject(DEFAULT_GUI_FONT) as usize,
                    0,
                );
                ShowWindow(banner, SW_SHOWNOACTIVATE);
                SetTimer(self.h, TIMER, 2300, None);
            }
        }
    }
    pub fn exit_fullscreen(&mut self, request: bool) {
        let Some(mut prev) = self.full.take() else {
            return;
        };
        unsafe {
            KillTimer(self.h, TIMER);
            prev.hide_banner();
            if request {
                if let Some(v) = self
                    .tabs
                    .iter()
                    .find(|t| t.id == prev.id)
                    .and_then(|t| t.web.as_ref())
                {
                    let _ = v.evaluate_script(
                        "if(document.fullscreenElement)document.exitFullscreen().catch(()=>{})",
                    );
                }
            }
            SetWindowLongW(self.h, GWL_STYLE, prev.style);
            SetWindowPlacement(self.h, &prev.placement);
            SetWindowPos(
                self.h,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
            self.layout(true);
            self.redraw();
        }
    }
}
