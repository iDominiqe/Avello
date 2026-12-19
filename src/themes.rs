mod catalog;
use super::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path, sync::mpsc};
pub const IMPORTED: usize = start::CUSTOM + 1;
pub type Job = mpsc::Receiver<Result<Bundle, String>>;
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
}
impl Theme {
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
fn installed() -> Vec<(Theme, PathBuf)> {
    let mut entries = vec![];
    if let Ok(files) = fs::read_dir(root()) {
        for file in files.flatten() {
            let p = file.path().join("theme.json");
            if valid_id(&file.file_name().to_string_lossy())
                && fs::metadata(&p).is_ok_and(|m| m.len() <= 8192)
            {
                if let Some(t) = fs::read(&p).ok().and_then(|b| parse(&b).ok()) {
                    entries.push((t, p));
                }
            }
        }
    }
    entries.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    entries
}
impl Browser {
    pub fn cyber_preset(&mut self, light: bool) {
        let palette = if light { 6 } else { 7 };
        if let Some((_, file)) = installed().into_iter().find(|(t, _)| t.palette == palette) {
            if let Err(err) = local(&file).and_then(|b| self.install_theme(b)) {
                self.notify(&err)
            }
        } else {
            self.theme_gallery();
        }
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
        let mut items: Vec<_> = entries
            .iter()
            .enumerate()
            .map(|(i, (t, _))| (t.name.as_str(), A::Item(i)))
            .collect();
        items.extend([
            ("", A::None),
            ("Из файла .json…", A::Item(usize::MAX - 1)),
            ("С GitHub…", A::Item(usize::MAX)),
        ]);
        let A::Item(i) = actions::choose(self.h, &items) else {
            return;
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
            file.clone()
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
    fn install_theme(&mut self, Bundle { mut theme, data }: Bundle) -> Result<(), String> {
        let mut prefs = self.prefs.clone();
        prefs.palette = theme.ui_palette();
        prefs.light = design::THEMES[prefs.palette].6;
        prefs.accent = theme.accent;
        prefs.dim_percent = theme.dim;
        prefs.blur_radius = 0;
        prefs.wallpaper = start::PLAIN;
        prefs.theme_id.clear();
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
            prefs.wallpaper = IMPORTED;
            theme.image = "image.jpg".into();
        }
        if !unsafe { preview(self.h, &theme.name, &prefs, &pixels) } {
            return Ok(());
        }
        let json = serde_json::to_vec(&theme).map_err(|_| "Ошибка темы")?;
        let id =
            updater::sha256_hex(&[json.as_slice(), updater::sha256_hex(&data).as_bytes()].concat());
        let folder = root().join(&id);
        fs::create_dir_all(&folder).map_err(|_| "Не удалось создать папку темы")?;
        if !data.is_empty() {
            fs::write(folder.join("image.jpg"), data).map_err(|_| "Ошибка записи фона")?;
        }
        fs::write(folder.join("theme.json"), json).map_err(|_| "Ошибка сохранения темы")?;
        prefs.theme_id = id;
        let old = self.active_colors();
        self.prefs = prefs;
        self.scene = pixels;
        self.motion.start_theme(self.h, self.prefs.motion, old);
        self.theme();
        self.dirty = true;
        self.save();
        self.redraw();
        self.notify("Тема применена");
        Ok(())
    }
}

unsafe fn preview(parent: HWND, name: &str, p: &Prefs, pixels: &[u32]) -> bool {
    let instance = GetModuleHandleW(null());
    let cls = wide("AvelloThemePreview");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(preview_proc),
        hInstance: instance,
        lpszClassName: cls.as_ptr(),
        ..Default::default()
    });
    let mut rect = RECT::default();
    GetWindowRect(parent, &mut rect);
    let scale = (GetDpiForWindow(parent) as f32 / 96.)
        .min((rect.right - rect.left) as f32 / 560.)
        .min((rect.bottom - rect.top) as f32 / 425.)
        .max(0.65);
    let px = |v: i32| (v as f32 * scale).round() as i32;
    let mut state = Preview {
        cyber: design::cyber(p),
        palette: design::colors(p),
        pixels,
        choice: 0,
    };
    let h = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        wide(&format!("Предпросмотр · {name}")).as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        (rect.left + rect.right - px(530)) / 2,
        (rect.top + rect.bottom - px(400)) / 2,
        px(530),
        px(400),
        parent,
        null_mut(),
        instance,
        (&mut state as *mut Preview).cast(),
    );
    if h.is_null() {
        return false;
    }
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    let font = paint::font(px(14), 500, "Segoe UI");
    for (id, title, x) in [
        (1, "Применить", r.right - px(250)),
        (2, "Отмена", r.right - px(126)),
    ] {
        let button = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            wide(title).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP,
            x,
            r.bottom - px(45),
            px(112),
            px(32),
            h,
            id as HMENU,
            instance,
            null(),
        );
        SendMessageW(button, WM_SETFONT, font as usize, 1);
    }
    EnableWindow(parent, 0);
    ShowWindow(h, SW_SHOW);
    let mut msg = MSG::default();
    while state.choice == 0 {
        if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
            PostQuitMessage(msg.wParam as i32);
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam == 27 {
            break;
        }
        if IsDialogMessageW(h, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    EnableWindow(parent, 1);
    SetActiveWindow(parent);
    DestroyWindow(h);
    DeleteObject(font);
    state.choice == 1
}
struct Preview<'a> {
    cyber: bool,
    palette: design::Colors,
    pixels: &'a [u32],
    choice: usize,
}
unsafe extern "system" fn preview_proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            (*(l as *const CREATESTRUCTW)).lpCreateParams as isize,
        );
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Preview;
    if !ptr.is_null() {
        if m == WM_COMMAND && matches!(w & 65535, 1 | 2) {
            (*ptr).choice = w & 65535;
            return 0;
        }
        if m == WM_CLOSE {
            (*ptr).choice = 2;
            return 0;
        }
        if m == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            let c = (*ptr).palette;
            let cyber = (*ptr).cyber;
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, rgb(c.base));
            FillRect(dc, &r, brush);
            let width = r.right;
            let height = r.bottom * 72 / 100;
            let top = r.bottom / 8;
            let pixels = (*ptr).pixels;
            if pixels.len() == landscape::W * landscape::H {
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: landscape::W as i32,
                    biHeight: -(landscape::H as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                };
                SetStretchBltMode(dc, HALFTONE as i32);
                StretchDIBits(
                    dc,
                    0,
                    top,
                    width,
                    height,
                    0,
                    0,
                    landscape::W as i32,
                    landscape::H as i32,
                    pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
            SelectObject(dc, brush);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, rgb(c.field));
            RoundRect(dc, 10, 5, width / 3, top - 4, 8, 8);
            let mid = if cyber { width * 3 / 10 } else { width / 2 };
            RoundRect(
                dc,
                mid - width / 4,
                top + height / 2 - 14,
                mid + width / 4,
                top + height / 2 + 14,
                if cyber { 2 } else { 26 },
                if cyber { 2 } else { 26 },
            );
            SetDCBrushColor(dc, rgb(c.accent));
            RoundRect(dc, 16, top - 5, width / 3 - 6, top - 2, 2, 2);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, rgb(c.ink));
            let f = paint::font((top / 3).max(11), 500, "Segoe UI");
            let old = SelectObject(dc, f);
            let mut tab = RECT {
                left: 10,
                top: 4,
                right: width / 3,
                bottom: top - 5,
            };
            DrawTextW(
                dc,
                wide("Avello").as_ptr(),
                -1,
                &mut tab,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER,
            );
            if cyber {
                let mut brand = RECT {
                    left: mid - width / 4,
                    top: top + height / 2 - 50,
                    right: mid + width / 4,
                    bottom: top + height / 2 - 17,
                };
                DrawTextW(
                    dc,
                    wide("AV / 06    +    CYBER").as_ptr(),
                    -1,
                    &mut brand,
                    DT_SINGLELINE | DT_VCENTER,
                );
            }
            let mut search = RECT {
                left: mid - width / 4,
                top,
                right: mid + width / 4,
                bottom: top + height,
            };
            DrawTextW(
                dc,
                wide("Поиск или адрес сайта").as_ptr(),
                -1,
                &mut search,
                DT_SINGLELINE | DT_CENTER | DT_VCENTER,
            );
            SelectObject(dc, old);
            DeleteObject(f);
            EndPaint(h, &ps);
            return 0;
        }
    }
    DefWindowProcW(h, m, w, l)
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
