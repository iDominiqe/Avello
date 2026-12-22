//! Cached, transparent DirectWrite layer for the clock in gallery themes.
//! Direct2D is created lazily. Native modes and the fallback use the GDI painter.
use super::*;
use windows::{
    core::{w, PCWSTR},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Gdi,
    },
};

#[derive(PartialEq)]
struct Key {
    time: String,
    date: String,
    family: &'static str,
    size: i32,
    height: i32,
    ink: u32,
    dim: u32,
    shadow: bool,
}

#[derive(Default)]
struct D2d {
    factory: Option<ID2D1Factory>,
    target: Option<ID2D1DCRenderTarget>,
    write: Option<IDWriteFactory>,
}

thread_local! {
    static D2D: RefCell<D2d> = const { RefCell::new(D2d { factory: None, target: None, write: None }) };
    static CLOCK: RefCell<Option<(Key, Option<BackBuffer>)>> = const { RefCell::new(None) };
}

unsafe fn d2d_factory() -> Option<ID2D1Factory> {
    D2D.with(|state| {
        let mut s = state.borrow_mut();
        if let Some(f) = &s.factory {
            return Some(f.clone());
        }
        let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
        s.factory = Some(f.clone());
        Some(f)
    })
}

unsafe fn dwrite_factory() -> Option<IDWriteFactory> {
    D2D.with(|state| {
        let mut s = state.borrow_mut();
        if let Some(w) = &s.write {
            return Some(w.clone());
        }
        let w: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        s.write = Some(w.clone());
        Some(w)
    })
}

unsafe fn create_target(factory: &ID2D1Factory, software: bool) -> Option<ID2D1DCRenderTarget> {
    factory
        .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: if software {
                D2D1_RENDER_TARGET_TYPE_SOFTWARE
            } else {
                D2D1_RENDER_TARGET_TYPE_DEFAULT
            },
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        })
        .ok()
}

unsafe fn drop_target() {
    D2D.with(|state| {
        state.borrow_mut().target = None;
    });
}

fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let channel = |n: u32| ((rgb >> n) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a,
    }
}

unsafe fn surface(dc: HDC, width: i32, height: i32) -> Option<(BackBuffer, ID2D1DCRenderTarget)> {
    if width < 1 || height < 1 || width.saturating_mul(height) > 1_200_000 {
        return None;
    }
    // Unlike a screen-compatible bitmap, a top-down BGRA DIB keeps the alpha channel.
    let mut layer = BackBuffer {
        dc: CreateCompatibleDC(dc),
        w: width,
        h: height,
        ..Default::default()
    };
    if layer.dc.is_null() {
        return None;
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    };
    let mut bits = null_mut();
    layer.bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if layer.bmp.is_null() {
        return None;
    }
    layer.old = SelectObject(layer.dc, layer.bmp);
    let factory = d2d_factory()?;
    let rect = windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    let target = D2D.with(|state| state.borrow().target.clone());
    if let Some(target) = target {
        if target.BindDC(Gdi::HDC(layer.dc), &rect).is_ok() {
            return Some((layer, target));
        }
        drop_target();
    }
    // Prefer Direct2D default (hardware-capable) rendering and fall back to software.
    for software in [false, true] {
        if let Some(target) = create_target(&factory, software) {
            if target.BindDC(Gdi::HDC(layer.dc), &rect).is_ok() {
                D2D.with(|state| state.borrow_mut().target = Some(target.clone()));
                return Some((layer, target));
            }
        }
    }
    None
}

unsafe fn composite(dc: HDC, x: i32, y: i32, layer: &BackBuffer, alpha: u8) -> bool {
    GdiAlphaBlend(
        dc,
        x,
        y,
        layer.w,
        layer.h,
        layer.dc,
        0,
        0,
        layer.w,
        layer.h,
        BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        },
    ) != 0
}

