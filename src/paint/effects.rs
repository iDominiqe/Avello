//! Procedural premultiplied-BGRA ambient particle sprites, cursor spotlight,
//! and deterministic frame positioning for Living Themes.
use super::*;

const COUNT: usize = 34;
const SPOT_W: i32 = 120;
const SPOT_H: i32 = 34;

#[derive(PartialEq, Eq)]
struct SpriteKey {
    effect: themes::Effect,
    accent: u32,
}

#[derive(PartialEq, Eq)]
struct SpotKey {
    accent: u32,
}

thread_local! {
    static SPRITES: RefCell<Option<(SpriteKey, BackBuffer, i32, i32)>> = const { RefCell::new(None) };
    static SPOTLIGHT: RefCell<Option<(SpotKey, BackBuffer)>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    SPRITES.with(|s| *s.borrow_mut() = None);
    SPOTLIGHT.with(|s| *s.borrow_mut() = None);
}

#[inline]
fn premul_bgra(rgb: u32, alpha: f32) -> u32 {
    let a = (alpha.clamp(0., 1.) * 255.).round() as u32;
    let r = ((((rgb >> 16) & 255) * a + 127) / 255).min(a);
    let g = ((((rgb >> 8) & 255) * a + 127) / 255).min(a);
    let b = (((rgb & 255) * a + 127) / 255).min(a);
    (a << 24) | (r << 16) | (g << 8) | b
}

fn sprite_spec(effect: themes::Effect) -> Option<(i32, i32)> {
    match effect {
        themes::Effect::None => None,
        themes::Effect::Sakura => Some((24, 24)),
        themes::Effect::Rain => Some((12, 34)),
        themes::Effect::Fireflies => Some((22, 22)),
        themes::Effect::Snow => Some((16, 16)),
        themes::Effect::Sparks => Some((14, 18)),
    }
}

