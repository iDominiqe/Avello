//! Keep the browser surface uniform while Chromium composites a hidden tab
//! for the first time. No snapshot of the previously selected site is shown.
use super::*;

pub const CONTROL: i32 = 917;
pub struct Cover {
    pub id: u64,
    hwnd: HWND,
}

// The child owns its timer, so a stale timeout cannot dismiss a newer tab.
unsafe extern "system" fn timeout(hwnd: HWND, _: u32, _: usize, _: u32) {
    if GetDlgCtrlID(hwnd) == CONTROL {
        KillTimer(hwnd, 1);
        ShowWindow(hwnd, SW_HIDE);
    }
}

impl Cover {
    pub fn show(parent: HWND, id: u64, R(x, y, w, h): R) -> Option<Self> {
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_CHILD | WS_CLIPSIBLINGS | WS_DISABLED,
                x,
                y,
                w,
                h,
                parent,
                CONTROL as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let cover = Self { id, hwnd };
            // Fail open for PDFs, redirects, script-disabled pages and crashes.
            if SetTimer(hwnd, 1, 350, Some(timeout)) == 0 {
                return None;
            }
            SetWindowPos(hwnd, HWND_TOP, x, y, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
            UpdateWindow(hwnd);
            Some(cover)
        }
    }
}

impl Drop for Cover {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.hwnd, 1);
            DestroyWindow(self.hwnd);
        }
    }
}