unsafe fn render(dc: HDC, key: &Key, width: i32) -> Option<BackBuffer> {
    let (layer, target) = surface(dc, width, key.height)?;
    let write = dwrite_factory()?;
    let scale = key.height as f32 / 144.;
    let family = wide(key.family);
    let format = |px, weight| -> windows::core::Result<IDWriteTextFormat> {
        let fmt = write.CreateTextFormat(
            PCWSTR(family.as_ptr()),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            px,
            w!("ru-RU"),
        )?;
        fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(fmt)
    };
    let clock = format(key.size as f32, DWRITE_FONT_WEIGHT_LIGHT).ok()?;
    let caption = format(17. * scale, DWRITE_FONT_WEIGHT_MEDIUM).ok()?;
    let brush = target
        .CreateSolidColorBrush(&color(key.ink, 1.), None)
        .ok()?;
    target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    target.BeginDraw();
    target.Clear(None);
    for (s, font, y, h, tint) in [
        (&key.time, &clock, 0., 108., key.ink),
        (&key.date, &caption, 105., 32., key.dim),
    ] {
        let text: Vec<_> = s.encode_utf16().collect();
        let draw = |dy: f32, rgba: D2D1_COLOR_F| {
            brush.SetColor(&rgba);
            let rect = D2D_RECT_F {
                left: 0.,
                right: width as f32,
                top: (y + dy) * scale,
                bottom: (y + h + dy) * scale,
            };
            target.DrawText(
                &text,
                font,
                &rect,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        };
        if key.shadow {
            draw(2., color(0x030417, 0.45));
            draw(1., color(0x030417, 0.6));
        }
        draw(0., color(tint, 1.));
    }
    if target.EndDraw(None, None).is_err() {
        drop_target();
        return None;
    }
    Some(layer)
}

impl Canvas {
    pub(super) unsafe fn studio_clock(
        &self,
        mid: i32,
        y: i32,
        time: &str,
        date: &str,
        size: i32,
        shadow: bool,
    ) -> bool {
        let key = Key {
            time: time.into(),
            date: date.into(),
            family: design::family(),
            size: self.p(size),
            height: self.p(144),
            ink: self.ink,
            dim: self.dim,
            shadow,
        };
        let width = self.p(400);
        CLOCK.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.as_ref().is_none_or(|(k, _)| k != &key) {
                let layer = render(self.dc, &key, width);
                *cache = Some((key, layer));
            }
            let Some((_, Some(layer))) = cache.as_ref() else {
                return false;
            };
            composite(self.dc, self.p(mid) - layer.w / 2, self.p(y), layer, 255)
        })
    }
}

#[derive(PartialEq)]
struct Glass {
    width: i32,
    height: i32,
    radius: i32,
    tint: u32,
    rim: u32,
    opacity: u8,
    rim_alpha: u8,
}
impl Glass {
    unsafe fn render(&self, dc: HDC) -> Option<BackBuffer> {
        let (layer, target) = surface(dc, self.width, self.height)?;
        let brush = target
            .CreateSolidColorBrush(&color(self.tint, self.opacity as f32 / 255.), None)
            .ok()?;
        let inset = if self.rim_alpha == 0 { 0. } else { 0.5 };
        let shape = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: inset,
                top: inset,
                right: self.width as f32 - inset,
                bottom: self.height as f32 - inset,
            },
            radiusX: self.radius as f32,
            radiusY: self.radius as f32,
        };
        target.BeginDraw();
        target.Clear(None);
        target.FillRoundedRectangle(&shape, &brush);
        if self.rim_alpha > 0 {
            brush.SetColor(&color(self.rim, self.rim_alpha as f32 / 255.));
            target.DrawRoundedRectangle(&shape, &brush, 1., None);
        }
        if target.EndDraw(None, None).is_err() {
            drop_target();
            return None;
        }
        Some(layer)
    }
}

// Cache identical tiles once for all shortcuts. Cap both the entry count and
// the number of bitmap pixels, including while resizing on a high-DPI monitor.
type GlassCache = std::collections::VecDeque<(Glass, Option<BackBuffer>)>;
thread_local! {
    static PANELS: RefCell<GlassCache> = const { RefCell::new(GlassCache::new()) };
}

