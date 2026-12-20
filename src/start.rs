use super::*;
use landscape::{H, W, WALLPAPERS, WALLPAPER_NAMES};
use serde::{Deserialize, Serialize};
use std::fs;
pub const PLAIN: usize = WALLPAPERS;
pub const CUSTOM: usize = PLAIN + 1;
pub const MAX: usize = 48;
const IMAGE: &str = "background.bgr";
#[derive(Clone, Serialize, Deserialize)]
pub struct Tile {
    pub title: String,
    pub url: String,
}
pub fn defaults() -> Vec<Tile> {
    LINKS
        .iter()
        .map(|(t, u, _)| Tile {
            title: (*t).into(),
            url: (*u).into(),
        })
        .collect()
}
pub fn valid(t: &Tile) -> bool {
    !t.title.trim().is_empty()
        && t.title.chars().count() <= 40
        && !t.title.chars().any(char::is_control)
        && t.url.len() <= 4096
        && allowed(&t.url)
        && url::Url::parse(&t.url).is_ok_and(|u| u.username().is_empty() && u.password().is_none())
}
pub fn tile(title: &str, input: &str) -> Option<Tile> {
    let s = input.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return None;
    }
    let url = if s.contains("://") {
        url::Url::parse(s)
    } else {
        url::Url::parse(&format!("https://{s}"))
    }
    .ok()?;
    let t = Tile {
        title: if title.trim().is_empty() {
            url.host_str()?
                .trim_start_matches("www.")
                .chars()
                .take(40)
                .collect()
        } else {
            title.trim().to_string()
        },
        url: url.into(),
    };
    valid(&t).then_some(t)
}
pub fn name(n: usize) -> &'static str {
    match n {
        themes::IMPORTED => "Тема",
        CUSTOM => "Мой фон",
        PLAIN => "Без фона",
        _ => WALLPAPER_NAMES[n % WALLPAPERS],
    }
}
pub fn read() -> Option<Vec<u32>> {
    let file = path().join(IMAGE);
    if fs::metadata(&file).ok()?.len() != (W * H * 4) as u64 {
        return None;
    }
    let data = fs::read(file).ok()?;
    if data.len() != W * H * 4 {
        return None;
    }
    Some(
        data.chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0]))
            .collect(),
    )
}
fn crop(w: u32, h: u32) -> (i32, i32, i32, i32) {
    let sw = w.min(h * W as u32 / H as u32).max(1);
    let sh = h.min(w * H as u32 / W as u32).max(1);
    (
        ((w - sw) / 2) as i32,
        ((h - sh) / 2) as i32,
        sw as i32,
        sh as i32,
    )
}
pub(super) fn decode(file: &std::path::Path) -> Option<Vec<u32>> {
    decode_size(file, W, H)
}
pub(super) fn decode_size(file: &std::path::Path, width: usize, height: usize) -> Option<Vec<u32>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Graphics::GdiPlus::*;
    if fs::metadata(file).ok()?.len() > 48 * 1024 * 1024 {
        return None;
    }
    let filename: Vec<u16> = file.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let mut token = 0;
        let startup = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        if GdiplusStartup(&mut token, &startup, null_mut()) != 0 {
            return None;
        }
        let mut image = null_mut();
        let mut bitmap = null_mut();
        let mut graphics = null_mut();
        let mut pixels = vec![0x172138u32; width * height];
        let mut w = 0;
        let mut h = 0;
        let mut ok = GdipLoadImageFromFile(filename.as_ptr(), &mut image) == 0
            && GdipGetImageWidth(image, &mut w) == 0
            && GdipGetImageHeight(image, &mut h) == 0
            && w > 0
            && h > 0
            && w <= 16384
            && h <= 16384
            && w * h <= 64_000_000
            && GdipCreateBitmapFromScan0(
                width as i32,
                height as i32,
                (width * 4) as i32,
                0x22009,
                pixels.as_mut_ptr().cast(),
                &mut bitmap,
            ) == 0
            && GdipGetImageGraphicsContext(bitmap.cast(), &mut graphics) == 0;
        if ok {
            let (x, y, sw, sh) = crop(w, h);
            GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
            ok = GdipDrawImageRectRectI(
                graphics,
                image,
                0,
                0,
                width as i32,
                height as i32,
                x,
                y,
                sw,
                sh,
                UnitPixel,
                null(),
                0,
                null_mut(),
            ) == 0;
        }
        if !graphics.is_null() {
            GdipDeleteGraphics(graphics);
        }
        if !bitmap.is_null() {
            GdipDisposeImage(bitmap.cast());
        }
        if !image.is_null() {
            GdipDisposeImage(image);
        }
        GdiplusShutdown(token);
        if !ok {
            return None;
        }
        for px in &mut pixels {
            *px &= 0xffffff;
        }
        Some(pixels)
    }
}
impl Browser {
    pub fn background_menu(&mut self) {
        let exists = path().join(IMAGE).is_file();
        let mut items: Vec<_> = (0..=PLAIN).map(|i| (name(i), A::Item(i))).collect();
        if exists {
            items.push((name(CUSTOM), A::Item(CUSTOM)))
        }
        items.insert(0,("Галерея тем…",A::Option(40)));
        items.push(("Выбрать изображение…", A::Item(CUSTOM + 1)));
        items.push(("Видео с компьютера…", A::Item(CUSTOM+2)));
        if !self.prefs.video_path.is_empty(){
            items.push(("Затемнение видео…",A::Option(36)));
            items.push(("Отключить видео",A::Item(CUSTOM+3)));
        }
        items.push(("", A::None));
        if self.prefs.wallpaper != PLAIN && self.prefs.video_path.is_empty() {
            items.push((if self.prefs.parallax{"Параллакс   ✓"}else{"Параллакс"},A::Option(43)));
            items.push(("Затемнение…", A::Option(36)));
            items.push(("Размытие…", A::Option(37)));
        }
        items.push(("Настроить ярлыки…", A::Option(31)));
        items.push(("Виджет CPU и RAM", A::Option(34)));
        let pick = actions::choose(self.h, &items);
        if let A::Option(n) = pick {
            self.option(n);
            return;
        }
        let A::Item(index) = pick else { return };
        if index==CUSTOM+2 || index==CUSTOM+3{
            self.prefs.video_path=if index==CUSTOM+2{
                let Some(file)=transfer::pick_open_file(self.h,"MP4 (до 1080p)\0*.mp4\0\0","Видео без звука для новой вкладки") else{return;};
                file.to_string_lossy().to_string()
            }else{String::new()};
            self.backdrop.clear(self.h);
            self.dirty=true;
            self.save();
            if !self.prefs.video_path.is_empty() && (!self.prefs.motion || matches!(self.effective_mode(),policy::Mode::Gaming|policy::Mode::Eco)){
                self.notify("Включите анимации и сбалансированный режим");
            }
            self.redraw();
            return;
        }
        if index > CUSTOM {
            let Some(file) = transfer::pick_open_file(
                self.h,
                "Изображения (JPEG, PNG, BMP)\0*.jpg;*.jpeg;*.png;*.bmp\0\0",
                "Фон новой вкладки",
            ) else {
                return;
            };
            let Some(pixels) = decode(&file) else {
                self.notify("Не удалось открыть изображение");
                return;
            };
            let tmp = path().join("background.tmp");
            let data: Vec<u8> = pixels.iter().flat_map(|px| px.to_le_bytes()).collect();
            if fs::write(&tmp, data)
                .and_then(|_| fs::rename(&tmp, path().join(IMAGE)))
                .is_err()
            {
                self.notify("Не удалось сохранить фон");
                return;
            }
            self.scene = effects(pixels, &self.prefs);
        } else {
            self.scene = vec![]
        }
        self.prefs.video_path.clear();
        self.backdrop.clear(self.h);
        self.prefs.wallpaper = index.min(CUSTOM);
        self.dirty = true;
        self.save();
        self.redraw();
    }
    pub fn edit_link(&mut self, idx: Option<usize>) {
        if idx.is_none() && self.prefs.tiles.len() >= MAX {
            self.notify("Достигнут предел в 48 ярлыков");
            return;
        }
        let initial = idx.and_then(|i| self.prefs.tiles.get(i));
        let active = if self.site_tab().web.is_some() {
            Some(self.site_tab().url.as_str())
        } else {
            None
        };
        let Some(tile) = extensions::prompt_tile(self.h, &self.prefs, initial, active) else {
            return;
        };
        if let Some(i) = idx {
            self.prefs.tiles[i] = tile
        } else {
            self.prefs.tiles.push(tile);
            self.tile_page = (self.prefs.tiles.len() - 1) / self.tile_capacity()
        }
        self.tile_icons.reset();
        if self.prefs.icons {
            web::request_icon(self.current(), self.h)
        }
        self.prefs.shortcuts = true;
        self.dirty = true;
        self.save();
        self.redraw()
    }
    pub fn tile_capacity(&self) -> usize {
        let R(_, _, w, h) = self.geometry().page;
        let cols = if self.cyber_home_enabled(){self.cyber_cols()}else{((w - 32) / 86).clamp(2, 6)};
        let rows = if h >= 550 { 2 } else { 1 };
        (cols * rows - 1) as usize
    }
    pub fn tiles_menu(&mut self) {
        let names: Vec<_> = self
            .prefs
            .tiles
            .iter()
            .enumerate()
            .map(|(i, t)| format!("{}  ·  {}", i + 1, t.title))
            .collect();
        let mut items = vec![("＋ Добавить ярлык…", A::New), ("", A::None)];
        items.extend(
            names
                .iter()
                .enumerate()
                .map(|(i, t)| (t.as_str(), A::Item(i))),
        );
        match actions::choose(self.h, &items) {
            A::New => self.edit_link(None),
            A::Item(i) => self.link_menu(i),
            _ => {}
        }
    }
    pub fn link_menu(&mut self, j: usize) {
        if j >= self.prefs.tiles.len() {
            return;
        }
        let mut items = vec![("Изменить ярлык…", A::Item(0))];
        if j > 0 {
            items.push(("Переместить влево", A::Item(1)))
        }
        if j + 1 < self.prefs.tiles.len() {
            items.push(("Переместить вправо", A::Item(2)))
        }
        items.push(("Удалить ярлык…", A::Item(3)));
        match actions::choose(self.h, &items) {
            A::Item(0) => {
                self.edit_link(Some(j));
                return;
            }
            A::Item(1) => self.prefs.tiles.swap(j, j - 1),
            A::Item(2) => self.prefs.tiles.swap(j, j + 1),
            A::Item(3) => {
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide("Удалить ярлык с новой вкладки?").as_ptr(),
                        wide(&self.prefs.tiles[j].title).as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                    )
                } != IDYES
                {
                    return;
                }
                self.prefs.tiles.remove(j);
            }
            _ => return,
        }
        self.tile_page = j.min(self.prefs.tiles.len().saturating_sub(1)) / self.tile_capacity();
        self.dirty = true;
        self.save();
        self.redraw();
    }
}
#[test]
fn urls() {
    assert_eq!(tile("", "example.org").unwrap().url, "https://example.org/");
    for s in [
        "file:///test",
        "javascript:alert(1)",
        "https://u:p@example.org",
        "",
    ] {
        assert!(tile("X", s).is_none())
    }
    assert_eq!(crop(2000, 1080), (40, 0, 1920, 1080));
    assert_eq!(defaults().len(), 5);
}

