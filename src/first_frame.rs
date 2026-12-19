//! Keep the browser surface uniform while Chromium composites a hidden tab
//! for the first time. No snapshot of the previously selected site is shown.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static COVERS: AtomicUsize = AtomicUsize::new(0);
static TIMEOUTS: AtomicUsize = AtomicUsize::new(0);

pub fn trace_snapshot() -> (usize, usize) {
    (
        COVERS.load(Ordering::Relaxed),
        TIMEOUTS.load(Ordering::Relaxed),
    )
}

pub const CONTROL: i32 = 917;
const MAX_WAIT_MS: u32 = 650;

// A tab can be selected before it owns a WebView. Track presentation on
// the controller separately from the visited flag used for discarding tabs.
#[derive(Default)]
pub enum Presentation {
    #[default]
    New,
    Waiting(Instant),
    Ready,
}

impl Presentation {
    pub fn remaining(&mut self, now: Instant) -> Option<u32> {
        let start = match *self {
            Self::Ready => return None,
            Self::New => {
                *self = Self::Waiting(now);
                now
            }
            Self::Waiting(start) => start,
        };
        let elapsed = now.saturating_duration_since(start).as_millis();
        if elapsed >= MAX_WAIT_MS as u128 {
            *self = Self::Ready;
            return None;
        }
        Some(MAX_WAIT_MS - elapsed as u32)
    }
}

pub struct Cover {
    pub id: u64,
    hwnd: HWND,
}

// The child owns its timer, so a stale timeout cannot dismiss a newer tab.
unsafe extern "system" fn timeout(hwnd: HWND, _: u32, _: usize, _: u32) {
    if GetDlgCtrlID(hwnd) == CONTROL {
        KillTimer(hwnd, 1);
        TIMEOUTS.fetch_add(1, Ordering::Relaxed);
        ShowWindow(hwnd, SW_HIDE);
    }
}

impl Cover {
    pub fn resize(&self, R(x, y, w, h): R) {
        unsafe {
            SetWindowPos(self.hwnd, HWND_TOP, x, y, w, h, SWP_NOACTIVATE);
        }
    }
    pub fn show(parent: HWND, id: u64, R(x, y, w, h): R, wait_ms: u32) -> Option<Self> {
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
            if SetTimer(hwnd, 1, wait_ms, Some(timeout)) == 0 {
                return None;
            }
            SetWindowPos(hwnd, HWND_TOP, x, y, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
            COVERS.fetch_add(1, Ordering::Relaxed);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn repeated_selection_cannot_extend_cover_or_mask_a_warm_view() {
        let mut p = Presentation::default();
        let start = Instant::now();
        assert_eq!(p.remaining(start), Some(MAX_WAIT_MS));
        assert_eq!(
            p.remaining(start + Duration::from_millis(90)),
            Some(MAX_WAIT_MS - 90)
        );
        assert_eq!(
            p.remaining(start + Duration::from_millis(MAX_WAIT_MS as u64)),
            None
        );
        assert_eq!(p.remaining(start), None);
        let mut ready = Presentation::Ready;
        assert_eq!(ready.remaining(start), None);
    }
}
