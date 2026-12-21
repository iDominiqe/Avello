use super::*;
use std::cell::Cell;
use std::collections::VecDeque;

#[derive(PartialEq)]
struct WallpaperKey {
    ptr: usize,
    len: usize,
    head: u32,
    mid: u32,
    tail: u32,
    width: i32,
    height: i32,
    cyber: bool,
    rev: u64,
}

#[derive(PartialEq)]
struct StripKey {
    base: u32,
    accent: u32,
    height: i32,
    bands: i32,
}

#[derive(PartialEq)]
struct BackdropKey {
    base: u32,
    field: u32,
    accent: u32,
    kind: u8,
    glow: u8,
}

thread_local! {
    static TINT: RefCell<BackBuffer> = RefCell::new(BackBuffer::default());
    static WALLPAPER: RefCell<VecDeque<(WallpaperKey, BackBuffer)>> = const { RefCell::new(VecDeque::new()) };
    static STRIP: RefCell<Option<(StripKey, BackBuffer)>> = const { RefCell::new(None) };
    static BACKDROP: RefCell<Option<(BackdropKey, BackBuffer)>> = const { RefCell::new(None) };
    static WALLPAPER_REV: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn clear() {
    WALLPAPER_REV.with(|r| r.set(r.get().wrapping_add(1)));
    WALLPAPER.with(|w| w.borrow_mut().clear());
    STRIP.with(|s| *s.borrow_mut() = None);
    BACKDROP.with(|b| *b.borrow_mut() = None);
    TINT.with(|t| *t.borrow_mut() = BackBuffer::default());
}

impl Canvas {
    pub(super) fn surface_radius(&self, r: R, rad: i32) -> i32 {
        if rad < 3 {
            return rad;
        }
        match design::shape() {
            themes::Shape::Pill => {
                if r.3 <= 64 {
                    return (r.3.min(r.2) / 2).max(1);
                }
                return rad.max(16).min(r.3.min(r.2) / 2);
            }
            themes::Shape::Sharp => {
                return rad.min(3);
            }
            _ => {}
        }
        if rad < 5 || r.2 <= 25 || r.3 < 22 || (r.2 == r.3 && rad * 2 >= r.2) {
            return rad;
        }
        let chosen = design::radius();
        if chosen != 0 {
            return (rad + i32::from(chosen) - 12).clamp(1, r.3.min(r.2) / 2);
        }
        design::style().map_or(rad, |s| {
            (rad + i32::from(s.radius) - 12).clamp(0, r.3.min(r.2) / 2)
        })
    }

    // Translucency is confined to the browser's own backbuffer. Never sample
    // the desktop or the contents of any web page.
    pub(super) unsafe fn lens(&self, r: R, col: u32, opacity: u8, radius: i32, focused: bool) {
        let radius = self.p(self.surface_radius(r, radius) * 2);
        let r = self.rect(r);
        let rim = if focused {
            self.accent
        } else {
            mix(col, self.accent, 0.48)
        };
        if self.glass_layer(r, col, opacity, radius / 2, rim) {
            return;
        }
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
        if region.is_null() {
            return;
        }
        let saved = SaveDC(self.dc);
        ExtSelectClipRgn(self.dc, region, RGN_AND);
        self.tint(r, col, opacity);
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(self.dc, rgb(rim));
        FrameRgn(self.dc, region, brush, 1, 1);
        RestoreDC(self.dc, saved);
        DeleteObject(region);
    }
    pub(super) unsafe fn tint(&self, r: RECT, col: u32, opacity: u8) {
        if let Some((dc, _)) = TINT.with(|buffer| buffer.borrow_mut().ensure(self.dc, 1, 1)) {
            SetPixelV(dc, 0, 0, rgb(col));
            GdiAlphaBlend(
                self.dc,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                dc,
                0,
                0,
                1,
                1,
                BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: opacity,
                    AlphaFormat: 0,
                },
            );
        }
    }

    pub(super) fn glass_strip(&self, w: i32, h: i32, full: bool) {
        // Cache the 1px-wide vertical gradient and stretch horizontally across the frame.
        let n = if full { 44 } else { 12 };
        let height = if full { h + 2 } else { 76 };
        let target_w = self.p(w + 2);
        let target_h = self.p(height);
        if target_w < 1 || target_h < 1 {
            return;
        }
        let key = StripKey {
            base: self.base,
            accent: self.accent,
            height: target_h,
            bands: n,
        };
        let drawn = STRIP.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.as_ref().is_none_or(|(k, _)| k != &key) {
                let mut buffer = BackBuffer::default();
                let Some((dc, _)) = (unsafe { buffer.ensure(self.dc, 1, target_h) }) else {
                    return false;
                };
                unsafe {
                    let brush = GetStockObject(DC_BRUSH);
                    for i in 0..n {
                        let t = i as f32 / n as f32;
                        let col = mix(self.base, self.accent, 0.032 + 0.088 * (1. - t) * (1. - t));
                        SetDCBrushColor(dc, rgb(col));
                        let r = RECT {
                            left: 0,
                            top: i * target_h / n,
                            right: 1,
                            bottom: ((i + 1) * target_h / n + 1).min(target_h),
                        };
                        FillRect(dc, &r, brush);
                    }
                }
                *slot = Some((key, buffer));
            }
            if let Some((_, buffer)) = slot.as_ref() {
                unsafe {
                    SetStretchBltMode(self.dc, COLORONCOLOR);
                    StretchBlt(
                        self.dc,
                        0,
                        0,
                        target_w,
                        target_h,
                        buffer.dc,
                        0,
                        0,
                        1,
                        target_h,
                        SRCCOPY,
                    ) != 0
                }
            } else {
                false
            }
        });
        if drawn {
            return;
        }
        for i in 0..n {
            let t = i as f32 / n as f32;
            let col = mix(self.base, self.accent, 0.032 + 0.088 * (1. - t) * (1. - t));
            self.fill(
                R(
                    0,
                    i * height / n,
                    w + 2,
                    (i + 1) * height / n - i * height / n + 1,
                ),
                0,
                col,
            );
        }
    }

    pub(super) unsafe fn wallpaper(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        dirty: RECT,
        scene: &[u32],
        cyber: bool,
        parallax: (i32, i32),
    ) {
        let bl = dirty.left.max(x);
        let bt = dirty.top.max(y);
        let br = dirty.right.min(x + width);
        let bb = dirty.bottom.min(y + height);
        if br <= bl || bb <= bt || width < 1 || height < 1 || scene.len() != landscape::W * landscape::H {
            return;
        }
        let pad = self.p(12).max(0);
        let pw = width + pad * 2;
        let ph = height + pad * 2;
        let dx = self.p(parallax.0).clamp(-pad, pad);
        let dy = self.p(parallax.1).clamp(-pad, pad);
        let (sx, sy, cw, ch) = crop(pw, ph, cyber);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: landscape::W as i32,
            biHeight: -(landscape::H as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let key = WallpaperKey {
            ptr: scene.as_ptr() as usize,
            len: scene.len(),
            head: scene[0],
            mid: scene[scene.len() / 2],
            tail: scene[scene.len() - 1],
            width: pw,
            height: ph,
            cyber,
            rev: WALLPAPER_REV.with(Cell::get),
        };
        let blitted = WALLPAPER.with(|cache| {
            let mut cache = cache.borrow_mut();
            let idx = if let Some(i) = cache.iter().position(|(k, _)| k == &key) {
                i
            } else {
                let mut buffer = BackBuffer::default();
                let Some((dst, _)) = buffer.ensure(self.dc, pw, ph) else {
                    return false;
                };
                SetStretchBltMode(dst, HALFTONE as i32);
                SetBrushOrgEx(dst, 0, 0, null_mut());
                if StretchDIBits(
                    dst,
                    0,
                    0,
                    pw,
                    ph,
                    sx,
                    sy,
                    cw,
                    ch,
                    scene.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                ) == 0
                {
                    return false;
                }
                cache.push_front((key, buffer));
                cache.truncate(2);
                0
            };
            BitBlt(
                self.dc,
                bl,
                bt,
                br - bl,
                bb - bt,
                cache[idx].1.dc,
                bl - x + pad + dx,
                bt - y + pad + dy,
                SRCCOPY,
            ) != 0
        });
        if !blitted {
            SetStretchBltMode(self.dc, COLORONCOLOR);
            StretchDIBits(
                self.dc,
                x,
                y,
                width,
                height,
                sx,
                sy,
                cw,
                ch,
                scene.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }

    pub(super) unsafe fn studio_backdrop(
        &self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        dirty: RECT,
        field: u32,
        backdrop: themes::Backdrop,
        glow: u8,
    ) {
        const BW: i32 = 320;
        const BH: i32 = 180;
        let kind = match backdrop {
            themes::Backdrop::Solid => return,
            themes::Backdrop::Aurora => 1,
            themes::Backdrop::Mesh => 2,
        };
        let key = BackdropKey {
            base: self.base,
            field,
            accent: self.accent,
            kind,
            glow,
        };
        let drawn = BACKDROP.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.as_ref().is_none_or(|(k, _)| k != &key) {
                let mut buffer = BackBuffer::default();
                let Some((dst, _)) = buffer.ensure(self.dc, BW, BH) else {
                    return false;
                };
                let (ar, ag, ab) = (
                    (self.accent >> 16) & 255,
                    (self.accent >> 8) & 255,
                    self.accent & 255,
                );
                let companion = (((ab * 3 + ar) / 4) << 16)
                    | (((ag * 2 + ab) / 3) << 8)
                    | ((ar * 3 + ag) / 4);
                let light = self.ink < self.base;
                let g = (glow as f32 / 100.).clamp(0.05, 1.0);
                let strength = if light { 0.58 } else { 1.0 };
                let mut pixels = vec![0u32; (BW * BH) as usize];
                for py in 0..BH {
                    let v = py as f32 / (BH - 1) as f32;
                    for px in 0..BW {
                        let u = px as f32 / (BW - 1) as f32;
                        let col = if kind == 1 {
                            let wave = 0.27 + 0.14 * (u * 4.2).sin();
                            let dw = ((v - wave) * 2.3).abs();
                            let band = (1.0 - dw).max(0.0).powi(2);
                            let drift = (v * 0.55) * (0.35 + 0.65 * u);
                            let c1 = mix(self.base, self.accent, band * (0.16 + 0.22 * g) * strength);
                            mix(c1, companion, drift * (0.10 + 0.14 * g) * strength)
                        } else {
                            let d1 = ((u - 0.12).powi(2) + (v - 0.18).powi(2) * 1.35).sqrt();
                            let w1 = (1.0 - d1 * 1.12).max(0.0).powi(2);
                            let d2 = ((u - 0.88).powi(2) + (v - 0.82).powi(2) * 1.35).sqrt();
                            let w2 = (1.0 - d2 * 1.12).max(0.0).powi(2);
                            let d3 = ((u - 0.50).powi(2) * 0.85 + (v - 0.36).powi(2) * 1.75).sqrt();
                            let w3 = (1.0 - d3 * 1.5).max(0.0).powi(2);
                            let c1 = mix(self.base, self.accent, w1 * (0.24 + 0.24 * g) * strength);
                            let c2 = mix(c1, companion, w2 * (0.20 + 0.20 * g) * strength);
                            mix(c2, mix(field, self.accent, 0.36), w3 * (0.14 + 0.12 * g) * strength)
                        };
                        pixels[(py * BW + px) as usize] = 0xff000000 | col;
                    }
                }
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: BW,
                    biHeight: -BH,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                };
                SetDIBits(
                    dst,
                    buffer.bmp,
                    0,
                    BH as u32,
                    pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                );
                *slot = Some((key, buffer));
            }
            if let Some((_, buffer)) = slot.as_ref() {
                let saved = SaveDC(self.dc);
                IntersectClipRect(self.dc, dirty.left, dirty.top, dirty.right, dirty.bottom);
                SetStretchBltMode(self.dc, HALFTONE as i32);
                SetBrushOrgEx(self.dc, 0, 0, null_mut());
                let ok = StretchBlt(
                    self.dc,
                    x,
                    y,
                    width,
                    height,
                    buffer.dc,
                    0,
                    0,
                    BW,
                    BH,
                    SRCCOPY,
                ) != 0;
                RestoreDC(self.dc, saved);
                ok
            } else {
                false
            }
        });
        if !drawn {
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.dc, rgb(self.base));
            FillRect(self.dc, &dirty, brush);
        }
    }
}

pub(super) fn crop(width: i32, height: i32, cyber: bool) -> (i32, i32, i32, i32) {
    let (w, h) = (landscape::W as i32, landscape::H as i32);
    let ratio = width.max(1) as f32 / height.max(1) as f32;
    let sw = (ratio * h as f32).round().clamp(1., w as f32) as i32;
    let sh = (w as f32 / ratio).round().clamp(1., h as f32) as i32;
    (
        if cyber {
            (w - sw) * 3 / 5
        } else {
            (w - sw) / 2
        },
        (h - sh) / 2,
        sw,
        sh,
    )
}

#[test]
fn static_artwork_keeps_original_aspect() {
    assert_eq!(crop(1280, 720, false), (0, 0, 1920, 1080));
    assert_eq!(crop(1080, 1080, false), (420, 0, 1080, 1080));
    assert_eq!(crop(1920, 960, false), (0, 60, 1920, 960));
}
