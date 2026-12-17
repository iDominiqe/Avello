//! A deterministic, cached landscape. Colours here are packed RGB for a top-down DIB.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0., 1.) * 256.) as u32;
    let channel = |s: u32| ((((a >> s) & 255) * (256 - t) + ((b >> s) & 255) * t) >> 8) << s;
    channel(16) | channel(8) | channel(0)
}
fn rand(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 16777216.
}
pub const W: usize = 1920;
pub const H: usize = 1080;
pub fn scene() -> Vec<u32> {
    let mut pixels = vec![0; W * H];
    let mut seed = 150;
    let horizon = 778;
    for y in 0..horizon {
        let v = y as f32 / horizon as f32;
        let sky = if v < 0.54 {
            mix(0x101735, 0x545989, v / 0.54)
        } else {
            mix(0x545989, 0xf9a59e, ((v - 0.54) / 0.46).powf(1.25))
        };
        for x in 0..W {
            let dx = x as f32 - 1425.;
            let dy = y as f32 - 665.;
            let d = (dx * dx + dy * dy).sqrt();
            let mut c = mix(sky, 0xffbb79, 0.83 * (1. - d / 668.).max(0.).powi(2));
            c = mix(c, 0xffe8b8, 60. - d);
            pixels[y * W + x] = mix(c, 0xffffff, rand(&mut seed) * 0.014);
        }
    }
    for _ in 0..550 {
        let x = (rand(&mut seed) * 1918.) as usize + 1;
        let y = (rand(&mut seed) * 500.) as usize + 1;
        let i = y * W + x;
        let light = rand(&mut seed) * 0.95;
        pixels[i] = mix(pixels[i], 0xffffff, light);
        if light > 0.81 {
            for k in [i - 1, i + 1, i - W, i + W] {
                pixels[k] = mix(pixels[k], 0xffffff, 0.26)
            }
        }
    }
    // Fractal ridgelines, with a narrow pass above the lake.
    for (layer, (color, fog)) in [
        (0xa27691, 0xe5a598),
        (0x735f89, 0xb18399),
        (0x423f69, 0x796891),
        (0x222c50, 0x424568),
        (0x101e36, 0x243657),
    ]
    .into_iter()
    .enumerate()
    {
        let mut line = vec![0f32; W];
        for step in [256, 128, 64, 32, 16, 8, 4, 2, 1] {
            let mut a = rand(&mut seed);
            for part in line.chunks_mut(step) {
                let b = rand(&mut seed);
                for (k, z) in part.iter_mut().enumerate() {
                    *z += (a + (b - a) * k as f32 / step as f32 - 0.5)
                        * (step as f32).powf(0.78)
                        * 1.7;
                }
                a = b;
            }
        }
        for (x, n) in line.into_iter().enumerate() {
            let t = x as f32 / W as f32;
            let side = ((t - 0.57).abs() * 1.85).powf(1.7);
            let slope = (1. - t) * 0.18;
            let y0 = (651. + layer as f32 * 44. - side * (307. - layer as f32 * 21.)
                + n * (1.1 - layer as f32 * 0.1)
                - slope * 110.) as usize;
            for y in y0..horizon {
                let amount = (y - y0) as f32 / (horizon - y0) as f32;
                pixels[y * W + x] = mix(color, fog, amount * amount * 0.8);
            }
            if layer >= 3 && y0 < horizon && rand(&mut seed) < 0.44 {
                let ht = (rand(&mut seed) * if layer == 4 { 42. } else { 16. }) as usize;
                pine(&mut pixels, x, y0, ht, color, &mut seed);
            }
        }
    }
    for y in horizon..H {
        let v = (y - horizon) as f32 / (H - horizon) as f32;
        let shimmer = rand(&mut seed);
        for x in 0..W {
            let warp = (shimmer - 0.5 + rand(&mut seed) * 0.28) * v * 90.;
            let sx = (x as f32 + warp).clamp(0., 1919.) as usize;
            let sy = (horizon as f32 - 1. - v * 305. + warp * 0.32).min(777.) as usize;
            let c = mix(pixels[sy * W + sx], 0x16223f, 0.32 + v * 0.56);
            pixels[y * W + x] = mix(
                c,
                0xf8b296,
                ((1. - ((sx as f32 - 1425.) / 125.).abs()).max(0.)) * shimmer * 0.42,
            );
        }
    }
    for x in 0..W {
        let edge = 1. - (x.min(W - 1 - x) as f32 / 680.).min(1.);
        let y = (1100. - edge * edge * 268.) as usize;
        for k in y..H {
            pixels[k * W + x] = 0x0b1526
        }
        if x % 6 == 0 && edge > 0.1 {
            let h = ((rand(&mut seed) * 268. + 44.) * edge) as usize;
            pine(&mut pixels, x, y, h, 0x0b1526, &mut seed);
        }
    }
    pixels
}
fn pine(buf: &mut [u32], x: usize, y: usize, h: usize, c: u32, seed: &mut u32) {
    for j in 0..h {
        let yy = y.saturating_sub(h) + j;
        if yy >= H {
            break;
        }
        let r = (j as f32 * (0.06 + rand(seed) * 0.10)) as usize;
        buf[yy * W + x.saturating_sub(r)..yy * W + (x + r + 1).min(W)].fill(c);
    }
}
pub const WALLPAPERS: usize = 5;
#[allow(dead_code)]
pub const WALLPAPER_NAMES: [&str; WALLPAPERS] =
    ["Сумерки", "Лагуна", "Янтарь", "Аврора", "Полночь"];

