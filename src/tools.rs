use super::*;
use serde_json::Value;
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler as Callback, ExecuteScriptCompletedHandler,
};
use windows::core::{w, Interface, HSTRING};

pub fn enable(view: &WebView) {
    unsafe {
        if let Ok(settings) = view.webview().Settings() {
            let _ = settings.SetAreDevToolsEnabled(true);
        }
    }
}

pub fn print_page(view: &WebView) -> bool {
    unsafe {
        view.webview()
            .cast::<ICoreWebView2_16>()
            .is_ok_and(|core| core.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER).is_ok())
    }
}

pub fn save_page(view: &WebView) -> bool {
    unsafe {
        view.webview().cast::<ICoreWebView2_25>().is_ok_and(|core| {
            core.ShowSaveAsUI(&webview2_com::ShowSaveAsUICompletedHandler::create(
                Box::new(|_, _| Ok(())),
            ))
            .is_ok()
        })
    }
}

fn dom(view: ICoreWebView2, h: HWND) {
    unsafe {
        if view
            .ExecuteScript(
                w!("document.documentElement.outerHTML"),
                &ExecuteScriptCompletedHandler::create(Box::new(move |status, json| {
                    let text = status
                        .ok()
                        .and_then(|_| serde_json::from_str::<String>(&json).ok());
                    send(h, Event::PageCode(text.map(|s| (s, true))));
                    Ok(())
                })),
            )
            .is_err()
        {
            send(h, Event::PageCode(None));
        }
    }
}

fn resource(tree: &str) -> Option<HSTRING> {
    let tree: Value = serde_json::from_str(tree).ok()?;
    let frame = &tree["frameTree"]["frame"];
    let url = frame["url"].as_str()?;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    Some(HSTRING::from(
        serde_json::json!({"frameId":frame["id"].as_str()?,"url":url}).to_string(),
    ))
}

pub fn request(view: &WebView, h: HWND) {
    unsafe {
        let core = view.webview();
        let next = core.clone();
        if core
            .CallDevToolsProtocolMethod(
                w!("Page.enable"),
                w!("{}"),
                &Callback::create(Box::new(move |_, _| {
                    read_source(next, h);
                    Ok(())
                })),
            )
            .is_err()
        {
            read_source(core, h);
        }
    }
}

fn read_source(core: ICoreWebView2, h: HWND) {
    unsafe {
        let tab = core.clone();
        if core
            .CallDevToolsProtocolMethod(
                w!("Page.getFrameTree"),
                w!("{}"),
                &Callback::create(Box::new(move |status, tree| {
                    let Some(args) = status.ok().and_then(|_| resource(&tree)) else {
                        dom(tab, h);
                        return Ok(());
                    };
                    let fallback = tab.clone();
                    if tab
                        .CallDevToolsProtocolMethod(
                            w!("Page.getResourceContent"),
                            &args,
                            &Callback::create(Box::new(move |status, json| {
                                let data = status
                                    .ok()
                                    .and_then(|_| serde_json::from_str::<Value>(&json).ok());
                                if let Some(mut data) = data {
                                    if data["base64Encoded"] == false {
                                        if let Value::String(text) = data["content"].take() {
                                            send(h, Event::PageCode(Some((text, false))));
                                            return Ok(());
                                        }
                                    }
                                }
                                dom(fallback, h);
                                Ok(())
                            })),
                        )
                        .is_err()
                    {
                        dom(tab, h);
                    }
                    Ok(())
                })),
            )
            .is_err()
        {
            dom(core, h);
        }
    }
}

const CLASS: &str = "AvelloSourceWindow";
const SEARCH: i32 = 301;
const CODE: i32 = 302;

pub fn show(owner: HWND, text: &str, dom: bool) -> bool {
    let Some(h) = create(owner, text, dom) else {
        return false;
    };
    unsafe {
        ShowWindow(h, SW_SHOW);
        SetFocus(GetDlgItem(h, CODE));
    }
    true
}

#[cfg(test)]
pub fn verify_search(owner: HWND, text: &str) {
    let h = create(owner, text, true).unwrap();
    unsafe {
        SetWindowTextW(GetDlgItem(h, SEARCH), wide("draft").as_ptr());
        search(h);
        let mut hit = [0i32; 2];
        SendMessageW(
            GetDlgItem(h, CODE),
            WM_USER + 52,
            0,
            hit.as_mut_ptr() as isize,
        );
        DestroyWindow(h);
        assert_eq!(hit[1] - hit[0], 5);
    }
}

