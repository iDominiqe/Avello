//! Rounded, theme-aware floating update progress card owned by the main window.
//! Uses UpdateLayeredWindow so it stays visible above any WebView2 child surface.
use super::DownloadProgress;
use crate::{design, i18n, landscape::mix, paint, paint::BackBuffer, rgb, wide};
use std::sync::{atomic::Ordering, Arc, Once};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, SIZE, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture},
    UI::WindowsAndMessaging::*,
};

const CARD_W: i32 = 392;
const CARD_H: i32 = 278;
const PAD: i32 = 14;
const CLOSE_ID: usize = 101;
const CANCEL_ID: usize = 102;

struct OverlayState {
    owner: HWND,
    version: String,
    colors: design::Colors,
    scale: f32,
    progress: Arc<DownloadProgress>,
    hover: usize,
    hide_rect: RECT,
    cancel_rect: RECT,
    drag_rect: RECT,
    dragging: bool,
    drag_offset: POINT,
    surface: Option<BackBuffer>,
    bits: *mut u32,
    surf_w: i32,
    surf_h: i32,
    panel_cache: Vec<u32>,
    panel_w: i32,
    panel_h: i32,
}

#[derive(Default)]
pub struct Overlay {
    hwnd: usize,
}

impl Overlay {
    fn raw(&self) -> HWND {
        self.hwnd as HWND
    }

    pub fn is_open(&self) -> bool {
        self.hwnd != 0 && unsafe { IsWindow(self.raw()) != 0 }
    }

