use super::*;

// Render with the actual native painter, then put the live state back before
// starting a nested message loop. No session, edit control or WebView changes.
pub(super) unsafe fn snapshots(
    b: &mut Browser,
    prefs: &mut Prefs,
    pixels: &mut Vec<u32>,
    width: i32,
    height: i32,
) -> Option<([paint::BackBuffer; 2], [HDC; 2])> {
    let screen = GetDC(b.h);
    let mut bitmaps = [paint::BackBuffer::default(), paint::BackBuffer::default()];
    let dcs = bitmaps
        .each_mut()
        .map(|bmp| bmp.ensure(screen, width, height).map(|x| x.0));
    ReleaseDC(b.h, screen);
    let [Some(a), Some(z)] = dcs else { return None };
    let w = (width as f32 / b.scale).ceil() as i32;
    let h = (height as f32 / b.scale).ceil() as i32;
    let mut sample = vec![Tab::blank(0), Tab::blank(1)];
    sample[1].url = "avello://settings".into();
    sample[1].title = "Настройки".into();
    let hz = (b.motion.monitor_hz, b.motion.target_hz);
    macro_rules! render {
        ($($key:ident : $value:expr),*) => {{
            $(let $key=std::mem::replace(&mut b.$key,$value);)*
            b.motion.monitor_hz=hz.0;
            b.motion.target_hz=hz.1;
            std::mem::swap(&mut b.prefs,prefs);
            std::mem::swap(&mut b.scene,pixels);
            design::set_theme(&b.prefs);
            for (i,dc) in [a,z].into_iter().enumerate(){
                b.active=i;
                b.internal_page=if i==0{0}else{5};
                b.area=b.physical(b.geometry().page);
                b.paint(dc,RECT{left:0,top:0,right:width,bottom:height});
            }
            std::mem::swap(&mut b.scene,pixels);
            std::mem::swap(&mut b.prefs,prefs);
            design::set_theme(&b.prefs);
            $(b.$key=$key;)*
        }}
    }
    render!(w:w,hgt:h,area:R(0,0,1,1),active:0,tabs:sample,internal_page:0,settings_group:1,
        message:String::new(),settings_query:String::new(),settings_cache:None,regions:vec![],
        hover:A::None,paint_buf:Default::default(),home_preview:Default::default(),motion:Default::default(),tile_page:0,
        home_input:false,launching:false,scroll:Default::default(),offset:0,minute:0,
        split:None);
    Some((bitmaps, [a, z]))
}
struct Preview {
    frames: [HDC; 2],
    page: usize,
    height: i32,
    result: usize,
    font: HFONT,
    colors: design::Colors,
    title: Vec<u16>,
    k: f32,
}
impl Preview {
    fn px(&self, x: i32) -> i32 {
        (x as f32 * self.k).round() as i32
    }
    fn select(&mut self, h: HWND, choice: usize) {
        match choice {
            1 | 2 => self.result = choice,
            3 | 4 => {
                self.page = choice - 3;
                unsafe {
                    InvalidateRect(h, null(), 0);
                    for id in [3, 4] {
                        InvalidateRect(GetDlgItem(h, id), null(), 0);
                    }
                }
            }
            _ => {}
        }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            (*(l as *const CREATESTRUCTW)).lpCreateParams as isize,
        );
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Preview;
    if let Some(s) = ptr.as_mut() {
        match m {
            WM_CLOSE => {
                s.result = 2;
                return 0;
            }
            WM_COMMAND => {
                s.select(h, w & 65535);
                return 0;
            }
            WM_DRAWITEM => return button_face(l, s.colors, s.font, true, 3 + s.page),
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                BitBlt(dc, 0, 0, r.right, s.height, s.frames[s.page], 0, 0, SRCCOPY);
                let c = s.colors;
                r.top = s.height;
                SetDCBrushColor(dc, rgb(c.field));
                FillRect(dc, &r, GetStockObject(DC_BRUSH));
                SetDCBrushColor(dc, rgb(c.accent));
                let mut line = r;
                line.bottom = line.top + s.px(2);
                FillRect(dc, &line, GetStockObject(DC_BRUSH));
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, rgb(c.ink));
                let old = SelectObject(dc, s.font);
                r.left = s.px(20);
                r.right -= s.px(550);
                if r.right > r.left {
                    DrawTextW(
                        dc,
                        s.title.as_ptr(),
                        -1,
                        &mut r,
                        DT_END_ELLIPSIS | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
                    );
                }
                SelectObject(dc, old);
                EndPaint(h, &ps);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(h, m, w, l)
}

pub(super) unsafe fn show(b: &mut Browser, p: &mut Prefs, pixels: &mut Vec<u32>) -> bool {
    let instance = GetModuleHandleW(null());
    let cls = wide("AvelloThemePreview");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: cls.as_ptr(),
        ..Default::default()
    });
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(MonitorFromWindow(b.h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return false;
    }
    let r = mi.rcWork;
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    let k = b.scale.min(width as f32 / 560.);
    let px = |v: i32| (v as f32 * k).round() as i32;
    let content = height - px(68);
    let Some((_buffers, frames)) = snapshots(b, p, pixels, width, content) else {
        b.notify("Не удалось открыть предпросмотр");
        return false;
    };
    let font = paint::font(px(15), 600, "Segoe UI");
    let mut state = Preview {
        frames,
        page: 0,
        height: content,
        result: 0,
        font,
        k,
        colors: design::colors(p),
        title: i18n::wide_tr(&format!("Примерка   /   {}", p.theme_name())),
    };
    let h = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        i18n::wide_tr("Avello · Примерка темы").as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        r.left,
        r.top,
        width,
        height,
        b.h,
        null_mut(),
        instance,
        (&mut state as *mut Preview).cast(),
    );
    if h.is_null() {
        DeleteObject(font);
        return false;
    }
    for (id, title, x, size) in [
        (3, "Новая вкладка", 536, 144),
        (4, "Настройки", 386, 116),
        (2, "Отмена", 240, 98),
        (1, "Применить", 136, 118),
    ] {
        let button = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            i18n::wide_tr(title).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
            width - px(x),
            content + px(16),
            px(size),
            px(36),
            h,
            id as HMENU,
            instance,
            null(),
        );
        SendMessageW(button, WM_SETFONT, font as usize, 1);
    }
    EnableWindow(b.h, 0);
    ShowWindow(h, SW_SHOW);
    let mut msg = MSG::default();
    while state.result == 0 {
        if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
            PostQuitMessage(msg.wParam as i32);
            break;
        }
        if msg.message == WM_KEYDOWN {
            match msg.wParam {
                27 => break,
                37 | 39 => {
                    state.select(h, 4 - state.page);
                    continue;
                }
                _ => {}
            }
        }
        if IsDialogMessageW(h, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    EnableWindow(b.h, 1);
    SetActiveWindow(b.h);
    DestroyWindow(h);
    DeleteObject(font);
    state.result == 1
}