fn generate_sprite(effect: themes::Effect, accent: u32) -> Option<(i32, i32, Vec<u32>)> {
    let (w, h) = sprite_spec(effect)?;
    let mut px = vec![0u32; (w * h) as usize];
    let cx = (w - 1) as f32 * 0.5;
    let cy = (h - 1) as f32 * 0.5;
    match effect {
        themes::Effect::None => return None,
        themes::Effect::Sakura => {
            let core = mix(0xffd7ea, accent, 0.25);
            let tip = mix(0xff6fb5, accent, 0.35);
            for y in 0..h {
                for x in 0..w {
                    // Rotated petal coordinate space
                    let dx = (x as f32 - cx) / (w as f32 * 0.42);
                    let dy = (y as f32 - cy) / (h as f32 * 0.42);
                    let u = dx * 0.78 - dy * 0.62;
                    let v = dx * 0.62 + dy * 0.78;
                    // Tear/petal width tapers at base (v < 0) and has gentle notch at tip (v > 0.4)
                    let width = (1. - v * v).max(0.).sqrt() * (0.58 + 0.14 * v);
                    let notch = if v > 0.42 {
                        (1. - (u.abs() / 0.26).min(1.)) * 0.24
                    } else {
                        0.
                    };
                    let d = (u.abs() - width.max(0.)).max(v - (0.92 - notch)).max(-v - 0.90);
                    if d < 0.14 {
                        let edge = (1. - (d + 0.04) / 0.18).clamp(0., 1.);
                        let shade = ((v + 1.) * 0.5).clamp(0., 1.);
                        let col = mix(tip, core, shade * 0.65);
                        px[(y * w + x) as usize] = premul_bgra(col, edge * 0.92);
                    }
                }
            }
        }
        themes::Effect::Rain => {
            let head = mix(accent, 0xeef6ff, 0.55);
            for y in 0..h {
                let fy = y as f32 / (h - 1) as f32; // 0 top (tail) -> 1 bottom (head)
                let line_x = 1.5 + fy * (w as f32 - 3.5);
                let tail_a = fy.powf(1.45);
                for x in 0..w {
                    let dist = (x as f32 - line_x).abs();
                    if dist < 1.65 {
                        let core = (1. - dist / 1.65).clamp(0., 1.);
                        let col = mix(accent, head, core * fy);
                        let a = core * tail_a * (if fy > 0.9 { 0.85 } else { 0.62 });
                        px[(y * w + x) as usize] = premul_bgra(col, a);
                    }
                }
            }
        }
        themes::Effect::Fireflies => {
            let center = mix(0xfffbe6, accent, 0.22);
            for y in 0..h {
                for x in 0..w {
                    let dx = (x as f32 - cx) / cx.max(1.);
                    let dy = (y as f32 - cy) / cy.max(1.);
                    let r = (dx * dx + dy * dy).sqrt();
                    if r < 1. {
                        let halo = (1. - r).powf(2.4);
                        let core = (1. - (r / 0.34).min(1.)).powf(1.5);
                        let col = mix(accent, center, core);
                        let a = (halo * 0.52 + core * 0.58).clamp(0., 0.95);
                        px[(y * w + x) as usize] = premul_bgra(col, a);
                    }
                }
            }
        }
        themes::Effect::Snow => {
            let snow = mix(0xf6f9ff, accent, 0.08);
            for y in 0..h {
                for x in 0..w {
                    let dx = (x as f32 - cx) / cx.max(1.);
                    let dy = (y as f32 - cy) / cy.max(1.);
                    let r = (dx * dx + dy * dy).sqrt();
                    if r < 1. {
                        let a = ((1. - r) * 1.45).clamp(0., 1.).powf(1.6) * 0.88;
                        px[(y * w + x) as usize] = premul_bgra(snow, a);
                    }
                }
            }
        }
        themes::Effect::Sparks => {
            let hot = mix(accent, 0xfff0c2, 0.55);
            for y in 0..h {
                let fy = y as f32 / (h - 1) as f32; // 0 top (ember head) -> 1 bottom (trail)
                for x in 0..w {
                    let dx = (x as f32 - cx) / (w as f32 * 0.45);
                    let dy = (y as f32 - h as f32 * 0.34) / (h as f32 * 0.48);
                    let r = (dx * dx + dy * dy).sqrt();
                    let trail = ((1. - fy).clamp(0., 1.)).powf(0.8);
                    if r < 1. {
                        let glow = (1. - r).powf(2.0);
                        let core = (1. - (r / 0.36).min(1.)).powf(1.4);
                        let col = mix(accent, hot, core);
                        let a = (glow * 0.58 * (0.4 + 0.6 * trail) + core * 0.65).clamp(0., 0.96);
                        px[(y * w + x) as usize] = premul_bgra(col, a);
                    }
                }
            }
        }
    }
    Some((w, h, px))
}

fn generate_spotlight(accent: u32) -> Vec<u32> {
    let mut px = vec![0u32; (SPOT_W * SPOT_H) as usize];
    let cx = (SPOT_W - 1) as f32 * 0.5;
    let cy = (SPOT_H - 1) as f32 * 0.35;
    let tint = mix(accent, 0xffffff, 0.25);
    for y in 0..SPOT_H {
        let dy = (y as f32 - cy) / (SPOT_H as f32 * 0.72);
        for x in 0..SPOT_W {
            let dx = (x as f32 - cx) / (SPOT_W as f32 * 0.5);
            let r = (dx * dx + dy * dy).sqrt();
            if r < 1. {
                let a = (1. - r).powf(2.2) * 0.62;
                px[(y * SPOT_W + x) as usize] = premul_bgra(tint, a);
            }
        }
    }
    px
}

unsafe fn upload_bgra(ref_dc: HDC, w: i32, h: i32, pixels: &[u32]) -> Option<BackBuffer> {
    let (layer, _dc, bits) = BackBuffer::menu_surface(w, h)?;
    let _ = ref_dc;
    std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits, (w * h) as usize);
    Some(layer)
}

#[inline]
fn hash01(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(747796405).wrapping_add(2891336453);
    x = ((x >> ((x >> 28).wrapping_add(4))) ^ x).wrapping_mul(277803737);
    x = (x >> 22) ^ x;
    (x as f32) / (u32::MAX as f32)
}

#[inline]
fn wrap_pos(v: f32, span: f32) -> f32 {
    if span <= 1. {
        return 0.;
    }
    let m = v % span;
    if m < 0. { m + span } else { m }
}

pub(crate) struct Particle {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub alpha: u8,
}

