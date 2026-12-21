//! Shared command menus for the browser and WebView2. The owner keeps focus.
//! Only the active menu has a bitmap. Mouse moves inside one row cost no paint.
use super::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
mod surface;
mod web;
pub use web::{attach, WebMenu};

struct Row {
    title: String,
    hint: String,
    glyph: char,
    action: A,
    checked: bool,
    children: Vec<Row>,
    back: bool,
}
impl Row {
    fn new(label: &str, action: A) -> Self {
        let (title, hint, checked) = design::menu_label(label);
        Self {
            title: i18n::tr(title).into_owned(),
            hint: hint.into(),
            glyph: design::menu_glyph(action, label),
            action,
            checked,
            children: vec![],
            back: false,
        }
    }
    fn enabled(&self) -> bool {
        !self.title.is_empty() && (self.action != A::None || self.back)
    }
}

fn rows(items: &[(&str, A)]) -> Vec<Row> {
    items.iter().map(|&(s, a)| Row::new(s, a)).collect()
}

#[derive(Clone, Copy)]
struct Anchor {
    point: POINT,
    right: bool,
}
impl Anchor {
    unsafe fn cursor() -> Self {
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        Self {
            point,
            right: false,
        }
    }
    unsafe fn work_area(self) -> RECT {
        let monitor = MonitorFromPoint(self.point, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            return info.rcWork;
        }
        let mut work = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
        work
    }
    fn place(self, work: RECT, w: i32, h: i32) -> POINT {
        let x = if self.right {
            self.point.x - w
        } else {
            self.point.x
        };
        let y = if self.point.y + h > work.bottom && self.point.y - h >= work.top {
            self.point.y - h
        } else {
            self.point.y
        };
        POINT {
            x: x.clamp(work.left, (work.right - w).max(work.left)),
            y: y.clamp(work.top, (work.bottom - h).max(work.top)),
        }
    }
}
unsafe fn flag(action: u32) -> bool {
    let mut value = 0i32;
    SystemParametersInfoW(action, 0, (&mut value as *mut i32).cast(), 0) != 0 && value != 0
}
unsafe fn system_required() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    flag(SPI_GETSCREENREADER)
        || (SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && hc.dwFlags & HCF_HIGHCONTRASTON != 0)
}

// Keep native controls for accessibility and as a fallback on GDI failures.
unsafe fn system(owner: HWND, items: &[(&str, A)], anchor: Anchor) -> A {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return A::None;
    }
    for (i, &(s, a)) in items.iter().enumerate() {
        let mut flags = if s.is_empty() {
            MF_SEPARATOR
        } else if a == A::None {
            MF_GRAYED
        } else {
            MF_STRING
        };
        let (label, hint, checked) = design::menu_label(s);
        let label = i18n::tr(label);
        if checked {
            flags |= MF_CHECKED;
        }
        let mut title = label.replace('&', "&&");
        if !hint.is_empty() {
            title.push('\t');
            title.push_str(hint);
        }
        AppendMenuW(menu, flags, i + 1, wide(&title).as_ptr());
    }
    let mut flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
    if anchor.right {
        flags |= TPM_RIGHTALIGN;
    }
    if !design::menu_motion() {
        flags |= TPM_NOANIMATION;
    }
    let n = TrackPopupMenu(
        menu,
        flags,
        anchor.point.x,
        anchor.point.y,
        0,
        owner,
        null(),
    );
    DestroyMenu(menu);
    items
        .get(n.wrapping_sub(1) as usize)
        .map_or(A::None, |i| i.1)
}

pub(crate) fn choose(h: HWND, items: &[(&str, A)]) -> A {
    unsafe { choose_at(h, items, Anchor::cursor(), &[]) }
}
pub(crate) fn main_menu(
    h: HWND,
    (x, y): (i32, i32),
    tools: &[(&str, A)],
    items: &[(&str, A)],
) -> A {
    unsafe {
        let mut point = POINT { x, y };
        ClientToScreen(h, &mut point);
        choose_at(h, items, Anchor { point, right: true }, tools)
    }
}
unsafe fn choose_at(h: HWND, items: &[(&str, A)], anchor: Anchor, tools: &[(&str, A)]) -> A {
    if !system_required() {
        let mut entries = rows(items);
        if let Some(item) = entries.iter_mut().find(|item| item.action == A::MoreTools) {
            item.children = rows(tools);
        }
        if let Some(action) = present(h, &mut entries, anchor) {
            return action;
        }
    }
    system(h, items, anchor)
}

fn step(rows: &[Row], start: Option<usize>, forward: bool) -> Option<usize> {
    let n = rows.len();
    if n == 0 {
        return None;
    }
    let origin = start.unwrap_or(if forward { n - 1 } else { 0 });
    (1..=n)
        .map(|i| {
            if forward {
                (origin + i) % n
            } else {
                (origin + n - i) % n
            }
        })
        .find(|&i| rows[i].enabled())
}

enum Pick {
    Choice(usize),
    Back,
    Dismiss,
}
unsafe fn present(h: HWND, rows: &mut [Row], anchor: Anchor) -> Option<A> {
    let mut focus = None;
    loop {
        match track(h, rows, anchor, focus)? {
            Pick::Dismiss => return Some(A::None),
            Pick::Back => return Some(A::Escape),
            Pick::Choice(i) => {
                let item = &mut rows[i];
                if item.back {
                    return Some(A::Escape);
                }
                if item.children.is_empty() {
                    return Some(item.action);
                }
                if !item.children[0].back {
                    let mut back = Row::new(&item.title, A::None);
                    back.glyph = '\u{f060}';
                    back.back = true;
                    item.children.insert(0, back);
                    item.children.insert(1, Row::new("", A::None));
                }
                let chosen = present(h, &mut item.children, anchor)?;
                if chosen != A::Escape {
                    return Some(chosen);
                }
                focus = Some(i);
            }
        }
    }
}

