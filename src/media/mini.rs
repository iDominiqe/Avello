use super::*;
use Control::*;

pub struct Mini {
    pub window: HWND,
    pub id: u64,
}

unsafe fn scale(w: HWND) -> f32 {
    GetDpiForWindow(w).max(96) as f32 / 96.
}
unsafe fn viewport(w: HWND) -> R {
    let mut r = RECT::default();
    GetClientRect(w, &mut r);
    let bar = (40. * scale(w)).round() as i32;
    R(0, bar, r.right.max(1), (r.bottom - bar).max(1))
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let main = GetWindowLongPtrW(w, GWLP_USERDATA) as HWND;
    let action = |op| {
        if !main.is_null() {
            send(main, Event::Mini(w, op))
        }
    };
    match msg {
        WM_NCCALCSIZE if wp != 0 => return 0,
        WM_NCHITTEST => {
            let mut p = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(w, &mut p);
            let mut r = RECT::default();
            GetClientRect(w, &mut r);
            let edge = (5. * scale(w)) as i32;
            return match (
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
                _ => HTCLIENT,
            } as isize;
        }
        WM_CLOSE => {
            action(Dismiss);
            return 0;
        }
        WM_SIZE => {
            if wp != SIZE_MINIMIZED as usize {
                action(Resize);
            }
            return 0;
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(
                w,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            return 0;
        }
        WM_GETMINMAXINFO => {
            let k = scale(w);
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                x: (304. * k) as i32,
                y: (202. * k) as i32,
            };
            return 0;
        }
        WM_MOVE => {
            if !main.is_null() {
                APP.with(|a| {
                    if let Ok(b) = a.try_borrow() {
                        if let Some(v) = b
                            .as_ref()
                            .and_then(|b| b.tabs.iter().find(|t| t.media.floating.is_some()))
                            .and_then(|t| t.web.as_ref())
                        {
                            let _ = v.controller().NotifyParentWindowPositionChanged();
                        }
                    }
                });
            }
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(w, &mut ps);
            APP.with(|app| {
                if let Ok(state) = app.try_borrow() {
                    if let Some(b) = state
                        .as_ref()
                        .filter(|b| b.mini.as_ref().is_some_and(|m| m.window == w))
                    {
                        b.draw_mini(dc, viewport(w).2, scale(w));
                    }
                }
            });
            EndPaint(w, &ps);
            return 0;
        }
        WM_LBUTTONDOWN => {
            let k = scale(w);
            let x = (lp as i16 as f32 / k) as i32;
            let y = ((lp >> 16) as i16 as f32 / k) as i32;
            let width = (viewport(w).2 as f32 / k).round() as i32;
            if y < 40 {
                match width - x {
                    0..=38 => action(Dismiss),
                    39..=76 => action(Switch),
                    77..=114 => action(Mute),
                    115..=152 => action(Toggle),
                    153..=190 => action(Download),
                    _ => {
                        ReleaseCapture();
                        SendMessageW(w, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                    }
                }
            }
            return 0;
        }
        WM_KEYDOWN if wp == 32 || wp == 27 => {
            action(if wp == 32 { Toggle } else { Dismiss });
            return 0;
        }
        WM_TIMER if wp == 1 => {
            let y = GetWindowLongPtrW(w, 0) as i32;
            let mut r = RECT::default();
            GetWindowRect(w, &mut r);
            let remaining = (r.top - y).max(0);
            if remaining <= 1 {
                KillTimer(w, 1);
            }
            SetWindowPos(
                w,
                null_mut(),
                r.left,
                y + remaining * 2 / 3,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            );
            return 0;
        }
        WM_ENTERSIZEMOVE => {
            KillTimer(w, 1);
        }
        _ => {}
    }
    DefWindowProcW(w, msg, wp, lp)
}

impl Mini {
    unsafe fn create(parent: HWND, id: u64, aspect: f32, motion: bool) -> Option<Self> {
        let class = wide("AvelloMiniPlayer");
        let h = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: h,
            lpszClassName: class.as_ptr(),
            cbWndExtra: std::mem::size_of::<isize>() as i32,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetStockObject(BLACK_BRUSH),
            ..Default::default()
        });
        let mut monitor = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(
            MonitorFromWindow(parent, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        ) == 0
        {
            return None;
        }
        let work = monitor.rcWork;
        let k = scale(parent);
        let width = (420. * k) as i32;
        let height = ((420. / aspect.clamp(1.15, 2.35) + 40.) * k) as i32;
        let x = work.right - width - (20. * k) as i32;
        let y = work.bottom - height - (20. * k) as i32;
        let w = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            wide("Avello · Мини-плеер").as_ptr(),
            WS_POPUP | WS_THICKFRAME | WS_CLIPCHILDREN,
            x,
            y + if motion { 16 } else { 0 },
            width,
            height,
            null_mut(),
            null_mut(),
            h,
            null(),
        );
        if w.is_null() {
            return None;
        }
        SetWindowLongPtrW(w, GWLP_USERDATA, parent as isize);
        if motion {
            SetWindowLongPtrW(w, 0, y as isize);
            SetTimer(w, 1, 15, None);
        }
        let corner = 2u32;
        DwmSetWindowAttribute(w, 33, (&corner as *const u32).cast(), 4);
        Some(Self { window: w, id })
    }
}
impl Drop for Mini {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}