    pub unsafe fn show(
        &mut self,
        owner: HWND,
        version: &str,
        prefs: &crate::Prefs,
        progress: Arc<DownloadProgress>,
    ) {
        self.hide();
        static CLASS_ONCE: Once = Once::new();
        let cls = wide("AvelloUpdateOverlay");
        let instance = GetModuleHandleW(std::ptr::null());
        CLASS_ONCE.call_once(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                lpszClassName: cls.as_ptr(),
                ..Default::default()
            });
        });

        let scale = (windows_sys::Win32::UI::HiDpi::GetDpiForWindow(owner).max(96) as f32) / 96.0;
        let w = ((CARD_W + PAD * 2) as f32 * scale).round() as i32;
        let h = ((CARD_H + PAD * 2) as f32 * scale).round() as i32;
        let (x, y) = centered_origin(owner, w, h);

        let state = Box::new(OverlayState {
            owner,
            version: version.to_string(),
            colors: design::colors(prefs),
            scale,
            progress,
            hover: 0,
            hide_rect: RECT::default(),
            cancel_rect: RECT::default(),
            drag_rect: RECT::default(),
            dragging: false,
            drag_offset: POINT::default(),
            surface: None,
            bits: std::ptr::null_mut(),
            surf_w: 0,
            surf_h: 0,
            panel_cache: Vec::new(),
            panel_w: 0,
            panel_h: 0,
        });

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            cls.as_ptr(),
            wide("Avello Update").as_ptr(),
            WS_POPUP,
            x,
            y,
            w,
            h,
            owner,
            std::ptr::null_mut(),
            instance,
            Box::into_raw(state).cast(),
        );
        if !hwnd.is_null() {
            self.hwnd = hwnd as usize;
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            self.refresh();
        }
    }

    pub unsafe fn refresh(&self) {
        if self.is_open() {
            paint_layered(self.raw());
        }
    }

    pub unsafe fn reposition(&self, owner: HWND) {
        if !self.is_open() {
            return;
        }
        let mut r = RECT::default();
        if GetWindowRect(self.raw(), &mut r) == 0 {
            return;
        }
        let (x, y) = centered_origin(owner, r.right - r.left, r.bottom - r.top);
        SetWindowPos(
            self.raw(),
            std::ptr::null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }

    pub unsafe fn hide(&mut self) {
        if self.hwnd != 0 {
            let h = self.raw();
            self.hwnd = 0;
            if IsWindow(h) != 0 {
                DestroyWindow(h);
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            self.hide();
        }
    }
}

unsafe fn centered_origin(owner: HWND, w: i32, h: i32) -> (i32, i32) {
    let mut pr = RECT::default();
    if GetWindowRect(owner, &mut pr) != 0 {
        (
            pr.left + ((pr.right - pr.left) - w) / 2,
            pr.top + ((pr.bottom - pr.top) - h) / 2,
        )
    } else {
        (120, 120)
    }
}

fn pt_in(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn px(s: f32, v: i32) -> i32 {
    (v as f32 * s).round() as i32
}

fn format_mb(bytes: u64) -> String {
    format!("{:.1} {}", bytes as f64 / 1_048_576.0, i18n::tr("МБ"))
}

unsafe fn build_panel_bg(st: &mut OverlayState, w: i32, h: i32) {
    if st.panel_w == w && st.panel_h == h && !st.panel_cache.is_empty() {
        return;
    }
    st.panel_cache.resize((w * h) as usize, 0);
    st.panel_w = w;
    st.panel_h = h;
    let pad = px(st.scale, PAD);
    let rad = px(st.scale, 16) as f32;
    let face = st.colors.base;
    let edge = mix(face, st.colors.accent, 0.45);
    for y in 0..h {
        let dy = (pad as f32 + rad - y.min(h - 1 - y) as f32) - 0.5;
        for x in 0..w {
            let dx = (pad as f32 + rad - x.min(w - 1 - x) as f32) - 0.5;
            let corner = (dx * dx + dy * dy).sqrt();
            let d = if dx > 0. && dy > 0. { corner } else { dx.max(dy) } - rad;
            st.panel_cache[(y * w + x) as usize] = if d <= -1.5 {
                0xff000000 | face
            } else if d < 0. {
                0xff000000 | mix(edge, face, (-d - 0.5).clamp(0., 1.))
            } else {
                let falloff = (1. - d / pad as f32).max(0.);
                let alpha = (68. * falloff.powi(3)).round() as u32;
                alpha << 24
            };
        }
    }
}

unsafe fn paint_layered(hwnd: HWND) {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OverlayState;
    if ptr.is_null() {
        return;
    }
    let st = &mut *ptr;
    let k = st.scale;
    let p = |v: i32| px(k, v);
    let w = p(CARD_W + PAD * 2);
    let h = p(CARD_H + PAD * 2);
    if st.surface.is_none() || st.surf_w != w || st.surf_h != h {
        let Some((buf, _dc, bits)) = BackBuffer::menu_surface(w, h) else {
            return;
        };
        st.surface = Some(buf);
        st.bits = bits;
        st.surf_w = w;
        st.surf_h = h;
    }
    build_panel_bg(st, w, h);
    let dst_pixels = std::slice::from_raw_parts_mut(st.bits, (w * h) as usize);
    dst_pixels.copy_from_slice(&st.panel_cache);

    let (buf_dc, _) = match st.surface.as_mut().unwrap().ensure(std::ptr::null_mut(), w, h) {
        Some(v) => v,
        None => return,
    };

    let ox = p(PAD);
    let oy = p(PAD);
    let cw = p(CARD_W);
    let c = st.colors;

    let got = st.progress.got.load(Ordering::Relaxed);
    let total = st.progress.total.load(Ordering::Relaxed).max(1);
    let stage = st.progress.stage.load(Ordering::Relaxed);

    let pct: u32 = match stage {
        0 => ((got.min(total) * 76) / total) as u32,
        1 => 84,
        2 => 94,
        _ => 100,
    };

    SetBkMode(buf_dc, TRANSPARENT as i32);
    SelectObject(buf_dc, GetStockObject(NULL_PEN));
    let brush = GetStockObject(DC_BRUSH);
    SelectObject(buf_dc, brush);

    let fill_rr = |x: i32, y: i32, rw: i32, rh: i32, r: i32, col: u32| {
        SetDCBrushColor(buf_dc, rgb(col));
        let d = p(r * 2);
        RoundRect(
            buf_dc,
            ox + p(x),
            oy + p(y),
            ox + p(x + rw),
            oy + p(y + rh),
            d,
            d,
        );
    };

    let draw_text = |x: i32, y: i32, rw: i32, rh: i32, s: &str, sz: i32, weight: i32, col: u32, center: bool| {
        let f = paint::cached_family(p(sz), weight, "Segoe UI");
        SelectObject(buf_dc, f);
        SetTextColor(buf_dc, rgb(col));
        let mut r = RECT {
            left: ox + p(x),
            top: oy + p(y),
            right: ox + p(x + rw),
            bottom: oy + p(y + rh),
        };
        let mut flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX;
        if center {
            flags |= DT_CENTER;
        }
        DrawTextW(buf_dc, i18n::wide_tr(s).as_ptr(), -1, &mut r, flags);
    };

    let draw_icon = |x: i32, y: i32, rw: i32, rh: i32, glyph: &str, sz: i32, col: u32| {
        let f = paint::cached_family(p(sz), 400, "Segoe MDL2 Assets");
        SelectObject(buf_dc, f);
        SetTextColor(buf_dc, rgb(col));
        let mut r = RECT {
            left: ox + p(x),
            top: oy + p(y),
            right: ox + p(x + rw),
            bottom: oy + p(y + rh),
        };
        DrawTextW(
            buf_dc,
            wide(glyph).as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_NOPREFIX,
        );
    };

    st.drag_rect = RECT {
        left: ox,
        top: oy,
        right: ox + cw,
        bottom: oy + p(58),
    };

    // Header badge + title
    fill_rr(18, 18, 38, 38, 11, mix(c.base, c.accent, 0.16));
    draw_icon(18, 18, 38, 38, "\u{e895}", 18, c.accent);
    let title = format!("{} v{}", i18n::tr("Обновление Avello"), st.version);
    draw_text(68, 16, 304, 22, &title, 15, 650, c.ink, false);
    draw_text(68, 38, 304, 18, "Безопасная автоматическая установка", 12, 400, c.dim, false);

    // Progress card
    fill_rr(18, 70, CARD_W - 36, 56, 12, c.field);
    let status_txt = match stage {
        0 => {
            if total > 0 {
                format!(
                    "{} · {} / {}",
                    i18n::tr("Загрузка с GitHub"),
                    format_mb(got),
                    format_mb(total)
                )
            } else {
                format!("{} · {}", i18n::tr("Загрузка с GitHub"), format_mb(got))
            }
        }
        1 => i18n::tr("Проверка подлинности SHA-256…").into_owned(),
        2 => i18n::tr("Распаковка и проверка файлов…").into_owned(),
        _ => i18n::tr("Перезапуск браузера…").into_owned(),
    };
    draw_text(32, 77, CARD_W - 118, 20, &status_txt, 12, 600, c.ink, false);
    draw_text(CARD_W - 84, 77, 54, 20, &format!("{pct}%"), 12, 700, c.accent, true);

    // Progress bar track + active fill
    let bar_w = CARD_W - 64;
    fill_rr(32, 104, bar_w, 10, 5, mix(c.base, c.surface, 0.6));
    let fill_w = ((bar_w * pct as i32) / 100).max(12);
    fill_rr(32, 104, fill_w, 10, 5, c.accent);

    // 4 verification steps
    let steps = [
        "Загрузка проверенного архива с GitHub",
        "Проверка контрольной суммы SHA-256",
        "Распаковка и проверка целостности",
        "Перезапуск Avello с сохранением вкладок",
    ];
    for (idx, label) in steps.iter().enumerate() {
        let sy = 138 + idx as i32 * 22;
        let done = (stage as usize) > idx || (stage >= 3 && idx == 3);
        let active = (stage as usize) == idx && stage < 3;
        let (glyph, col) = if done {
            ("\u{e73e}", c.accent)
        } else if active {
            ("\u{e916}", c.accent)
        } else {
            ("\u{ea3a}", c.dim)
        };
        draw_icon(22, sy, 20, 20, glyph, 11, col);
        draw_text(
            48,
            sy,
            CARD_W - 68,
            20,
            label,
            12,
            if active || done { 500 } else { 400 },
            if active || done { c.ink } else { c.dim },
            false,
        );
    }

    // Footer buttons
    let hide_col = if st.hover == CLOSE_ID {
        c.surface
    } else {
        c.field
    };
    fill_rr(18, 232, 174, 30, 9, hide_col);
    draw_text(18, 232, 174, 30, "Свернуть в фон", 12, 600, c.ink, true);
    st.hide_rect = RECT {
        left: ox + p(18),
        top: oy + p(232),
        right: ox + p(192),
        bottom: oy + p(262),
    };

    let can_cancel = stage < 2;
    let cancel_col = if !can_cancel {
        mix(c.base, c.field, 0.5)
    } else if st.hover == CANCEL_ID {
        mix(c.surface, 0xe56b6f, 0.28)
    } else {
        c.field
    };
    fill_rr(200, 232, 174, 30, 9, cancel_col);
    draw_text(
        200,
        232,
        174,
        30,
        "Отмена",
        12,
        600,
        if can_cancel { c.ink } else { c.dim },
        true,
    );
    st.cancel_rect = RECT {
        left: ox + p(200),
        top: oy + p(232),
        right: ox + p(374),
        bottom: oy + p(262),
    };

    // Restore opaque alpha on text/GDI shapes inside the rounded panel body
    let panel_x0 = ox;
    let panel_y0 = oy;
    let panel_x1 = ox + cw;
    let panel_y1 = oy + p(CARD_H);
    for y in panel_y0..panel_y1 {
        for x in panel_x0..panel_x1 {
            let idx = (y * w + x) as usize;
            if (st.panel_cache[idx] >> 24) == 255 {
                dst_pixels[idx] |= 0xff00_0000;
            }
        }
    }

    let mut pos = POINT::default();
    let mut r = RECT::default();
    GetWindowRect(hwnd, &mut r);
    pos.x = r.left;
    pos.y = r.top;
    let size = SIZE { cx: w, cy: h };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let screen = GetDC(std::ptr::null_mut());
    UpdateLayeredWindow(
        hwnd,
        screen,
        &pos,
        &size,
        buf_dc,
        &src,
        0,
        &blend,
        ULW_ALPHA,
    );
    ReleaseDC(std::ptr::null_mut(), screen);
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> isize {
    if m == WM_NCCREATE {
        let cs = &*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
        return 1;
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut OverlayState;
    if ptr.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let st = &mut *ptr;
    match m {
        WM_MOUSEMOVE => {
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            if st.dragging {
                let mut cur = POINT::default();
                GetCursorPos(&mut cur);
                SetWindowPos(
                    h,
                    std::ptr::null_mut(),
                    cur.x - st.drag_offset.x,
                    cur.y - st.drag_offset.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
                return 0;
            }
            let hover = if pt_in(st.hide_rect, x, y) {
                CLOSE_ID
            } else if pt_in(st.cancel_rect, x, y) {
                CANCEL_ID
            } else {
                0
            };
            if hover != st.hover {
                st.hover = hover;
                paint_layered(h);
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            if pt_in(st.drag_rect, x, y) {
                let mut cur = POINT::default();
                let mut wr = RECT::default();
                GetCursorPos(&mut cur);
                GetWindowRect(h, &mut wr);
                st.dragging = true;
                st.drag_offset = POINT {
                    x: cur.x - wr.left,
                    y: cur.y - wr.top,
                };
                SetCapture(h);
                return 0;
            }
        }
        WM_LBUTTONUP => {
            if st.dragging {
                st.dragging = false;
                ReleaseCapture();
                return 0;
            }
            let x = l as i16 as i32;
            let y = (l >> 16) as i16 as i32;
            if pt_in(st.hide_rect, x, y) {
                PostMessageW(st.owner, WM_APP + 11, 7, 0);
            } else if pt_in(st.cancel_rect, x, y) && st.progress.stage.load(Ordering::Relaxed) < 2 {
                PostMessageW(st.owner, WM_APP + 11, 8, 0);
            }
            return 0;
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
