//! Deterministic procedural wallpapers (packed RGB for top-down DIB).
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0., 1.) * 256.) as u32;
    let channel = |s: u32| ((((a >> s) & 255) * (256 - t) + ((b >> s) & 255) * t) >> 8) << s;
    channel(16) | channel(8) | channel(0)
}
fn rand(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 16777216.
}
fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374761393)
        ^ (iy as u32).wrapping_mul(668265263)
        ^ seed.wrapping_mul(1442695041);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffffff) as f32 / 16777216.
}
fn smooth_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let u = fx * fx * (3. - 2. * fx);
    let v = fy * fy * (3. - 2. * fy);
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    (a + (b - a) * u) + ((c - a) + (a - b - c + d) * u) * v
}
pub const W: usize = 1920;
pub const H: usize = 1080;
pub const WALLPAPERS: usize = 5;
#[allow(dead_code)]
pub const WALLPAPER_NAMES: [&str; WALLPAPERS] =
    ["Сумерки", "Лагуна", "Янтарь", "Аврора", "Полночь"];

fn stars(pixels: &mut [u32], seed: &mut u32, count: usize, max_y: usize, bright_prob: f32) {
    for _ in 0..count {
        let x = (rand(seed) * (W - 4) as f32) as usize + 2;
        let y = (rand(seed) * max_y.min(H - 4) as f32) as usize + 2;
        let i = y * W + x;
        let light = rand(seed) * 0.92;
        pixels[i] = mix(pixels[i], 0xffffff, light);
        if light > bright_prob {
            for k in [i - 1, i + 1, i - W, i + W] {
                pixels[k] = mix(pixels[k], 0xdce8ff, 0.28);
            }
            if light > 0.90 && x > 3 && x + 3 < W && y > 3 && y + 3 < H {
                for k in [i - 2, i + 2, i - 2 * W, i + 2 * W] {
                    pixels[k] = mix(pixels[k], 0xdce8ff, 0.14);
                }
            }
        }
    }
}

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
    stars(&mut pixels, &mut seed, 550, 500, 0.81);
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

