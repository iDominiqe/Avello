use super::*;
thread_local! {static TINT:RefCell<BackBuffer>=RefCell::new(BackBuffer::default());}

impl Canvas {
    pub(super) fn surface_radius(&self, r: R, rad: i32) -> i32 {
        if rad < 5 || r.2 <= 25 || r.3 < 22 {
            return rad;
        }
        design::style().map_or(rad, |s| {
            (rad + i32::from(s.radius) - 10).clamp(0, r.3.min(r.2) / 2)
        })
    }

    // Translucency is confined to the browser's own backbuffer. Never sample
    // the desktop or the contents of any web page.
    pub(super) unsafe fn lens(&self, r: R, col: u32, opacity: u8, radius: i32) {
        let radius = self.p(self.surface_radius(r, radius) * 2);
        let r = self.rect(r);
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
        if region.is_null() {
            return;
        }
        let saved = SaveDC(self.dc);
        ExtSelectClipRgn(self.dc, region, RGN_AND);
        self.tint(r, col, opacity);
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(self.dc, rgb(mix(col, 0xffffff, 0.28)));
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

pub(super) fn crop(
    w: i32,
    h: i32,
    width: i32,
    height: i32,
    depth: i32,
    offset: (f32, f32),
    cyber: bool,
) -> (i32, i32, i32, i32) {
    let ratio = (width.max(1) as f32) / (height.max(1) as f32);
    let zoom = 1. + (depth as f32 * 2.4) / w.min(h) as f32;
    let sw = ((ratio * h as f32).min(w as f32) / zoom)
        .round()
        .clamp(1., w as f32) as i32;
    let sh = ((w as f32 / ratio).min(h as f32) / zoom)
        .round()
        .clamp(1., h as f32) as i32;
    let x = if cyber {
        (w - sw) * 3 / 5
    } else {
        (w - sw) / 2
    };
    let y = (h - sh) / 2;
    (
        (x + offset.0.round() as i32).clamp(0, w - sw),
        (y + offset.1.round() as i32).clamp(0, h - sh),
        sw,
        sh,
    )
}
#[test]
fn parallax_stays_within_image() {
    for (w, h) in [(1, 1), (320, 880), (1920, 1080), (3400, 880)] {
        for d in [-24., 0., 24.] {
            let (x, y, a, b) = crop(1920, 1080, w, h, 24, (d, -d), true);
            assert!(x >= 0 && y >= 0 && a > 0 && b > 0 && x + a <= 1920 && y + b <= 1080);
        }
    }
}