pub(crate) fn compute_particle(
    idx: usize,
    effect: themes::Effect,
    w: f32,
    h: f32,
    t: f32,
    cursor_norm: (f32, f32),
) -> Particle {
    let s1 = hash01(idx as u32 * 3 + 1);
    let s2 = hash01(idx as u32 * 3 + 2);
    let s3 = hash01(idx as u32 * 3 + 3);
    let depth = 0.45 + 0.55 * s3;
    let drift_x = -cursor_norm.0 * 18. * depth;
    let drift_y = -cursor_norm.1 * 10. * depth;
    match effect {
        themes::Effect::None => Particle { x: 0., y: 0., scale: 0., alpha: 0 },
        themes::Effect::Sakura => {
            let vy = 22. + 32. * depth;
            let vx = 14. + 18. * s1;
            let sway = (t * (0.9 + s2 * 1.1) + s1 * 6.28).sin() * (16. + 22. * depth);
            let x = wrap_pos(s1 * w + vx * t + sway + drift_x, w);
            let y = wrap_pos(s2 * h + vy * t + drift_y, h);
            let a = (115. + 115. * depth) as u8;
            Particle { x, y, scale: 0.48 + 0.56 * depth, alpha: a }
        }
        themes::Effect::Rain => {
            let vy = 280. + 290. * depth;
            let vx = 72. + 60. * depth;
            let x = wrap_pos(s1 * w + vx * t + drift_x * 0.6, w);
            let y = wrap_pos(s2 * h + vy * t + drift_y * 0.4, h);
            let a = (85. + 125. * depth) as u8;
            Particle { x, y, scale: 0.55 + 0.55 * depth, alpha: a }
        }
        themes::Effect::Fireflies => {
            let wx = (t * (0.32 + s1 * 0.35) + s2 * 6.28).sin() * 28.;
            let wy = (t * (0.26 + s2 * 0.30) + s3 * 6.28).cos() * 22.;
            let x = wrap_pos(s1 * w + wx + t * 5. * (s3 - 0.5) + drift_x, w);
            let y = wrap_pos(s2 * h + wy - t * 6. * depth + drift_y, h);
            let pulse = 0.25 + 0.75 * ((t * (1.2 + s1 * 1.6) + s2 * 6.28).sin() * 0.5 + 0.5);
            let a = (pulse * (100. + 135. * depth)).clamp(0., 235.) as u8;
            Particle { x, y, scale: 0.45 + 0.70 * depth, alpha: a }
        }
        themes::Effect::Snow => {
            let vy = 26. + 38. * depth;
            let sway = (t * (0.6 + s1 * 0.9) + s2 * 6.28).sin() * 14. * depth;
            let x = wrap_pos(s1 * w + sway + drift_x, w);
            let y = wrap_pos(s2 * h + vy * t + drift_y, h);
            let a = (90. + 125. * depth) as u8;
            Particle { x, y, scale: 0.42 + 0.58 * depth, alpha: a }
        }
        themes::Effect::Sparks => {
            let vy = -(42. + 64. * depth);
            let sway = (t * (1.1 + s2 * 1.4) + s1 * 6.28).sin() * 16. * depth;
            let x = wrap_pos(s1 * w + sway + drift_x, w);
            let y = wrap_pos(s2 * h + vy * t + drift_y, h);
            let life = 0.35 + 0.65 * ((t * (1.8 + s3 * 2.0) + s1 * 6.28).sin() * 0.5 + 0.5);
            let a = (life * (120. + 120. * depth)).clamp(0., 240.) as u8;
            Particle { x, y, scale: 0.42 + 0.60 * depth, alpha: a }
        }
    }
}