/// 1 · «Лагуна»: tropical ocean horizon, glowing coastal clouds, and sun track on water.
fn lagoon_scene() -> Vec<u32> {
    let mut pixels = vec![0; W * H];
    let mut seed = 881u32;
    let horizon = 656usize;
    let sun_x = 1360.0f32;
    let sun_y = 568.0f32;

    for y in 0..horizon {
        let v = y as f32 / horizon as f32;
        let sky = if v < 0.58 {
            mix(0x0b2c47, 0x166d86, v / 0.58)
        } else {
            let t = (v - 0.58) / 0.42;
            mix(0x166d86, 0x62cfc2, t * t * 0.85 + t * 0.15)
        };
        let dy = y as f32 - sun_y;
        let cloud_env = ((v - 0.18).max(0.) * (1. - v) * 4.2).min(1.);
        for x in 0..W {
            let dx = x as f32 - sun_x;
            let dist = (dx * dx + dy * dy).sqrt();
            let halo = (1. - dist / 620.).max(0.);
            let mut c = mix(sky, 0xffc79e, halo * halo * 0.72);
            if dist < 54. {
                c = mix(c, 0xfff3db, ((54. - dist) / 14.).clamp(0., 1.));
            }
            if cloud_env > 0.02 {
                let n1 = smooth_noise(x as f32 * 0.0045, y as f32 * 0.014, 17);
                let n2 = smooth_noise(x as f32 * 0.011, y as f32 * 0.032, 31);
                let cloud = (n1 * 0.65 + n2 * 0.35) * cloud_env;
                if cloud > 0.36 {
                    let dens = ((cloud - 0.36) / 0.32).clamp(0., 1.);
                    let rim = mix(0x88e4dc, 0xffdcb8, halo);
                    c = mix(c, rim, dens * 0.48);
                }
            }
            pixels[y * W + x] = c;
        }
    }

    // Soft coastal headlands along far horizon edges.
    for x in 0..W {
        let fx = x as f32 / W as f32;
        let left_cape = ((0.36 - fx).max(0.) / 0.36).powi(2) * 74.;
        let right_cape = ((fx - 0.72).max(0.) / 0.28).powi(2) * 52.;
        let ripple = smooth_noise(fx * 14., 2.5, 91) * 18.;
        let h_cape = (left_cape + right_cape + ripple * (left_cape + right_cape > 4.) as i32 as f32) as usize;
        if h_cape > 2 {
            let y0 = horizon.saturating_sub(h_cape);
            for y in y0..horizon {
                let f = (y - y0) as f32 / h_cape as f32;
                pixels[y * W + x] = mix(0x164a5b, 0x398c96, f * 0.65);
            }
        }
    }

    // Wide ocean with sun reflection path and wave bands.
    for y in horizon..H {
        let v = (y - horizon) as f32 / (H - horizon) as f32;
        let wave_row = ((v * 52.).sin() * 0.5 + 0.5) * 0.24;
        let water_base = mix(0x16788a, 0x062333, v.powf(0.72));
        let track_half = 44. + v * 210.;
        let shimmer = rand(&mut seed);
        for x in 0..W {
            let n = smooth_noise(x as f32 * (0.018 - v * 0.009), v * 46., 55);
            let wave = (n - 0.48 + wave_row).clamp(0., 1.);
            let mut c = mix(water_base, 0x269ca3, wave * (0.45 - v * 0.25));
            let dx = (x as f32 - sun_x).abs();
            if dx < track_half {
                let t = 1. - dx / track_half;
                let glints = (t * t * (0.35 + 0.65 * n) * (0.65 + 0.35 * shimmer)).clamp(0., 1.);
                c = mix(c, 0xffe4b8, glints * 0.85);
            }
            pixels[y * W + x] = c;
        }
    }

    // Foreground smooth dark rock/reef framing in bottom corners.
    for x in 0..W {
        let fx = x as f32 / W as f32;
        let corner = ((0.24 - fx).max(0.) / 0.24).powi(2) * 118.
            + ((fx - 0.80).max(0.) / 0.20).powi(2) * 95.;
        if corner > 1. {
            let top = (H as f32 - corner - smooth_noise(fx * 22., 9., 120) * 14.) as usize;
            for y in top.min(H)..H {
                pixels[y * W + x] = 0x041520;
            }
        }
    }
    pixels
}