fn night_scene(aurora: bool) -> Vec<u32> {
    let mut pixels = vec![0; W * H];
    let mut seed = if aurora { 271 } else { 409 };
    let horizon = 778;
    let (sky_top, sky_bot, lake_tint) = if aurora {
        (0x071024, 0x102840, 0x0a1a2e)
    } else {
        (0x080c1c, 0x1a2448, 0x0b1228)
    };
    for y in 0..horizon {
        let v = y as f32 / horizon as f32;
        let base_sky = mix(sky_top, sky_bot, v.powf(1.15));
        for x in 0..W {
            let mut c = base_sky;
            if aurora {
                let fx = x as f32 / W as f32;
                let fy = y as f32 / horizon as f32;
                let wave1 = 0.34 + 0.09 * (fx * 5.2 + 0.4).sin() + 0.04 * (fx * 11.7).cos();
                let band1 = (1. - ((fy - wave1).abs() / 0.22)).max(0.).powi(2);
                let wave2 = 0.46 + 0.08 * (fx * 4.1 + 2.1).cos() + 0.03 * (fx * 9.3).sin();
                let band2 = (1. - ((fy - wave2).abs() / 0.19)).max(0.).powi(2);
                let curtain = 0.65 + 0.35 * (fx * 28. + fy * 3.).sin();
                c = mix(c, 0x38e8b0, band1 * curtain * 0.68);
                c = mix(c, 0x9a6cff, band2 * curtain * 0.56);
            } else {
                let dx = x as f32 - 1440.;
                let dy = y as f32 - 230.;
                let d = (dx * dx + dy * dy).sqrt();
                c = mix(c, 0x8ea6e8, 0.42 * (1. - d / 520.).max(0.).powi(2));
                if d < 46. {
                    c = mix(c, 0xf2f6ff, ((46. - d) / 10.).clamp(0., 1.));
                }
            }
            pixels[y * W + x] = mix(c, 0xffffff, rand(&mut seed) * 0.01);
        }
    }
    for _ in 0..550 {
        let x = (rand(&mut seed) * 1918.) as usize + 1;
        let y = (rand(&mut seed) * 520.) as usize + 1;
        let i = y * W + x;
        let light = rand(&mut seed) * 0.92;
        pixels[i] = mix(pixels[i], 0xffffff, light);
        if light > 0.8 {
            for k in [i - 1, i + 1, i - W, i + W] {
                pixels[k] = mix(pixels[k], 0xffffff, 0.24);
            }
        }
    }
    let ridges = if aurora {
        [
            (0x1f3652, 0x2c5670),
            (0x182b44, 0x24455d),
            (0x122238, 0x1b344a),
            (0x0c182a, 0x132638),
            (0x07101e, 0x0b1a29),
        ]
    } else {
        [
            (0x283258, 0x3b4875),
            (0x1e2748, 0x2d3a62),
            (0x161e39, 0x222d50),
            (0x0f162b, 0x17213c),
            (0x080d1c, 0x0e162a),
        ]
    };
    for (layer, (color, fog)) in ridges.into_iter().enumerate() {
        let mut line = vec![0f32; W];
        for step in [256, 128, 64, 32, 16, 8, 4, 2, 1] {
            let mut a = rand(&mut seed);
            for part in line.chunks_mut(step) {
                let b = rand(&mut seed);
                for (k, z) in part.iter_mut().enumerate() {
                    *z += (a + (b - a) * k as f32 / step as f32 - 0.5)
                        * (step as f32).powf(0.78)
                        * 1.7;
                }
                a = b;
            }
        }
        for (x, n) in line.into_iter().enumerate() {
            let t = x as f32 / W as f32;
            let side = ((t - 0.57).abs() * 1.85).powf(1.7);
            let slope = (1. - t) * 0.18;
            let y0 = (651. + layer as f32 * 44. - side * (307. - layer as f32 * 21.)
                + n * (1.1 - layer as f32 * 0.1)
                - slope * 110.) as usize;
            for y in y0..horizon {
                let amount = (y - y0) as f32 / (horizon - y0) as f32;
                pixels[y * W + x] = mix(color, fog, amount * amount * 0.78);
            }
            if layer >= 3 && y0 < horizon && rand(&mut seed) < 0.44 {
                let ht = (rand(&mut seed) * if layer == 4 { 42. } else { 16. }) as usize;
                pine(&mut pixels, x, y0, ht, color, &mut seed);
            }
        }
    }
    for y in horizon..H {
        let v = (y - horizon) as f32 / (H - horizon) as f32;
        let shimmer = rand(&mut seed);
        for x in 0..W {
            let warp = (shimmer - 0.5 + rand(&mut seed) * 0.28) * v * 86.;
            let sx = (x as f32 + warp).clamp(0., 1919.) as usize;
            let sy = (horizon as f32 - 1. - v * 320. + warp * 0.32).min(777.) as usize;
            let mut c = mix(pixels[sy * W + sx], lake_tint, 0.30 + v * 0.54);
            if !aurora {
                c = mix(
                    c,
                    0xdbe6ff,
                    ((1. - ((sx as f32 - 1440.) / 110.).abs()).max(0.)) * shimmer * 0.42,
                );
            }
            pixels[y * W + x] = c;
        }
    }
    for x in 0..W {
        let edge = 1. - (x.min(W - 1 - x) as f32 / 680.).min(1.);
        let y = (1100. - edge * edge * 268.) as usize;
        for k in y..H {
            pixels[k * W + x] = 0x060b16;
        }
        if x % 6 == 0 && edge > 0.1 {
            let h = ((rand(&mut seed) * 268. + 44.) * edge) as usize;
            pine(&mut pixels, x, y, h, 0x060b16, &mut seed);
        }
    }
    pixels
}

pub fn wallpaper(index: usize) -> Vec<u32> {
    let idx = index % WALLPAPERS;
    if idx == 3 {
        return night_scene(true);
    }
    if idx == 4 {
        return night_scene(false);
    }
    let mut pixels = scene();
    if idx == 0 {
        return pixels;
    }
    for c in &mut pixels {
        let r = *c >> 16;
        let g = (*c >> 8) & 255;
        let b = *c & 255;
        let (r, g, b) = if idx == 1 {
            ((r * 3 + g) / 4, (g * 2 + b) / 3, (b * 2 + g) / 3)
        } else {
            ((r * 3 + b) / 4, (g * 3 + r) / 4, (b + r) / 2)
        };
        *c = r << 16 | g << 8 | b;
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_wallpapers_valid() {
        let base = wallpaper(0);
        for idx in 0..WALLPAPERS {
            let wp = wallpaper(idx);
            assert_eq!(wp.len(), W * H);
            if idx >= 3 {
                assert_ne!(wp, base);
            }
        }
    }
}