fn create(owner: HWND, text: &str, dom: bool) -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide(CLASS);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        });
        if GetModuleHandleW(w!("Msftedit.dll").as_ptr()).is_null()
            && LoadLibraryW(w!("Msftedit.dll").as_ptr()).is_null()
        {
            return None;
        }
        let title = if dom {
            "Avello · Текущий DOM (исходный ответ недоступен)"
        } else {
            "Avello · Исходный код страницы"
        };
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(title).as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1000,
            700,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return None;
        }
        let find = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("EDIT").as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
            0,
            0,
            1,
            1,
            h,
            SEARCH as HMENU,
            instance,
            null(),
        );
        let code = CreateWindowExW(
            0,
            w!("RICHEDIT50W").as_ptr(),
            null(),
            WS_CHILD
                | WS_VISIBLE
                | WS_VSCROLL
                | (ES_READONLY | ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32,
            0,
            0,
            1,
            1,
            h,
            CODE as HMENU,
            instance,
            null(),
        );
        if code.is_null() || find.is_null() {
            DestroyWindow(h);
            return None;
        }
        SendMessageW(
            find,
            EM_SETCUEBANNER,
            1,
            wide("Поиск по коду · Ctrl+F · Enter для следующего совпадения").as_ptr() as isize,
        );
        SendMessageW(code, WM_USER + 89, 1, 0); // EM_SETTEXTMODE, TM_PLAINTEXT
        SendMessageW(code, WM_USER + 53, 0, 0x7ffffffe); // EM_EXLIMITTEXT
        SendMessageW(
            code,
            WM_SETFONT,
            GetStockObject(ANSI_FIXED_FONT) as usize,
            0,
        );
        if SetWindowTextW(code, wide(&text.replace('\0', "�")).as_ptr()) == 0 {
            DestroyWindow(h);
            return None;
        }
        SendMessageW(h, WM_SIZE, 0, 0);
        Some(h)
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_SIZE {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let bar = (34 * GetDpiForWindow(h) / 96) as i32;
        MoveWindow(GetDlgItem(h, SEARCH), 0, 0, r.right, bar, 1);
        MoveWindow(
            GetDlgItem(h, CODE),
            0,
            bar,
            r.right,
            (r.bottom - bar).max(0),
            1,
        );
        return 0;
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn search(h: HWND) {
    let field = GetDlgItem(h, SEARCH);
    let code = GetDlgItem(h, CODE);
    let mut query = vec![0u16; GetWindowTextLengthW(field) as usize + 1];
    if GetWindowTextW(field, query.as_mut_ptr(), query.len() as i32) == 0 {
        return;
    }
    #[repr(C)]
    struct Find {
        range: [i32; 2],
        text: *const u16,
        hit: [i32; 2],
    }
    let mut req = Find {
        range: [0, -1],
        text: query.as_ptr(),
        hit: [0; 2],
    };
    SendMessageW(code, WM_USER + 52, 0, req.hit.as_mut_ptr() as isize); // EM_EXGETSEL
    for start in [req.hit[1], 0] {
        req.range[0] = start;
        if SendMessageW(code, WM_USER + 124, 1, &mut req as *mut _ as isize) >= 0 {
            // EM_FINDTEXTEXW
            SendMessageW(code, EM_SETSEL, req.hit[0] as usize, req.hit[1] as isize);
            SendMessageW(code, EM_SCROLLCARET, 0, 0);
            return;
        }
    }
    SendMessageW(field, EM_SETSEL, 0, -1);
}

pub unsafe fn source_key(msg: &MSG) -> bool {
    let h = GetAncestor(msg.hwnd, GA_ROOT);
    let mut name = [0u16; 32];
    let n = GetClassNameW(h, name.as_mut_ptr(), 32);
    if !name[..n as usize].iter().copied().eq(CLASS.encode_utf16()) {
        return false;
    }
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    match msg.wParam {
        70 if ctrl => {
            let find = GetDlgItem(h, SEARCH);
            SetFocus(find);
            SendMessageW(find, EM_SETSEL, 0, -1);
        }
        65 if ctrl => {
            SendMessageW(msg.hwnd, EM_SETSEL, 0, -1);
        }
        27 => {
            DestroyWindow(h);
        }
        13 | 114 => search(h),
        _ => {
            TranslateMessage(msg);
            DispatchMessageW(msg);
        }
    }
    true
}