/// 2 · «Янтарь»: dusk desert dunes with sunlit golden ridges and deep plum shadows.
fn dunes_scene() -> Vec<u32> {
    let mut pixels = vec![0; W * H];
    let mut seed = 313u32;
    let sun_x = 460.0f32;
    let sun_y = 435.0f32;
    let sky_limit = 760usize;

    for y in 0..sky_limit {
        let v = y as f32 / sky_limit as f32;
        let grad = if v < 0.50 {
            mix(0x18102a, 0x5c2740, v / 0.50)
        } else {
            mix(0x5c2740, 0xdd7144, ((v - 0.50) / 0.50).powf(1.1))
        };
        let dy = y as f32 - sun_y;
        for x in 0..W {
            let dx = x as f32 - sun_x;
            let dist = (dx * dx + dy * dy).sqrt();
            let halo = (1. - dist / 640.).max(0.);
            let mut c = mix(grad, 0xffb86b, halo * halo * 0.62);
            if dist < 58. {
                c = mix(c, 0xfff0cc, ((58. - dist) / 14.).clamp(0., 1.));
            }
            pixels[y * W + x] = c;
        }
    }
    for y in sky_limit..H {
        pixels[y * W..y * W + W].fill(0x281322);
    }

    // 6 overlapping sweeping sand dunes.
    let dunes = [
        (555.0f32, 48.0f32, 2.2f32, 0.3f32, 0xb85a48u32, 0x6c2f42u32, 0xd87a56u32),
        (615., 60., 1.8, 1.9, 0xc96944, 0x5c2538, 0xe89056),
        (685., 68., 2.5, 3.6, 0xd67c42, 0x4b1c30, 0xf2a55e),
        (755., 72., 1.6, 0.8, 0xc66b38, 0x3b1526, 0xe89852),
        (835., 74., 2.1, 2.7, 0x9b4b2e, 0x2a0f1d, 0xc6713f),
        (925., 68., 1.7, 4.4, 0x672d23, 0x1a0914, 0x8d4532),
    ];

    for (base_y, amp, freq, phase, lit, shadow, haze) in dunes {
        let mut ridge = vec![0.0f32; W];
        for x in 0..W {
            let t = x as f32 / W as f32;
            let wave = (t * freq * 3.14159 + phase).sin()
                + 0.42 * (t * freq * 5.7 + phase * 1.4).cos();
            ridge[x] = base_y + wave * amp;
        }
        for x in 0..W {
            let y0 = (ridge[x].round() as usize).clamp(40, H - 1);
            let prev = ridge[x.saturating_sub(2)];
            let next = ridge[(x + 2).min(W - 1)];
            let slope = (next - prev) * 0.25;
            // Sun is top-left: downward-right slope receives warm light, leftward faces shadow.
            let shade_t = ((slope + 1.2) / 2.4).clamp(0., 1.);
            let crest = mix(lit, shadow, 1. - shade_t);
            let grain = rand(&mut seed) * 0.025;
            for y in y0..H {
                let depth = ((y - y0) as f32 / (H - y0).max(1) as f32).powf(0.65);
                let mut col = mix(crest, shadow, depth * 0.48);
                col = mix(col, haze, (1. - depth * 3.5).max(0.) * 0.12);
                pixels[y * W + x] = mix(col, 0xfff2d6, grain);
            }
            if y0 + 1 < H {
                pixels[y0 * W + x] = mix(crest, 0xffd194, shade_t * 0.32);
            }
        }
    }
    pixels
}

