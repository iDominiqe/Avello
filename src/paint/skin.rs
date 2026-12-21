use super::*;
thread_local! {static TINT:RefCell<BackBuffer>=RefCell::new(BackBuffer::default());}

impl Canvas {
    pub(super) fn surface_radius(&self, r: R, rad: i32) -> i32 {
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
        // Soft tinted chrome and settings gradient. Paint the same bands on
        // partial invalidations so animated toolbar redraws don't flash.
        let n = if full { 44 } else { 12 };
        let height = if full { h + 2 } else { 76 };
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