impl Browser {
    pub fn before_switch(&mut self, i: usize) {
        let dest = self.tabs[i].id;
        if let Some(mini) = &self.mini {
            if dest == mini.id || self.split.is_some_and(|p| p.has(mini.id)) {
                self.close_mini();
            }
            return;
        }
        if self.prefs.auto_pip && dest != self.shown_id && self.split.is_none() {
            if let Some(old) = self.tabs.iter().position(|t| {
                t.id == self.shown_id && t.media.info().is_some_and(Info::auto_eligible)
            }) {
                self.open_mini(old);
            }
        }
    }

    // Move the existing child host. Do not copy a media URL, duplicate the
    // decoder, restart the page, or intercept the site's media requests.
    pub fn open_mini(&mut self, index: usize) -> bool {
        if self.full.is_some()
            || !self.tabs[index]
                .media
                .info()
                .is_some_and(|s| s.fit && s.video)
        {
            return false;
        }
        self.close_mini();
        let t = &mut self.tabs[index];
        let (Some(view), Some(s)) = (&t.web, t.media.best()) else {
            return false;
        };
        let aspect = s.info.width as f32 / s.info.height.max(1) as f32;
        let Some(m) = (unsafe { Mini::create(self.h, t.id, aspect, self.prefs.motion) }) else {
            return false;
        };
        let key = passwords::random_nonce();
        if s.target.is_some() && !post(view, None, "expect", 0, &key) {
            return false;
        }
        if !post(view, s.target.as_ref(), "mini", 0, &key) {
            return false;
        }
        if view.reparent(m.window as isize).is_err() {
            post(view, s.target.as_ref(), "restore", 0, "");
            post(view, None, "restore", 0, "");
            return false;
        }
        t.media.floating = Some(s.frame);
        if t.pending || t.asleep {
            t.wake();
        }
        t.resize_view(unsafe { viewport(m.window) });
        t.reveal();
        let window = m.window;
        self.mini = Some(m);
        unsafe {
            ShowWindow(window, SW_SHOWNOACTIVATE);
            InvalidateRect(window, null(), 0);
        }
        true
    }
    pub fn close_mini(&mut self) {
        let Some(m) = self.mini.take() else {
            return;
        };
        if let Some((i, t)) = self.tabs.iter_mut().enumerate().find(|(_, t)| t.id == m.id) {
            let source = t.media.floating.take();
            if let Some(view) = &t.web {
                if let Some(s) = t
                    .media
                    .sources
                    .iter()
                    .find(|s| Some(s.frame) == source && s.target.is_some())
                {
                    post(view, s.target.as_ref(), "restore", 0, "");
                }
                post(view, None, "restore", 0, "");
                if view.reparent(self.h as isize).is_err() {
                    t.media.floating = source;
                    self.mini = Some(m);
                    return;
                }
            }
            if i != self.active && !self.split.is_some_and(|p| p.has(t.id)) {
                t.hide(false, &self.prefs);
            }
            t.resize_view(self.area);
        }
        drop(m);
    }
    pub fn mini_event(&mut self, w: HWND, control: Control) {
        let Some(m) = self.mini.as_ref().filter(|m| m.window == w) else {
            return;
        };
        let Some(i) = self.tabs.iter().position(|t| t.id == m.id) else {
            self.close_mini();
            return;
        };
        match control {
            Resize => {
                self.tabs[i].resize_view(unsafe { viewport(w) });
                unsafe {
                    InvalidateRect(w, null(), 0);
                }
            }
            Switch => {
                unsafe {
                    if IsIconic(self.h) != 0 {
                        ShowWindow(self.h, SW_RESTORE);
                    }
                    SetForegroundWindow(self.h);
                }
                self.activate(i);
            }
            Dismiss => self.close_mini(),
            _ => {
                self.tabs[i].player_action(control);
                unsafe {
                    InvalidateRect(w, null(), 0);
                }
            }
        }
    }
}
