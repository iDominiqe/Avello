use super::*;
use base64::prelude::*;
const BASE: &str = "/iDominiqe/Avello/refs/heads/codex/themes/Themes";
const LIMIT: usize = 1024 * 1024;
const PAGE: usize = 6;
pub(super) enum Choice {
    Close,
    Library,
    Native(usize),
    Pick(Card),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Card {
    theme: Theme,
    sha256: String,
    size: usize,
    preview: String,
}
fn fetch(file: &str, max: usize) -> Result<Vec<u8>, String> {
    updater::winhttp_get(
        "raw.githubusercontent.com",
        &format!("{BASE}/{file}"),
        None,
        false,
        max,
    )
}
impl Card {
    fn id(&self) -> String {
        let mut normalized = self.theme.clone();
        if self.size > 0 {
            normalized.image = "image.jpg".into();
        }
        let mut key = serde_json::to_vec(&normalized).unwrap();
        if self.size > 0 {
            key.extend(self.sha256.as_bytes())
        } else {
            key.extend(updater::sha256_hex(&[]).as_bytes())
        }
        updater::sha256_hex(&key)
    }
    pub(super) fn installed(&self) -> Option<PathBuf> {
        let folder = root().join(self.id());
        let file = folder.join("theme.json");
        (file.is_file() && (self.size == 0 || folder.join("image.jpg").is_file())).then_some(file)
    }
    pub(super) fn download(self) -> Result<Bundle, String> {
        let data = if self.size == 0 {
            vec![]
        } else {
            let bytes = fetch(&self.theme.image, self.size)?;
            if bytes.len() != self.size || updater::sha256_hex(&bytes) != self.sha256 {
                return Err("Файл темы изменился. Обновите галерею".into());
            }
            bytes
        };
        Ok(Bundle {
            theme: self.theme,
            data,
        })
    }
}
fn parse_catalog(bytes: &[u8]) -> Option<Vec<Card>> {
    if bytes.len() > LIMIT {
        return None;
    }
    let cards: Vec<Card> = serde_json::from_slice(bytes).ok()?;
    if cards.is_empty() || cards.len() > 48 {
        return None;
    }
    for c in &cards {
        parse(&serde_json::to_vec(&c.theme).ok()?).ok()?;
        if c.theme.image.is_empty() {
            if c.size != 0 || !c.preview.is_empty() || !c.sha256.is_empty() {
                return None;
            }
        } else if !(1..=MAX).contains(&c.size)
            || !valid_id(&c.sha256)
            || c.preview.len() > 100_000
            || !BASE64_STANDARD
                .decode(&c.preview)
                .ok()?
                .starts_with(&[255, 216, 255])
        {
            return None;
        }
    }
    Some(cards)
}
type Listing = (Vec<Card>, &'static str);
fn load(refresh: bool) -> Listing {
    let cache = root().join("catalog-v2.json");
    let metadata = fs::metadata(&cache)
        .ok()
        .filter(|m| m.len() <= LIMIT as u64);
    let cached = metadata
        .as_ref()
        .and_then(|_| parse_catalog(&fs::read(&cache).ok()?));
    let fresh = metadata
        .and_then(|m| m.modified().ok()?.elapsed().ok())
        .is_some_and(|age| age.as_secs() < 21600);
    if !refresh && fresh {
        if let Some(items) = cached {
            return (items, "Галерея тем   ·   Сохранённые превью");
        }
    }
    if let Ok(bytes) = fetch("catalog-v2.json", LIMIT) {
        if let Some(items) = parse_catalog(&bytes) {
            let _ = fs::create_dir_all(root());
            let _ = fs::write(cache, bytes);
            return (items, "Галерея тем   ·   GitHub");
        }
    }
    match cached {
        Some(items) => (items, "GitHub недоступен  /  Сохранённые превью"),
        None => (
            vec![],
            "Каталог недоступен. Проверьте подключение или откройте «Мои темы».",
        ),
    }
}
struct Gallery {
    cards: Vec<Card>,
    page: usize,
    status: &'static str,
    result: usize,
    rx: Option<mpsc::Receiver<Listing>>,
    scale: f32,
    colors: design::Colors,
    thumbs: Vec<Vec<u32>>,
    active: String,
    font: HFONT,
}
impl Gallery {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
    unsafe fn request(&mut self, h: HWND, refresh: bool) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = "Получаем превью с GitHub…";
        EnableWindow(GetDlgItem(h, 3), 0);
        std::thread::spawn(move || {
            let _ = tx.send(load(refresh));
        });
        SetTimer(h, 1, 80, None);
        InvalidateRect(h, null(), 0);
    }
    unsafe fn populate(&mut self, h: HWND) {
        self.thumbs.clear();
        let existing = installed();
        let tmp = path().join(format!("gallery-{}.tmp", std::process::id()));
        for i in 0..PAGE {
            let button = GetDlgItem(h, 10 + i as i32);
            let Some(card) = self.cards.get(self.page * PAGE + i) else {
                ShowWindow(button, SW_HIDE);
                continue;
            };
            let mut pixels = vec![];
            if !card.preview.is_empty() {
                if let Ok(bytes) = BASE64_STANDARD.decode(&card.preview) {
                    if fs::write(&tmp, bytes).is_ok() {
                        pixels = start::decode_size(&tmp, 384, 216).unwrap_or_default();
                        let _ = fs::remove_file(&tmp);
                        for p in &mut pixels {
                            *p = landscape::mix(*p, 0x060b17, card.theme.dim as f32 / 100.);
                        }
                    }
                }
            }
            self.thumbs.push(pixels);
            let label = if card.id() == self.active {
                "Текущая тема".into()
            } else if card.installed().is_some() {
                "Открыть".into()
            } else if existing.iter().any(|(t, _)| t.name == card.theme.name) {
                "Обновить…".into()
            } else if card.size == 0 {
                "Применить…".into()
            } else {
                format!("Скачать  ·  {} КБ", card.size.div_ceil(1024))
            };
            SetWindowTextW(button, wide(&label).as_ptr());
            ShowWindow(button, SW_SHOWNA);
        }
        EnableWindow(GetDlgItem(h, 4), (self.page > 0) as i32);
        EnableWindow(
            GetDlgItem(h, 5),
            ((self.page + 1) * PAGE < self.cards.len()) as i32,
        );
        InvalidateRect(h, null(), 0);
    }
    unsafe fn paint(&self, h: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let saved = SaveDC(dc);
        let px = |x| self.px(x);
        let c = self.colors;
        let brush = GetStockObject(DC_BRUSH);
        SelectObject(dc, brush);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, self.font);
        let panel = |x, y, w, ht, r, color| {
            SetDCBrushColor(dc, rgb(color));
            RoundRect(dc, px(x), px(y), px(x + w), px(y + ht), px(r), px(r));
        };
        let label = |x, y, w, ht, s: &str, color| {
            SetTextColor(dc, rgb(color));
            let mut rect = RECT {
                left: px(x),
                top: px(y),
                right: px(x + w),
                bottom: px(y + ht),
            };
            DrawTextW(
                dc,
                i18n::wide_tr(s).as_ptr(),
                -1,
                &mut rect,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        };
        panel(0, 0, 870, 620, 0, c.base);
        label(20, 8, 690, 30, self.status, c.ink);
        SetStretchBltMode(dc, HALFTONE as i32);
        for (i, pixels) in self.thumbs.iter().enumerate() {
            let card = &self.cards[self.page * PAGE + i];
            let t = &card.theme;
            let mut p = Prefs::default();
            t.configure(&mut p);
            let tc = design::colors(&p);
            let x = 20 + (i % 3) as i32 * 276;
            let y = 48 + (i / 3) as i32 * 240;
            panel(x, y, 264, 230, 14, c.field);
            panel(x + 8, y + 8, 248, 154, 8, tc.base);
            panel(x + 14, y + 11, 74, 14, 4, tc.field);
            panel(x + 16, y + 23, 70, 2, 0, tc.accent);
            if !pixels.is_empty() {
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 384,
                    biHeight: -216,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                };
                StretchDIBits(
                    dc,
                    px(x + 8),
                    px(y + 27),
                    px(248),
                    px(135),
                    0,
                    0,
                    384,
                    216,
                    pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
            if p.room() {
                panel(x + 99, y + 46, 66, 35, 2, 0x62438f);
                panel(x + 100, y + 47, 64, 33, 2, 0xfff8ff);
                panel(x + 101, y + 48, 62, 6, 0, 0xffa5d7);
                label(x + 112, y + 53, 48, 24, "12:00", tc.ink);
                panel(x + 70, y + 84, 124, 20, 4, 0xf760b0);
            }
            let cyber = design::cyber(&p);
            let mid = x + if cyber { 83 } else { 132 };
            panel(
                mid - 60,
                y + 86,
                120,
                16,
                if cyber || p.room() { 2 } else { 16 },
                tc.field,
            );
            if !p.room() && !cyber {
                label(
                    mid - 18,
                    y + 51,
                    60,
                    30,
                    "12:00",
                    tc.ink,
                );
            }
            panel(mid - 54, y + 91, 6, 6, 6, tc.accent);
            for k in 0..4 {
                panel(mid - 34 + k * 19, y + 109, 12, 12, 4, tc.field)
            }
            panel(x + 12, y + 172, 5, 14, 2, tc.accent);
            label(x + 24, y + 164, 220, 28, &t.name, c.ink);
            if card.id() == self.active {
                label(x + 236, y + 164, 25, 28, "✓", c.accent);
            }
        }
        label(
            20,
            522,
            810,
            27,
            "Откройте тему, чтобы примерить её на новой вкладке и в настройках.",
            c.dim,
        );
        if !self.cards.is_empty() {
            label(
                716,
                554,
                65,
                32,
                &format!("{} / {}", self.page + 1, self.cards.len().div_ceil(PAGE)),
                c.ink,
            );
        }
        RestoreDC(dc, saved);
        EndPaint(h, &ps);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            (*(l as *const CREATESTRUCTW)).lpCreateParams as isize,
        );
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Gallery;
    if !ptr.is_null() {
        match m {
            WM_DRAWITEM => return button_face(l, (*ptr).colors, (*ptr).font, false, 0),
            WM_ERASEBKGND => return 1,
            WM_TIMER if w == 1 => {
                let state = &mut *ptr;
                if let Some(rx) = &state.rx {
                    let (items, status) = match rx.try_recv() {
                        Ok(v) => v,
                        Err(mpsc::TryRecvError::Empty) => return 0,
                        _ => (vec![], "Ошибка загрузки"),
                    };
                    KillTimer(h, 1);
                    state.rx = None;
                    state.cards = items;
                    state.status = status;
                    state.page = 0;
                    state.populate(h);
                    EnableWindow(GetDlgItem(h, 3), 1);
                }
                return 0;
            }
            WM_PAINT => {
                (*ptr).paint(h);
                return 0;
            }
            WM_CLOSE => {
                (*ptr).result = 2;
                return 0;
            }
            WM_COMMAND if w >> 16 == 0 => {
                let s = &mut *ptr;
                match w & 65535 {
                    2 | 6..=8 | 10..=15 => s.result = w & 65535,
                    3 if s.rx.is_none() => s.request(h, true),
                    4 if s.page > 0 => {
                        s.page -= 1;
                        s.populate(h)
                    }
                    5 if (s.page + 1) * PAGE < s.cards.len() => {
                        s.page += 1;
                        s.populate(h)
                    }
                    _ => {}
                }
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(h, m, w, l)
}
pub(super) unsafe fn open(parent: HWND, prefs: &Prefs) -> Choice {
    let instance = GetModuleHandleW(null());
    let cls = wide("AvelloOnlineGallery");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: cls.as_ptr(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        ..Default::default()
    });
    let mut r = RECT::default();
    GetWindowRect(parent, &mut r);
    let scale = (GetDpiForWindow(parent) as f32 / 96.)
        .min((r.right - r.left) as f32 / 880.)
        .min((r.bottom - r.top) as f32 / 660.)
        .max(0.6);
    let px = |v: i32| (v as f32 * scale).round() as i32;
    let mut state = Gallery {
        cards: vec![],
        thumbs: vec![],
        page: 0,
        status: "",
        result: 0,
        rx: None,
        scale,
        colors: design::colors(prefs),
        active: prefs.theme_id.clone(),
        font: paint::font(px(15), 500, "Segoe UI"),
    };
    let h = CreateWindowExW(
        WS_EX_DLGMODALFRAME,
        cls.as_ptr(),
        i18n::wide_tr("Avello Studio   /   Галерея тем").as_ptr(),
        WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
        (r.left + r.right - px(864)) / 2,
        (r.top + r.bottom - px(644)) / 2,
        px(864),
        px(644),
        parent,
        null_mut(),
        instance,
        (&mut state as *mut Gallery).cast(),
    );
    if h.is_null() {
        DeleteObject(state.font);
        return Choice::Library;
    }
    design::apply_dwm(h, prefs.light, state.colors.base);
    let button = |id: usize, title: &str, x, y, width, show: bool| {
        let b = CreateWindowExW(
            0,
            wide("BUTTON").as_ptr(),
            i18n::wide_tr(title).as_ptr(),
            WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32 | if show { WS_VISIBLE } else { 0 },
            px(x),
            px(y),
            px(width),
            px(30),
            h,
            id as HMENU,
            instance,
            null(),
        );
        SendMessageW(b, WM_SETFONT, state.font as usize, 1);
    };
    for i in 0..6 {
        button(
            10 + i,
            "",
            32 + (i % 3) as i32 * 276,
            240 + (i / 3) as i32 * 240,
            240,
            false,
        );
    }
    button(6, "Мои темы и импорт…", 20, 555, 200, true);
    button(7, "Native Dark", 252, 555, 132, true);
    button(8, "Native Light", 394, 555, 132, true);
    button(3, "Обновить", 722, 8, 114, true);
    button(4, "‹", 648, 555, 50, true);
    button(5, "›", 786, 555, 50, true);
    EnableWindow(GetDlgItem(h, 4), 0);
    EnableWindow(GetDlgItem(h, 5), 0);
    state.request(h, false);
    EnableWindow(parent, 0);
    ShowWindow(h, SW_SHOW);
    let mut msg = MSG::default();
    #[allow(clippy::while_immutable_condition)] // Mutated via GWLP_USERDATA in DispatchMessageW
    while state.result == 0 {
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
    DeleteObject(state.font);
    match state.result {
        6 => Choice::Library,
        7 | 8 => Choice::Native(state.result - 7),
        10..=15 => state
            .cards
            .into_iter()
            .nth(state.page * PAGE + state.result - 10)
            .map_or(Choice::Close, Choice::Pick),
        _ => Choice::Close,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires a checkout of codex/themes in AVELLO_THEME_CATALOG"]
    fn published_assets() {
        let dir = PathBuf::from(std::env::var_os("AVELLO_THEME_CATALOG").unwrap());
        let items = parse_catalog(&fs::read(dir.join("catalog-v2.json")).unwrap()).unwrap();
        assert!(items.len() >= 7);
        for card in items {
            let t = &card.theme;
            assert!(t.style.is_some());
            let mut p = Prefs::default();
            t.configure(&mut p);
            assert_eq!(design::colors(&p), t.style.unwrap().palette());
            assert_eq!(p.theme_name(), t.name);
            if !t.image.is_empty() {
                let image = fs::read(dir.join(&t.image)).unwrap();
                assert_eq!(card.size, image.len());
                assert_eq!(card.sha256, updater::sha256_hex(&image));
            }
            assert!(valid_id(&card.id()));
        }
    }
    #[test]
    fn gallery_assets() {
        let bytes = fs::read("Themes/catalog.json").unwrap();
        let items = parse_catalog(&bytes).unwrap();
        assert_eq!(items.len(), 6);
        for item in items {
            if item.size > 0 {
                let data = fs::read(PathBuf::from("Themes").join(&item.theme.image)).unwrap();
                assert_eq!(item.size, data.len());
                assert_eq!(item.sha256, updater::sha256_hex(&data));
            }
        }
        assert!(parse_catalog(&vec![0; LIMIT + 1]).is_none());
        assert!(parse_catalog(
            &String::from_utf8(bytes)
                .unwrap()
                .replace("cyber-dark.jpg", "../bad.jpg")
                .into_bytes()
        )
        .is_none());
    }
    #[test]
    #[ignore = "Live GitHub integration"]
    fn github_gallery() {
        let items = parse_catalog(&fetch("catalog-v2.json", LIMIT).unwrap()).unwrap();
        assert!(items.iter().any(|c| c.theme.name == "Avello Vision"));
        for c in items {
            c.download().unwrap();
        }
    }
}