struct Popup(HWND);
impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            if GetCapture() == self.0 {
                ReleaseCapture();
            }
            DestroyWindow(self.0);
        }
    }
}

unsafe fn track(owner: HWND, rows: &[Row], anchor: Anchor, focus: Option<usize>) -> Option<Pick> {
    let mut view = surface::Frame::new(owner, rows, anchor, focus)?;
    let hwnd = CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        wide("STATIC").as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        owner,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if hwnd.is_null() {
        return None;
    }
    let _window = Popup(hwnd);
    let mut animate = design::menu_motion()
        && flag(SPI_GETMENUANIMATION)
        && flag(SPI_GETCLIENTAREAANIMATION)
        && SetTimer(hwnd, 1, 15, None) != 0;
    let mut alpha = if animate { 88 } else { 255 };
    if !view.show(hwnd, alpha) {
        return None;
    }
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    SetCapture(hwnd);
    let start = Instant::now();
    let mut down = None;
    let mut msg = MSG::default();
    let mut last_mouse = POINT::default();
    GetCursorPos(&mut last_mouse);
    while GetCapture() == hwnd && IsWindow(owner) != 0 && GetForegroundWindow() == owner {
        let result = GetMessageW(&mut msg, null_mut(), 0, 0);
        if result <= 0 {
            if result == 0 {
                PostQuitMessage(msg.wParam as i32);
            }
            break;
        }
        let pick = || view.hit(msg.pt);
        let previous = view.selected;
        let offset = view.offset;
        match msg.message {
            WM_TIMER if msg.hwnd == hwnd && animate => {
                let t = (start.elapsed().as_secs_f32() / 0.105).min(1.);
                alpha = (255. - 167. * (1. - t).powi(3)).round() as u8;
                if alpha == 255 {
                    KillTimer(hwnd, 1);
                    animate = false;
                }
                view.show(hwnd, alpha);
                continue;
            }
            WM_MOUSEMOVE => {
                if (msg.pt.x, msg.pt.y) == (last_mouse.x, last_mouse.y) {
                    continue;
                }
                last_mouse = msg.pt;
                view.selected = pick();
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                if !view.contains(msg.pt) {
                    break;
                }
                down = pick();
                view.selected = down;
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some(i) = down.take().filter(|i| Some(*i) == pick()) {
                    return Some(Pick::Choice(i));
                }
            }
            WM_MOUSEWHEEL => {
                let dy = (msg.wParam >> 16) as i16;
                view.scroll(if dy > 0 { -3 } else { 3 });
                view.selected = view.hit(msg.pt);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                match msg.wParam as u16 {
                    VK_ESCAPE | VK_LEFT => {
                        return Some(if rows.first().is_some_and(|r| r.back) {
                            Pick::Back
                        } else {
                            Pick::Dismiss
                        })
                    }
                    VK_RETURN | VK_SPACE | VK_RIGHT => {
                        if let Some(i) = view.selected {
                            if msg.wParam != VK_RIGHT as usize || !rows[i].children.is_empty() {
                                return Some(Pick::Choice(i));
                            }
                        }
                    }
                    VK_UP | VK_DOWN | VK_TAB => {
                        let next = msg.wParam == VK_DOWN as usize
                            || (msg.wParam == VK_TAB as usize && GetKeyState(VK_SHIFT as i32) >= 0);
                        view.selected = step(rows, previous, next);
                    }
                    VK_HOME | VK_END => {
                        view.selected = step(rows, None, msg.wParam == VK_HOME as usize)
                    }
                    VK_PRIOR | VK_NEXT => view.page(msg.wParam == VK_NEXT as usize),
                    VK_MENU | VK_F10 => break,
                    VK_F4 if msg.message == WM_SYSKEYDOWN => {
                        PostMessageW(owner, WM_CLOSE, 0, 0);
                        break;
                    }
                    _ => {
                        TranslateMessage(&msg);
                        continue;
                    }
                }
                view.reveal();
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(msg.wParam as u32).filter(|c| !c.is_control()) {
                    let prefix = ch.to_lowercase().to_string();
                    if let Some(n) = (1..=rows.len())
                        .map(|n| (previous.unwrap_or(rows.len() - 1) + n) % rows.len())
                        .find(|&i| {
                            rows[i].enabled() && rows[i].title.to_lowercase().starts_with(&prefix)
                        })
                    {
                        view.selected = Some(n);
                        view.reveal();
                    }
                }
            }
            WM_KEYUP | WM_SYSKEYUP | WM_SYSCHAR => continue,
            WM_CANCELMODE => break,
            WM_CLOSE if msg.hwnd == owner => {
                PostMessageW(owner, WM_CLOSE, 0, 0);
                break;
            }
            _ => {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
                continue;
            }
        }
        if offset != view.offset || previous != view.selected {
            view.refresh(previous, offset != view.offset);
            if !view.show(hwnd, alpha) {
                break;
            }
        }
    }
    Some(Pick::Dismiss)
}

#[cfg(test)]
mod tests;
