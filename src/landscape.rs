//! Shared RGB operations and dimensions for artwork in installed themes.
pub const W: usize = 1920;
pub const H: usize = 1080;
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = (t.clamp(0., 1.) * 256.) as u32;
    let channel = |s: u32| ((((a >> s) & 255) * (256 - t) + ((b >> s) & 255) * t) >> 8) << s;
    channel(16) | channel(8) | channel(0)
}