pub(super) unsafe fn draw_home_effects(
    dc: HDC,
    area: RECT,
    effect: themes::Effect,
    accent: u32,
    t: f32,
    cursor_norm: (f32, f32),
    scale: f32,
) {
    if effect == themes::Effect::None {
        return;
    }
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    if width < 8 || height < 8 {
        return;
    }
    let key = SpriteKey { effect, accent };
    SPRITES.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|(k, _, _, _)| k != &key) {
            let Some((sw, sh, pixels)) = generate_sprite(effect, accent) else {
                *slot = None;
                return;
            };
            let Some(buf) = upload_bgra(dc, sw, sh, &pixels) else {
                *slot = None;
                return;
            };
            *slot = Some((key, buf, sw, sh));
        }
        let Some((_, layer, sw, sh)) = slot.as_ref() else {
            return;
        };
        let fw = width as f32;
        let fh = height as f32;
        let base_s = scale.max(0.5);
        for i in 0..COUNT {
            let p = compute_particle(i, effect, fw, fh, t, cursor_norm);
            if p.alpha < 8 || p.scale <= 0.05 {
                continue;
            }
            let dw = ((*sw as f32) * p.scale * base_s).round().max(2.) as i32;
            let dh = ((*sh as f32) * p.scale * base_s).round().max(2.) as i32;
            let dx = area.left + (p.x - dw as f32 * 0.5).round() as i32;
            let dy = area.top + (p.y - dh as f32 * 0.5).round() as i32;
            if dx + dw <= area.left || dx >= area.right || dy + dh <= area.top || dy >= area.bottom {
                continue;
            }
            GdiAlphaBlend(
                dc,
                dx,
                dy,
                dw,
                dh,
                layer.dc,
                0,
                0,
                *sw,
                *sh,
                BLENDFUNCTION {
                    BlendOp: 0,
                    BlendFlags: 0,
                    SourceConstantAlpha: p.alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                },
            );
        }
    });
}

pub(super) unsafe fn draw_spotlight(
    dc: HDC,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    accent: u32,
    alpha: u8,
) {
    if w_px < 4 || h_px < 4 || alpha == 0 {
        return;
    }
    let key = SpotKey { accent };
    SPOTLIGHT.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_none_or(|(k, _)| k != &key) {
            let pixels = generate_spotlight(accent);
            let Some(buf) = upload_bgra(dc, SPOT_W, SPOT_H, &pixels) else {
                *slot = None;
                return;
            };
            *slot = Some((key, buf));
        }
        let Some((_, layer)) = slot.as_ref() else {
            return;
        };
        GdiAlphaBlend(
            dc,
            x_px,
            y_px,
            w_px,
            h_px,
            layer.dc,
            0,
            0,
            SPOT_W,
            SPOT_H,
            BLENDFUNCTION {
                BlendOp: 0,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprites_are_valid_premultiplied_bgra() {
        for effect in [
            themes::Effect::Sakura,
            themes::Effect::Rain,
            themes::Effect::Fireflies,
            themes::Effect::Snow,
            themes::Effect::Sparks,
        ] {
            let (w, h, px) = generate_sprite(effect, 0xff6fb5).unwrap();
            assert_eq!(px.len(), (w * h) as usize);
            let mut nonzero = 0usize;
            for p in px {
                let a = (p >> 24) & 255;
                let r = (p >> 16) & 255;
                let g = (p >> 8) & 255;
                let b = p & 255;
                assert!(r <= a && g <= a && b <= a, "effect {effect:?} not premultiplied");
                if a > 0 {
                    nonzero += 1;
                }
            }
            assert!(nonzero > 0, "effect {effect:?} sprite should not be empty");
        }
        assert!(generate_sprite(themes::Effect::None, 0xff6fb5).is_none());
        let spot = generate_spotlight(0x2ee6d6);
        assert_eq!(spot.len(), (SPOT_W * SPOT_H) as usize);
        for p in spot {
            let a = (p >> 24) & 255;
            assert!(((p >> 16) & 255) <= a && ((p >> 8) & 255) <= a && (p & 255) <= a);
        }
    }

    #[test]
    fn particles_stay_in_bounds() {
        for effect in [
            themes::Effect::Sakura,
            themes::Effect::Rain,
            themes::Effect::Fireflies,
            themes::Effect::Snow,
            themes::Effect::Sparks,
        ] {
            for t in [0.0f32, 0.75, 4.2, 120.5] {
                for i in 0..COUNT {
                    let p = compute_particle(i, effect, 1280., 720., t, (0.5, -0.5));
                    assert!(p.x >= 0. && p.x < 1280., "{effect:?} x={}", p.x);
                    assert!(p.y >= 0. && p.y < 720., "{effect:?} y={}", p.y);
                    assert!(p.scale > 0.);
                }
            }
        }
    }
}