/// 3 · «Аврора»: arctic alpine peaks, sweeping green/violet curtains, and icy fjord.
fn aurora_scene() -> Vec<u32> {
    let mut pixels = vec![0; W * H];
    let mut seed = 271u32;
    let horizon = 760usize;

    // Precompute vertical curtain columns so aurora bands look luminous yet fast.
    let mut col_curtain = vec![0.0f32; W];
    for x in 0..W {
        let fx = x as f32 / W as f32;
        col_curtain[x] = 0.58
            + 0.26 * (fx * 22.0 + 0.7).sin()
            + 0.16 * (fx * 47.0 - 1.3).cos();
    }

    for y in 0..horizon {
        let fy = y as f32 / horizon as f32;
        let sky = mix(0x040917, 0x0b1f35, fy * fy * 0.65 + fy * 0.35);
        let vert_fade = ((1. - fy) * fy * 4.4).clamp(0., 1.);
        for x in 0..W {
            let fx = x as f32 / W as f32;
            let wave_g = 0.56 - fx * 0.24 + 0.08 * (fx * 6.4 + 0.3).sin();
            let d_g = (fy - wave_g).abs();
            let band_g = (1. - d_g / 0.21).max(0.);
            let wave_v = 0.68 - fx * 0.20 + 0.07 * (fx * 4.9 + 2.2).cos();
            let d_v = (fy - wave_v).abs();
            let band_v = (1. - d_v / 0.18).max(0.);
            let k = col_curtain[x] * vert_fade;
            let mut c = mix(sky, 0x2ef0b6, band_g * band_g * k * 0.74);
            c = mix(c, 0x9b6eff, band_v * band_v * k * 0.56);
            c = mix(c, 0x56d8ff, band_g * band_v * k * 0.45);
            pixels[y * W + x] = mix(c, 0xffffff, rand(&mut seed) * 0.008);
        }
    }
    stars(&mut pixels, &mut seed, 600, 520, 0.82);

    // Sharp glaciated alpine peaks framing the fjord.
    let peaks = [
        (0x1b334e_u32, 0x2a546d_u32, 0x458ba3_u32, 560.0f32, 0.0f32),
        (0x112339, 0x1a384e, 0x356d84, 620.0, 1.3),
        (0x091423, 0x0f2235, 0x244e63, 685.0, 2.7),
    ];
    for (layer, (dark, fog, rim, base, offset)) in peaks.into_iter().enumerate() {
        let fjord = |t: f32| {
            let d = (t - 0.52).abs() * 2.0;
            (d * d * 240. + 55. * (layer as f32)) - (layer as f32 * 22.)
        };
        let mut ridge = vec![0.0f32; W];
        let mut x = 0usize;
        let mut h0 = base - fjord(0.0);
        while x < W {
            let seg = 48 + (rand(&mut seed) * 64.) as usize;
            let end = (x + seg).min(W - 1);
            let t1 = end as f32 / W as f32;
            let h1 = base - fjord(t1) + (rand(&mut seed) - 0.5) * (105. - layer as f32 * 18.);
            for k in x..=end {
                let u = if end > x { (k - x) as f32 / (end - x) as f32 } else { 0. };
                ridge[k] = h0 + (h1 - h0) * u + (offset + k as f32 * 0.04).sin() * 3.;
            }
            h0 = h1;
            x = end + 1;
        }
        for x in 0..W {
            let y0 = (ridge[x] as usize).clamp(80, horizon - 1);
            let lit_side = ridge[(x + 2).min(W - 1)] < ridge[x];
            let face = if lit_side { mix(dark, rim, 0.35) } else { dark };
            for y in y0..horizon {
                let f = (y - y0) as f32 / (horizon - y0) as f32;
                pixels[y * W + x] = mix(face, fog, f * f * 0.72);
            }
        }
    }

    // Icy fjord water reflecting aurora.
    for y in horizon..H {
        let v = (y - horizon) as f32 / (H - horizon) as f32;
        let shimmer = rand(&mut seed);
        for x in 0..W {
            let warp = (shimmer - 0.5 + rand(&mut seed) * 0.24) * v * 72.;
            let sx = (x as f32 + warp).clamp(0., 1919.) as usize;
            let sy = (horizon as f32 - 1. - v * 330. + warp * 0.28).min(759.) as usize;
            pixels[y * W + x] = mix(pixels[sy * W + sx], 0x071625, 0.34 + v * 0.50);
        }
    }

    // Dark rocky fjord banks in the bottom corners.
    for x in 0..W {
        let fx = x as f32 / W as f32;
        let bank = ((0.27 - fx).max(0.) / 0.27).powi(2) * 155.
            + ((fx - 0.73).max(0.) / 0.27).powi(2) * 145.;
        if bank > 1. {
            let y0 = (H as f32 - bank) as usize;
            for y in y0.min(H)..H {
                pixels[y * W + x] = 0x040b14;
            }
        }
    }
    pixels
}