impl Canvas {
    pub(super) unsafe fn glass_layer(
        &self,
        r: RECT,
        tint: u32,
        opacity: u8,
        radius: i32,
        rim: u32,
    ) -> bool {
        self.panel_layer(r, tint, opacity, radius, rim, 255)
    }
    pub(super) unsafe fn solid_panel(
        &self,
        r: RECT,
        tint: u32,
        radius: i32,
        rim: Option<u32>,
    ) -> bool {
        let (rim_col, rim_alpha) = match rim {
            Some(c) => (c, 255),
            None => (tint, 0),
        };
        self.panel_layer_rim(r, tint, 255, radius, rim_col, 255, rim_alpha)
    }
    pub(super) unsafe fn panel_layer(
        &self,
        r: RECT,
        tint: u32,
        opacity: u8,
        radius: i32,
        rim: u32,
        alpha: u8,
    ) -> bool {
        self.panel_layer_rim(r, tint, opacity, radius, rim, alpha, 178)
    }
    unsafe fn panel_layer_rim(
        &self,
        r: RECT,
        tint: u32,
        opacity: u8,
        radius: i32,
        rim: u32,
        alpha: u8,
        rim_alpha: u8,
    ) -> bool {
        // A rounded rectangle has a uniform middle. Store both end caps
        // and one center column even as the tab or address width changes.
        let width = r.right - r.left;
        let height = r.bottom - r.top;
        if width < 2 || height < 2 || radius <= 0 {
            return false;
        }
        let radius = radius.min(width / 2).min(height / 2);
        let cap = radius + 2;
        let key = Glass {
            width: width.min(2 * cap + 1),
            height,
            radius,
            tint,
            opacity,
            rim,
            rim_alpha,
        };
        PANELS.with(|cache| {
            let mut cache = cache.borrow_mut();
            let idx = if let Some(i) = cache.iter().position(|(k, _)| k == &key) {
                i
            } else {
                let layer = key.render(self.dc);
                cache.push_front((key, layer));
                let mut pixels = 0i64;
                let keep = cache
                    .iter()
                    .take(48)
                    .take_while(|(key, _)| {
                        pixels += i64::from(key.width) * i64::from(key.height);
                        pixels <= 2_400_000
                    })
                    .count()
                    .max(1);
                cache.truncate(keep);
                0
            };
            let Some(layer) = cache[idx].1.as_ref() else {
                return false;
            };
            if width == layer.w {
                return composite(self.dc, r.left, r.top, layer, alpha);
            }
            let blit = |offset, length, src, span| {
                GdiAlphaBlend(
                    self.dc,
                    r.left + offset,
                    r.top,
                    length,
                    layer.h,
                    layer.dc,
                    src,
                    0,
                    span,
                    layer.h,
                    BLENDFUNCTION {
                        BlendOp: 0,
                        BlendFlags: 0,
                        SourceConstantAlpha: alpha,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    },
                ) != 0
            };
            blit(0, cap, 0, cap)
                && blit(cap, width - 2 * cap, cap, 1)
                && blit(width - cap, cap, cap + 1, cap)
        })
    }
}
pub(super) fn clear() {
    PANELS.with(|cache| cache.borrow_mut().clear());
    CLOCK.with(|cache| cache.take());
    D2D.with(|state| {
        state.borrow_mut().target = None;
    });
}

pub(super) fn shutdown() {
    clear();
    D2D.with(|state| *state.borrow_mut() = D2d::default());
}

#[test]
fn reused_d2d_target_renders_panels_and_clears() {
    unsafe {
        let screen = GetDC(null_mut());
        assert!(!screen.is_null());
        let mut buf = BackBuffer::default();
        let (dc, _) = buf.ensure(screen, 160, 80).unwrap();
        ReleaseDC(null_mut(), screen);

        let a = Glass {
            width: 36,
            height: 28,
            radius: 10,
            tint: 0x161922,
            rim: 0x73b7ff,
            opacity: 220,
            rim_alpha: 178,
        };
        let l1 = a.render(dc);
        let l2 = a.render(dc);
        assert!(l1.is_some() && l2.is_some());
        clear();
        let l3 = a.render(dc);
        assert!(l3.is_some());
        clear();
    }
}
