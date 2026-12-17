#[path = "src/landscape.rs"]
mod landscape;
fn main() {
    // Keep the glass tint independent of the full start page bitmap.
    let palettes: [[u32; 48]; landscape::WALLPAPERS] = std::array::from_fn(|index| {
        let scene = landscape::wallpaper(index);
        std::array::from_fn(|i| scene[(i * landscape::H / 48) * landscape::W + landscape::W / 2])
    });
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("glass.rs"),
        format!("{palettes:?}"),
    )
    .unwrap();

    embed_resource::compile("icon.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