#[test]
fn decode_wallpaper() {
    let image = decode(std::path::Path::new("docs/screenshots/home-dark.png")).unwrap();
    assert_eq!(image.len(), W * H);
    assert!(image.iter().any(|pixel| *pixel != image[0]));
    assert!(decode(std::path::Path::new("Cargo.toml")).is_none());
}
#[test]
fn migration() {
    let p: Prefs = serde_json::from_str(r#"{"wallpaper":4}"#).unwrap();
    assert_eq!(p.tiles.len(), 5);
    assert_eq!((p.cpu_count, p.ram_gb), (0, 0));
    let p = Prefs {
        tiles: vec![],
        wallpaper: PLAIN,
        ..p
    };
    let saved: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    assert!(saved.tiles.is_empty());
    assert_eq!(saved.wallpaper, PLAIN);
}

pub fn reorder(items: &mut [Tile], from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() || from == to {
        return false;
    }
    if from < to {
        items[from..=to].rotate_left(1)
    } else {
        items[to..=from].rotate_right(1)
    }
    true
}

// Moving sums use a constant amount of work per pixel even at the largest radius.
fn blur_pass(src: &[u32], dst: &mut [u32], width: usize, r: usize) {
    let height = src.len() / width;
    for (y, row) in src.chunks_exact(width).enumerate() {
        let (mut red, mut green, mut blue) = (0, 0, 0);
        let mut end = 0;
        for x in 0..width {
            while end < (x + r + 1).min(width) {
                let c = row[end];
                red += (c >> 16) & 255;
                green += (c >> 8) & 255;
                blue += c & 255;
                end += 1;
            }
            if x > r {
                let c = row[x - r - 1];
                red -= (c >> 16) & 255;
                green -= (c >> 8) & 255;
                blue -= c & 255;
            }
            let n = (end - x.saturating_sub(r)) as u32;
            dst[x * height + y] = ((red / n) << 16) | ((green / n) << 8) | (blue / n);
        }
    }
}
pub fn effects(mut pixels: Vec<u32>, prefs: &Prefs) -> Vec<u32> {
    let r = prefs.blur_radius as usize;
    if r != 0 {
        let mut temp = vec![0; pixels.len()];
        blur_pass(&pixels, &mut temp, W, r);
        blur_pass(&temp, &mut pixels, H, r);
    }
    if prefs.dim_percent > 0 {
        let factor = prefs.dim_percent as f32 / 100.;
        for pixel in &mut pixels {
            *pixel = landscape::mix(*pixel, 0x060b17, factor)
        }
    }
    pixels
}
impl Browser {
    pub fn effect_menu(&mut self, dim: bool) {
        let video=!self.prefs.video_path.is_empty();
        if video && !dim {self.notify("Размытие доступно для изображений");return;}
        if !video && self.prefs.wallpaper == PLAIN {
            self.notify("Сначала выберите фон вкладки");
            return;
        }
        let (values, selected, unit) = if dim {
            ([0, 10, 20, 30, 45, 60, 75], if video{self.prefs.video_dim}else{self.prefs.dim_percent}, "%")
        } else {
            ([0, 2, 4, 8, 12, 16, 24], self.prefs.blur_radius, " пкс")
        };
        let names: Vec<_> = values
            .iter()
            .map(|&v| {
                format!(
                    "{}{}{}",
                    if v == selected { "✓  " } else { "     " },
                    v,
                    unit
                )
            })
            .collect();
        let menu: Vec<_> = names
            .iter()
            .zip(values)
            .map(|(n, v)| (n.as_str(), A::Item(v as usize)))
            .collect();
        if let A::Item(n) = actions::choose(self.h, &menu) {
            if video {
                self.prefs.video_dim=n as u8
            } else if dim {
                self.prefs.dim_percent = n as u8
            } else {
                self.prefs.blur_radius = n as u8
            }
            self.scene = vec![];
            self.dirty = true;
            self.save();
            self.redraw()
        }
    }
}

// Cache only icons WebView2 already supplied for an explicitly saved shortcut.
#[derive(Default)]
pub struct Icons {
    known: std::collections::HashMap<String, web::Icon>,
    ready: bool,
}
fn origin(s: &str) -> Option<String> {
    let u = url::Url::parse(s).ok()?;
    matches!(u.scheme(), "https" | "http").then(|| u.origin().ascii_serialization())
}
fn icon_file(key: &str) -> PathBuf {
    path()
        .join("ShortcutIcons")
        .join(format!("{}.png", updater::sha256_hex(key.as_bytes())))
}
fn make_icon(png: &[u8]) -> Option<web::Icon> {
    if !(24..262144).contains(&png.len()) || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let icon =
        unsafe { CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x30000, 32, 32, 0) };
    (!icon.is_null()).then(|| web::Icon::favicon(icon))
}
impl Icons {
    pub fn reset(&mut self) {
        self.ready = false;
        self.known.clear()
    }
    pub fn load(&mut self, tiles: &[Tile]) {
        if self.ready {
            return;
        }
        self.ready = true;
        for t in tiles {
            let Some(key) = origin(&t.url) else { continue };
            if self.known.contains_key(&key) {
                continue;
            }
            let file = icon_file(&key);
            if fs::metadata(&file).is_ok_and(|m| m.len() < 262144) {
                if let Some(icon) = fs::read(file).ok().and_then(|b| make_icon(&b)) {
                    self.known.insert(key, icon);
                }
            }
        }
    }
    pub fn remember(&mut self, tiles: &[Tile], url: &str, png: &[u8]) {
        let Some(key) = origin(url) else { return };
        if !tiles.iter().any(|t| origin(&t.url).as_ref() == Some(&key)) {
            return;
        }
        if let Some(icon) = make_icon(png) {
            let file = icon_file(&key);
            if fs::create_dir_all(path().join("ShortcutIcons")).is_ok()
                && fs::read(&file).ok().as_deref() != Some(png)
            {
                let _ = fs::write(file, png);
            }
            self.known.insert(key, icon);
        }
    }
    pub fn get(&self, tile: &Tile) -> Option<&web::Icon> {
        self.known.get(&origin(&tile.url)?)
    }
}
#[test]
fn shortcuts_and_effects() {
    let mut items = defaults();
    assert!(reorder(&mut items, 0, 3));
    assert_eq!(items[3].title, "Google");
    assert!(reorder(&mut items, 3, 0));
    assert!(!reorder(&mut items, 0, usize::MAX));
    assert_eq!(items[1].title, "YouTube");
    assert_ne!(origin("https://a.com"), origin("http://a.com"));
    assert_eq!(origin("https://a.com/path"), origin("https://a.com"));
    let mut temp = [0; 6];
    blur_pass(&[0xff0000, 0, 0, 0, 0, 0], &mut temp, 3, 1);
    assert_eq!(temp, [0x7f0000, 0, 0x550000, 0, 0, 0]);
    let mut flat = [0; 6];
    blur_pass(&[0x123456; 6], &mut flat, 2, 24);
    assert_eq!(flat, [0x123456; 6]);
}