/// 4 · «Полночь»: deep cosmos, Milky Way nebula band, and large crescent planet.
fn cosmos_scene() -> Vec<u32> {
    let mut pixels = vec![0; W * H];
    let mut seed = 409u32;
    let horizon = 880usize;

    for y in 0..H {
        let fy = y as f32 / H as f32;
        let base_sky = mix(0x040610, 0x0d1532, fy.powf(0.85));
        for x in 0..W {
            let fx = x as f32 / W as f32;
            // Diagonal galactic nebula sweeping from bottom-left to top-right.
            let diag = (fx * 0.72 + (1. - fy) * 0.68) - 0.72;
            let band = (1. - (diag.abs() / 0.34)).max(0.);
            let n1 = smooth_noise(fx * 5.5, fy * 4.0, 401);
            let n2 = smooth_noise(fx * 13.0, fy * 9.5, 402);
            let cloud = (n1 * 0.65 + n2 * 0.35) * band * band;
            let mut c = mix(base_sky, 0x1d3478, cloud * 0.85);
            c = mix(c, 0x5c246b, (cloud * n2) * 0.75);
            c = mix(c, 0x26748f, (cloud * (1. - n1)) * 0.55);
            pixels[y * W + x] = c;
        }
    }

    stars(&mut pixels, &mut seed, 820, horizon, 0.78);

    // Large crescent planet in upper-right corner (keeps center clear for clock).
    let px = 1480.0f32;
    let py = 265.0f32;
    let r = 146.0f32;
    let x0 = (px - r - 64.).max(0.) as usize;
    let x1 = (px + r + 64.).min(W as f32 - 1.) as usize;
    let y0 = (py - r - 64.).max(0.) as usize;
    let y1 = (py + r + 64.).min(H as f32 - 1.) as usize;
    for y in y0..=y1 {
        let dy = y as f32 - py;
        for x in x0..=x1 {
            let dx = x as f32 - px;
            let d = (dx * dx + dy * dy).sqrt();
            if d > r {
                let glow = (1. - (d - r) / 64.).max(0.);
                let lit_dir = ((-dx * 0.72 - dy * 0.55) / d.max(1.) + 0.35).clamp(0., 1.);
                pixels[y * W + x] = mix(pixels[y * W + x], 0x6ea6ff, glow * glow * lit_dir * 0.42);
            } else {
                let nz = (1. - (d / r) * (d / r)).max(0.).sqrt();
                let nx = dx / r;
                let ny = dy / r;
                // Light from top-left (-0.70, -0.45, 0.55).
                let ndotl = (-nx * 0.70 - ny * 0.45 + nz * 0.55).clamp(0., 1.);
                let bands = smooth_noise(nx * 2.5 + 10., ny * 5.0 + 10., 77) * 0.25;
                let surface = mix(0x284378, 0x8bbbf2, (ndotl + bands * ndotl).clamp(0., 1.));
                let night = 0x050814u32;
                let rim = ((d / r).powi(6) * ndotl).clamp(0., 1.);
                let mut col = mix(night, surface, ndotl.powf(0.8));
                col = mix(col, 0xd8ecff, rim * 0.75);
                if d > r - 2.0 {
                    col = mix(col, pixels[y * W + x], ((d - (r - 2.0)) / 2.0).clamp(0., 1.));
                }
                pixels[y * W + x] = col;
            }
        }
    }

    // Minimalist dark hills along the very bottom.
    for x in 0..W {
        let fx = x as f32 / W as f32;
        let hill1 = 910. + 48. * (fx * 4.5 + 0.8).sin() + 18. * (fx * 11.0).cos();
        let hill2 = 965. + 36. * (fx * 3.8 + 2.5).cos() + smooth_noise(fx * 16., 1.0, 99) * 14.;
        for y in (hill1 as usize).min(H)..H {
            pixels[y * W + x] = 0x060a18;
        }
        for y in (hill2 as usize).min(H)..H {
            pixels[y * W + x] = 0x03050c;
        }
    }
    pixels
}

pub fn wallpaper(index: usize) -> Vec<u32> {
    match index % WALLPAPERS {
        0 => scene(),
        1 => lagoon_scene(),
        2 => dunes_scene(),
        3 => aurora_scene(),
        _ => cosmos_scene(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_wallpapers_valid() {
        let all: Vec<Vec<u32>> = (0..WALLPAPERS).map(wallpaper).collect();
        for wp in &all {
            assert_eq!(wp.len(), W * H);
        }
        for i in 0..WALLPAPERS {
            for j in (i + 1)..WALLPAPERS {
                let sampled = (0..W * H).step_by(97).count();
                let diff = (0..W * H)
                    .step_by(97)
                    .filter(|&k| all[i][k] != all[j][k])
                    .count();
                assert!(
                    diff * 10 > sampled * 7,
                    "wallpapers {i} and {j} are too similar ({diff}/{sampled})"
                );
            }
        }
    }
}
