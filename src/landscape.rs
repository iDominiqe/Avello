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
pub fn wallpaper(index: usize) -> Vec<u32> {
    let mut pixels = scene();
    if index == 0 {
        return pixels;
    }
    for c in &mut pixels {
        let r = *c >> 16;
        let g = (*c >> 8) & 255;
        let b = *c & 255;
        let (r, g, b) = if index == 1 {
            ((r * 3 + g) / 4, (g * 2 + b) / 3, (b * 2 + g) / 3)
        } else {
            ((r * 3 + b) / 4, (g * 3 + r) / 4, (b + r) / 2)
        };
        *c = r << 16 | g << 8 | b;
    }
    pixels
}
