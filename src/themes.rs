mod catalog;
mod editor;
mod preview;
mod style;
use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::mpsc};
pub use style::{Applied, Backdrop, Effect, Layout, Shape, Style};
pub(crate) use style::{contrast_ratio, ThemeChoices};
// Stable profile value used by installed theme packages since 1.6.
pub const IMPORTED: usize = 7;
pub type Job = mpsc::Receiver<Result<Bundle, String>>;

// Keep ordinary keyboard-accessible buttons while painting them with the
// same palette as their surrounding window.
unsafe fn button_face(
    l: isize,
    palette: design::Colors,
    font: HFONT,
    footer: bool,
    active: usize,
) -> isize {
    if l == 0 {
        return 0;
    }
    let item = &*(l as *const DRAWITEMSTRUCT);
    let id = item.CtlID as usize;
    let dc = item.hDC;
    let saved = SaveDC(dc);
    let mut r = item.rcItem;
    let mut label = [0u16; 128];
    GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
    let c = palette;
    let background = if footer || id >= 10 { c.field } else { c.base };
    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, rgb(background));
    FillRect(dc, &r, brush);
    let focus = item.itemState & ODS_FOCUS != 0;
    let down = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let highlight = id == active || (footer && id == 1);
    let color = if down || (footer && id == 1) {
        c.accent
    } else if highlight || focus {
        landscape::mix(c.surface, c.accent, 0.23)
    } else {
        c.surface
    };
    SelectObject(dc, brush);
    SelectObject(dc, GetStockObject(NULL_PEN));
    SetDCBrushColor(dc, rgb(color));
    let d = (r.bottom - r.top) / 2;
    RoundRect(dc, r.left, r.top, r.right, r.bottom, d, d);
    SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    let text = if disabled {
        c.dim
    } else if down || (footer && id == 1) {
        c.base
    } else if id >= 10 || highlight {
        c.accent
    } else {
        c.ink
    };
    SetTextColor(dc, rgb(text));
    DrawTextW(
        dc,
        label.as_ptr(),
        -1,
        &mut r,
        DT_VCENTER | DT_CENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    if focus {
        InflateRect(&mut r, -3, -3);
        DrawFocusRect(dc, &r);
    }
    RestoreDC(dc, saved);
    1
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Theme {
    name: String,
    #[serde(default)]
    image: String,
    palette: usize,
    accent: usize,
    #[serde(default)]
    dim: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<Style>,
}
impl Theme {
    fn package_id(&self, data: &[u8]) -> Result<(String, Vec<u8>), String> {
        let json = serde_json::to_vec(self).map_err(|_| "Ошибка темы")?;
        let id = updater::sha256_hex(&[json.as_slice(), updater::sha256_hex(data).as_bytes()].concat());
        Ok((id, json))
    }
    // The shared catalog keeps a light fallback for older clients.
    fn ui_palette(&self) -> usize {
        if self.palette == 1 && self.name == "Аниме · Комната" {
            design::ROOM
        } else {
            self.palette
        }
    }
}
pub struct Bundle {
    theme: Theme,
    data: Vec<u8>,
}
pub fn valid_id(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn root() -> PathBuf {
    path().join("Themes")
}
fn safe_part(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
}
fn raw_path(link: &str) -> Option<String> {
    let u = url::Url::parse(link.trim()).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return None;
    }
    let mut parts: Vec<_> = u.path_segments()?.collect();
    match u.host_str()? {
        "github.com" if parts.get(2) == Some(&"blob") => {
            parts.remove(2);
        }
        "raw.githubusercontent.com" => {}
        _ => return None,
    }
    if parts.len() < 4 || !parts.iter().all(|s| safe_part(s)) || !parts.last()?.ends_with(".json") {
        return None;
    }
    Some(format!("/{}", parts.join("/")))
}
fn parse(bytes: &[u8]) -> Result<Theme, String> {
    if bytes.len() > 8192 {
        return Err("Слишком большой файл темы".into());
    }
    let t: Theme = serde_json::from_slice(bytes).map_err(|_| "Неверный формат темы")?;
    if t.name.trim().is_empty()
        || t.name.chars().count() > 40
        || t.name.chars().any(char::is_control)
        || t.palette >= design::THEMES.len()
        || t.accent >= design::ACCENTS
        || t.dim > 75
        || t.style
            .is_some_and(|s| !s.valid(design::THEMES[t.ui_palette()].6))
        || (!t.image.is_empty()
            && (!safe_part(&t.image) || !(t.image.ends_with(".jpg") || t.image.ends_with(".png"))))
    {
        return Err("Недопустимые параметры темы".into());
    }
    Ok(t)
}
const MAX: usize = 8 * 1024 * 1024;
fn remote(path: &str) -> Result<Bundle, String> {
    let get = |p: &str, n| updater::winhttp_get("raw.githubusercontent.com", p, None, false, n);
    let theme = parse(&get(path, 8192)?)?;
    let data = if theme.image.is_empty() {
        vec![]
    } else {
        get(
            &format!("{}/{}", path.rsplit_once('/').unwrap().0, theme.image),
            MAX,
        )?
    };
    Ok(Bundle { theme, data })
}
fn local(file: &Path) -> Result<Bundle, String> {
    let read = |p: &Path, max: u64| {
        if fs::metadata(p).map_or(true, |m| m.len() > max) {
            return Err("Файл недоступен или слишком большой");
        }
        fs::read(p).map_err(|_| "Ошибка чтения темы")
    };
    let theme = parse(&read(file, 8192)?)?;
    let data = if theme.image.is_empty() {
        vec![]
    } else {
        read(&file.with_file_name(&theme.image), MAX as u64)?
    };
    Ok(Bundle { theme, data })
}
pub fn image(id: &str) -> Option<Vec<u32>> {
    if !valid_id(id) {
        return None;
    }
    start::decode(&root().join(id).join("image.jpg"))
}
fn read_manifest(p: &Path) -> Option<Theme> {
    if !fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= 8192) {
        return None;
    }
    parse(&fs::read(p).ok()?).ok()
}
fn installed() -> Vec<(Theme, PathBuf)> {
    let mut entries = vec![];
    if let Ok(files) = fs::read_dir(root()) {
        for file in files.flatten() {
            let p = file.path().join("theme.json");
            if valid_id(&file.file_name().to_string_lossy())
                && fs::metadata(&p).is_ok_and(|m| m.len() <= 8192)
            {
                if let Some(t) = read_manifest(&p) {
                    entries.push((t, p));
                }
            }
        }
    }
    entries.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    entries
}
impl Browser {
    fn remove_theme(&mut self, file: &Path) -> Result<(), String> {
        let id = file
            .parent()
            .and_then(|d| d.file_name())
            .and_then(|v| v.to_str())
            .filter(|s| valid_id(s))
            .ok_or("Неверная папка")?;
        let dir = root().join(id);
        if dir.join("theme.json") != file
            || !fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir() && !m.is_symlink())
        {
            return Err("Не удалось проверить папку темы".into());
        }
        if unsafe {
            MessageBoxW(self.h,i18n::wide_tr("Удалить установленную тему и её фон? Для активной темы вернётся стандартное оформление.").as_ptr(),i18n::wide_tr("Avello · Мои темы").as_ptr(),MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)
        } != IDYES
        {
            return Ok(());
        }
        fs::remove_file(file).map_err(|_| "Не удалось удалить тему")?;
        if self.prefs.theme_id == id {
            self.act(A::Palette(usize::from(self.prefs.light)));
        }
        if self.prefs.theme_choices.remove(id).is_some() {
            self.dirty = true;
            self.save();
        }
        if dir.join("image.jpg").exists() {
            fs::remove_file(dir.join("image.jpg")).map_err(|_| "Не удалось удалить фон")?;
        }
        let _ = fs::remove_dir(dir);
        self.notify("Тема удалена");
        Ok(())
    }
    fn fetch_theme(&mut self, fetch: impl FnOnce() -> Result<Bundle, String> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.theme_job = Some(rx);
        let hwnd = self.h as usize;
        std::thread::spawn(move || {
            if tx.send(fetch()).is_ok() {
                unsafe {
                    PostMessageW(hwnd as HWND, WM_APP + 9, 0, 0);
                }
            }
        });
        self.notify("Загрузка темы с GitHub…");
    }
    pub fn theme_gallery(&mut self) {
        if self.theme_job.is_some() {
            self.notify("Тема загружается");
            return;
        }
        match unsafe { catalog::open(self.h, &self.prefs) } {
            catalog::Choice::Close => {}
            catalog::Choice::Library => self.local_themes(),
            catalog::Choice::Pick(card) => {
                if let Some(file) = card.installed() {
                    if let Err(e) = local(&file).and_then(|b| self.install_theme(b)) {
                        self.notify(&e)
                    }
                } else {
                    self.fetch_theme(move || card.download());
                }
            }
        }
    }
    fn local_themes(&mut self) {
        let entries = installed();
        // Keep older packages installed. Show which one is active and distinguish
        // revisions with the same name, including legacy and artwork-free versions.
        let mut labels = Vec::with_capacity(entries.len());
        let mut start = 0;
        while start < entries.len() {
            let name = &entries[start].0.name;
            let end = start + entries[start..].iter().take_while(|(t, _)| t.name == *name).count();
            for (i, (theme, path)) in entries[start..end].iter().enumerate() {
                let active = path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str())
                    == Some(self.prefs.theme_id.as_str());
                let mark = if active { "✓  " } else { "" };
                let mut label = format!("{mark}{name}");
                if end - start > 1 {
                    let variant = if theme.style.is_none() { "классика" }
                        else if theme.image.is_empty() { "без фона" } else { "с фоном" };
                    label.push_str(&format!("  ·  {}  {variant}", i+1));
                }
                labels.push(label);
            }
            start = end;
        }
        let base_labels: Vec<String> = (0..6)
            .map(|idx| {
                let active =
                    self.prefs.theme_id.is_empty() && design::theme_index(&self.prefs) == idx;
                let mark = if active { "✓  " } else { "" };
                format!("{mark}{}", design::THEMES[idx].0)
            })
            .collect();
        let mut items: Vec<_> = base_labels
            .iter()
            .enumerate()
            .map(|(i, label)| (label.as_str(), A::Palette(i)))
            .collect();
        if !labels.is_empty() {
            items.push(("", A::None));
            items.extend(
                labels
                    .iter()
                    .enumerate()
                    .map(|(i, label)| (label.as_str(), A::Item(i))),
            );
        }
        items.extend([
            ("", A::None),
            ("Открыть редактор тем…", A::Option(51)),
            ("Из файла .json…", A::Item(usize::MAX - 1)),
            ("С GitHub…", A::Item(usize::MAX)),
        ]);
        let i = match actions::choose(self.h, &items) {
            A::Palette(idx) => {
                self.act(A::Palette(idx));
                return;
            }
            A::Option(51) => {
                self.open_theme_editor();
                return;
            }
            A::Item(i) => i,
            _ => return,
        };
        if i == usize::MAX {
            let initial = &self.site_tab().url;
            let Some(link) = extensions::theme_link(
                self.h,
                &self.prefs,
                raw_path(initial).map(|_| initial.as_str()),
            ) else {
                return;
            };
            let Some(p) = raw_path(&link) else {
                self.notify("Нужна ссылка GitHub на файл .json");
                return;
            };
            self.fetch_theme(move || remote(&p));
            return;
        }
        let file = if let Some((_, file)) = entries.get(i) {
            match actions::choose(
                self.h,
                &[("Примерить", A::Item(1)), ("Удалить тему…", A::Item(2))],
            ) {
                A::Item(1) => file.clone(),
                A::Item(2) => {
                    if let Err(e) = self.remove_theme(file) {
                        self.notify(&e)
                    }
                    return;
                }
                _ => return,
            }
        } else {
            let Some(p) =
                transfer::pick_open_file(self.h, "Тема Avello\0*.json\0\0", "Выберите тему")
            else {
                return;
            };
            p
        };
        if let Err(err) = local(&file).and_then(|b| self.install_theme(b)) {
            self.notify(&err)
        }
    }
    pub fn theme_ready(&mut self) {
        let Some(rx) = self.theme_job.take() else {
            return;
        };
        let res = rx
            .try_recv()
            .unwrap_or_else(|_| Err("Ошибка загрузки темы".into()));
        if let Err(err) = res.and_then(|b| self.install_theme(b)) {
            self.notify(&err)
        }
    }
    pub fn open_theme_editor(&mut self) {
        editor::open(self);
    }
    fn install_theme(&mut self, Bundle { mut theme, data }: Bundle) -> Result<(), String> {
        let mut prefs = self.prefs.clone();
        if !theme.image.is_empty() { theme.image = "image.jpg".into(); }
        prefs.select_package(&theme, theme.package_id(&data)?.0);
        let mut pixels = vec![];
        if !theme.image.is_empty() {
            if !(data.starts_with(&[255, 216, 255]) || data.starts_with(b"\x89PNG\r\n\x1a\n")) {
                return Err("Нужен файл JPEG или PNG".into());
            }
            let temp = path().join("theme-preview.tmp");
            fs::write(&temp, &data).map_err(|_| "Ошибка записи темы")?;
            let decoded = start::decode(&temp);
            let _ = fs::remove_file(temp);
            pixels = start::effects(decoded.ok_or("Некорректная картинка")?, &prefs);
        }
        if !unsafe { preview::show(self, &mut prefs, &mut pixels) } {
            return Ok(());
        }
        self.save_and_apply_bundle(Bundle { theme, data }, pixels)?;
        if !self.dirty {
            self.notify("Тема применена");
        }
        Ok(())
    }
    pub(crate) fn save_and_apply_bundle(
        &mut self,
        Bundle { mut theme, data }: Bundle,
        pixels: Vec<u32>,
    ) -> Result<(), String> {
        let mut prefs = self.prefs.clone();
        if !data.is_empty() {
            theme.image = "image.jpg".into();
        }
        let (id, json) = theme.package_id(&data)?;
        let folder = root().join(&id);
        fs::create_dir_all(&folder).map_err(|_| "Не удалось создать папку темы")?;
        if !data.is_empty() {
            fs::write(folder.join("image.jpg"), data).map_err(|_| "Ошибка записи фона")?;
        }
        fs::write(folder.join("theme.json"), json).map_err(|_| "Ошибка сохранения темы")?;
        prefs.select_package(&theme, id);
        let old = self.active_colors();
        self.prefs = prefs;
        self.settings_cache = None;
        paint::release_studio_layers();
        self.layout(true);
        self.scene = pixels;
        self.motion.start_theme(self.h, self.prefs.motion, old);
        self.theme();
        self.dirty = true;
        self.save();
        self.redraw();
        Ok(())
    }
}

#[test]
fn theme_sources() {
    assert_eq!(
        raw_path("https://github.com/iDominiqe/Avello/blob/main/Themes/coast.json").as_deref(),
        Some("/iDominiqe/Avello/main/Themes/coast.json")
    );
    assert!(raw_path("https://github.com.example/a/b/blob/main/theme.json").is_none());
    assert!(parse(br#"{"name":"a","image":"../a.jpg","palette":0,"accent":2}"#).is_err());
    assert!(parse(br#"{"name":"a","script":"evil","palette":0,"accent":2}"#).is_err());
    for name in [
        "cyber-light",
        "cyber-dark",
        "coast",
        "valley",
        "room",
        "office",
        "gaming",
    ] {
        let file = PathBuf::from(format!("Themes/{name}.json"));
        let b = local(&file).unwrap();
        if name == "room" {
            assert_eq!(b.theme.ui_palette(), design::ROOM);
            assert_eq!(b.theme.palette, 1);
        }
        if !b.data.is_empty() {
            assert_eq!(
                start::decode(&file.with_file_name(b.theme.image))
                    .unwrap()
                    .len(),
                landscape::W * landscape::H
            );
        }
    }
}
