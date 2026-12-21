//! Give the native single-line edit a theme-aware hint without intercepting
//! text, selection drawing, IME input, clipboard operations or accessibility.
use super::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

pub unsafe fn attach(edit: HWND) {
    if SetWindowSubclass(edit, Some(address_proc), 1, 0) == 0 {
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            0,
            i18n::wide_tr("Поиск или адрес сайта").as_ptr() as isize,
        );
    }
}

unsafe extern "system" fn address_proc(
    h: HWND,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    first: usize,
) -> isize {
    match msg {
        WM_LBUTTONDOWN => {
            let select = GetFocus() != h && GetKeyState(VK_SHIFT as i32) >= 0;
            SetWindowSubclass(h, Some(address_proc), id, select as usize);
        }
        WM_LBUTTONUP if first != 0 => {
            SetWindowSubclass(h, Some(address_proc), id, 0);
            let result = DefSubclassProc(h, msg, w, l);
            let (mut start, mut end) = (0u32, 0u32);
            SendMessageW(
                h,
                EM_GETSEL,
                (&mut start as *mut u32) as usize,
                (&mut end as *mut u32) as isize,
            );
            // Keep a range deliberately selected by dragging.
            if GetFocus() == h && start == end {
                SendMessageW(h, EM_SETSEL, 0, -1);
            }
            return result;
        }
        WM_CAPTURECHANGED | WM_CANCELMODE if first != 0 => {
            SetWindowSubclass(h, Some(address_proc), id, 0);
        }
        WM_SETFOCUS | WM_KILLFOCUS | WM_SETTEXT => {
            let result = DefSubclassProc(h, msg, w, l);
            InvalidateRect(h, null(), 0);
            return result;
        }
        WM_PAINT if GetFocus() != h && GetWindowTextLengthW(h) == 0 => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            if !dc.is_null() {
                let c = design::edit_palette();
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                SetDCBrushColor(dc, rgb(c.field));
                FillRect(dc, &r, GetStockObject(DC_BRUSH));
                let font = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
                let old = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, rgb(c.dim));
                let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
                let mut size = SIZE::default();
                let hint = wide("Ctrl+L");
                GetTextExtentPoint32W(dc, hint.as_ptr(), 6, &mut size);
                if r.right > size.cx * 9 && size.cx > 0 {
                    DrawTextW(dc, hint.as_ptr(), -1, &mut r, flags | DT_RIGHT);
                    r.right -= size.cx + 12;
                }
                DrawTextW(
                    dc,
                    i18n::wide_tr("Поиск или адрес сайта").as_ptr(),
                    -1,
                    &mut r,
                    flags | DT_END_ELLIPSIS,
                );
                SelectObject(dc, old);
                EndPaint(h, &ps);
            }
            return 0;
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(h, Some(address_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(h, msg, w, l)
}
