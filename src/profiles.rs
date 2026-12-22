use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Once, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const REGISTRY_FILE: &str = "profiles.json";

pub const ICONS: [(&str, &str); 6] = [
    ("Профиль", "\u{e77b}"),
    ("Работа", "\u{e821}"),
    ("Учёба", "\u{e7be}"),
    ("Звезда", "\u{e734}"),
    ("Игры", "\u{e7fc}"),
    ("Защита", "\u{e83d}"),
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
    pub color: usize,
    pub icon: usize,
    pub created: u64,
}

impl Default for ProfileEntry {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Основной".into(),
            color: 0,
            icon: 0,
            created: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Registry {
    pub active: String,
    pub next_id: u64,
    pub items: Vec<ProfileEntry>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            active: "default".into(),
            next_id: 2,
            items: vec![ProfileEntry::default()],
        }
    }
}

#[derive(Clone, Debug)]
pub struct ActiveContext {
    pub root: PathBuf,
    pub id: String,
    pub dir: PathBuf,
    pub guest: bool,
    pub incognito: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileRow {
    Create,
    Incognito,
    Guest,
    Section(&'static str),
    Entry(usize),
    Status(String),
}

pub struct Manager {
    pub registry: Registry,
    pub current_id: String,
    pub guest: bool,
    pub incognito: bool,
}

impl Manager {
    pub fn new(ctx: &ActiveContext) -> Self {
        Self {
            registry: Registry::load(&ctx.root),
            current_id: ctx.id.clone(),
            guest: ctx.guest,
            incognito: ctx.incognito,
        }
    }
}

static ACTIVE: OnceLock<ActiveContext> = OnceLock::new();

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn avatar_color(color_idx: usize, light: bool) -> u32 {
    design::colors(&Prefs {
        light,
        accent: color_idx % design::ACCENTS,
        ..Default::default()
    })
    .accent
}

pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && id != "guest"
        && id != "incognito"
}

pub fn root_dir(test_profile: bool) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join(if test_profile {
        "AvelloNative-QA02"
    } else {
        "AvelloNative"
    })
}

pub fn profile_dir(root: &Path, id: &str) -> PathBuf {
    if id == "default" {
        root.to_path_buf()
    } else {
        root.join("Profiles").join(id)
    }
}

pub fn parse_cli<I: IntoIterator<Item = String>>(args: I) -> (Option<String>, bool, bool) {
    let mut requested = None;
    let mut guest = false;
    let mut test_profile = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if arg == "--test-profile" {
            test_profile = true;
        } else if arg == "--guest" {
            guest = true;
        } else if let Some(val) = arg.strip_prefix("--profile=") {
            let v = val.trim().to_ascii_lowercase();
            if is_valid_id(&v) {
                requested = Some(v);
            }
        } else if arg == "--profile" {
            if let Some(val) = iter.next() {
                let v = val.trim().to_ascii_lowercase();
                if is_valid_id(&v) {
                    requested = Some(v);
                }
            }
        }
    }
    (requested, guest, test_profile)
}

/// Initializes the active profile directory once at process startup.
pub fn init_from_args() -> &'static ActiveContext {
    ACTIVE.get_or_init(|| {
        let (requested, guest, test_profile) = parse_cli(std::env::args().skip(1));
        let incognito = std::env::args().skip(1).any(|a| a == "--incognito");
        let root = root_dir(test_profile);
        let _ = fs::create_dir_all(&root);
        let mut reg = Registry::load(&root);
        if guest || incognito {
            let prefix = if incognito {
                "AvelloNative-Incognito"
            } else {
                "AvelloNative-Guest"
            };
            let dir = std::env::temp_dir().join(format!("{prefix}-{}", std::process::id()));
            return ActiveContext {
                root,
                id: if incognito { "incognito" } else { "guest" }.into(),
                dir,
                guest: true,
                incognito,
            };
        }
        let chosen_id = if let Some(req) = requested {
            if reg.items.iter().any(|e| e.id == req) {
                if reg.active != req {
                    reg.active = req.clone();
                    let _ = reg.save(&root);
                }
                req
            } else {
                reg.active.clone()
            }
        } else {
            reg.active.clone()
        };
        let dir = profile_dir(&root, &chosen_id);
        ActiveContext {
            root,
            id: chosen_id,
            dir,
            guest: false,
            incognito: false,
        }
    })
}

pub fn active_dir() -> PathBuf {
    ACTIVE
        .get()
        .map(|c| c.dir.clone())
        .unwrap_or_else(|| root_dir(std::env::args().any(|s| s == "--test-profile")))
}

pub fn active_root() -> PathBuf {
    ACTIVE
        .get()
        .map(|c| c.root.clone())
        .unwrap_or_else(|| root_dir(std::env::args().any(|s| s == "--test-profile")))
}

pub fn cleanup_guest_dir() {
    if let Some(ctx) = ACTIVE.get() {
        if ctx.guest || ctx.incognito {
            for attempt in 0..4 {
                if fs::remove_dir_all(&ctx.dir).is_ok() || !ctx.dir.exists() {
                    break;
                }
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(45));
                }
            }
        }
    }
}

impl Registry {
    pub fn load(root: &Path) -> Self {
        let file = root.join(REGISTRY_FILE);
        let mut reg: Self = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();

        reg.items.retain(|e| is_valid_id(&e.id) && !e.name.trim().is_empty());
        if !reg.items.iter().any(|e| e.id == "default") {
            reg.items.insert(0, ProfileEntry::default());
        }
        let mut max_num = 1u64;
        for e in &mut reg.items {
            e.name = e.name.trim().chars().take(40).collect();
            if e.name.is_empty() {
                e.name = "Профиль".into();
            }
            e.color %= design::ACCENTS;
            e.icon %= ICONS.len();
            if let Some(n) = e.id.strip_prefix("p-").and_then(|s| s.parse::<u64>().ok()) {
                max_num = max_num.max(n);
            }
        }
        if reg.next_id <= max_num {
            reg.next_id = max_num + 1;
        }
        if !reg.items.iter().any(|e| e.id == reg.active) {
            reg.active = "default".into();
        }
        reg
    }

    pub fn save(&self, root: &Path) -> std::io::Result<()> {
        use std::io::Write;
        fs::create_dir_all(root)?;
        let dest = root.join(REGISTRY_FILE);
        let temp = dest.with_extension("tmp");
        let mut out = fs::File::create(&temp)?;
        out.write_all(&serde_json::to_vec(self)?)?;
        out.sync_all()?;
        drop(out);
        fs::rename(temp, dest)
    }

    pub fn create(&mut self, name: String, color: usize, icon: usize) -> ProfileEntry {
        let n = self.next_id.max(2);
        self.next_id = n + 1;
        let entry = ProfileEntry {
            id: format!("p-{n}"),
            name: name.trim().chars().take(40).collect(),
            color: color % design::ACCENTS,
            icon: icon % ICONS.len(),
            created: now_unix(),
        };
        self.items.push(entry.clone());
        entry
    }

    pub fn rename_and_style(
        &mut self,
        id: &str,
        name: String,
        color: usize,
        icon: usize,
    ) -> bool {
        let Some(entry) = self.items.iter_mut().find(|e| e.id == id) else {
            return false;
        };
        entry.name = name.trim().chars().take(40).collect();
        entry.color = color % design::ACCENTS;
        entry.icon = icon % ICONS.len();
        true
    }

    pub fn remove(&mut self, root: &Path, id: &str) -> Result<(), &'static str> {
        if id == "default" || !is_valid_id(id) {
            return Err("Основной профиль нельзя удалить");
        }
        let target = profile_dir(root, id);
        let profiles_root = root.join("Profiles");
        if target.parent() != Some(profiles_root.as_path()) {
            return Err("Некорректный путь профиля");
        }
        if target.exists() {
            fs::remove_dir_all(&target).map_err(|_| "Не удалось удалить папку профиля")?;
        }
        self.items.retain(|e| e.id != id);
        if self.active == id {
            self.active = "default".into();
        }
        Ok(())
    }
}

pub fn is_profile_open(dir: &Path) -> bool {
    let lock = dir.join("instance.lock");
    if !lock.exists() {
        return false;
    }
    fs::OpenOptions::new()
        .write(true)
        .share_mode(0)
        .open(&lock)
        .is_err()
}

pub fn spawn_incognito(url: Option<&str>) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut cmd = Command::new(exe);
    if std::env::args().any(|s| s == "--test-profile") {
        cmd.arg("--test-profile");
    }
    cmd.arg("--incognito");
    if let Some(u) = url.filter(|u| allowed(u)) {
        cmd.arg(u);
    }
    cmd.spawn().map(|_| ())
}

fn spawn_profile(id: Option<&str>, guest: bool) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let mut cmd = Command::new(exe);
    if std::env::args().any(|s| s == "--test-profile") {
        cmd.arg("--test-profile");
    }
    if guest {
        cmd.arg("--guest");
    } else if let Some(id) = id {
        cmd.arg("--profile").arg(id);
    }
    cmd.spawn().map(|_| ())
}

struct ProfileDlgState {
    bg: HBRUSH,
    field_bg: HBRUSH,
    ink: u32,
    dim: u32,
    field: u32,
    font: HFONT,
    edit_name: HWND,
    btn_color: HWND,
    btn_icon: HWND,
    color: usize,
    icon: usize,
    done: bool,
    result: Option<(String, usize, usize)>,
}

const ID_NAME: usize = 101;
const ID_COLOR: usize = 102;
const ID_ICON: usize = 103;

unsafe extern "system" fn profile_dlg_proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        let cs = &*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(h, m, w, l);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut ProfileDlgState;
    if ptr.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let st = &mut *ptr;
    match m {
        WM_CTLCOLORDLG => return st.bg as isize,
        WM_CTLCOLORSTATIC => {
            let dc = w as HDC;
            SetTextColor(dc, rgb(st.dim));
            SetBkMode(dc, TRANSPARENT as i32);
            return st.bg as isize;
        }
        WM_CTLCOLOREDIT => {
            let dc = w as HDC;
            SetTextColor(dc, rgb(st.ink));
            SetBkColor(dc, rgb(st.field));
            return st.field_bg as isize;
        }
        WM_COMMAND => match w & 0xffff {
            ID_COLOR => {
                st.color = (st.color + 1) % design::ACCENTS;
                let text = format!("Цвет: {}", design::ACCENT_NAMES[st.color]);
                SetWindowTextW(st.btn_color, wide(&text).as_ptr());
                return 0;
            }
            ID_ICON => {
                st.icon = (st.icon + 1) % ICONS.len();
                let text = format!("Значок: {}", ICONS[st.icon].0);
                SetWindowTextW(st.btn_icon, wide(&text).as_ptr());
                return 0;
            }
            1 /* IDOK */ => {
                let len = GetWindowTextLengthW(st.edit_name);
                let mut buf = vec![0u16; len.max(0) as usize + 1];
                let n = GetWindowTextW(st.edit_name, buf.as_mut_ptr(), buf.len() as i32);
                let name: String = String::from_utf16_lossy(&buf[..n.max(0) as usize])
                    .trim()
                    .chars()
                    .take(40)
                    .collect();
                if name.is_empty() {
                    MessageBoxW(
                        h,
                        wide("Введите название профиля.").as_ptr(),
                        wide("Avello · Профили").as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                    SetFocus(st.edit_name);
                    return 0;
                }
                st.result = Some((name, st.color, st.icon));
                st.done = true;
                return 0;
            }
            2 /* IDCANCEL */ => {
                st.done = true;
                return 0;
            }
            _ => {}
        },
        WM_CLOSE => {
            st.done = true;
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn prompt_profile(
    parent: HWND,
    prefs: &Prefs,
    existing: Option<&ProfileEntry>,
) -> Option<(String, usize, usize)> {
    static CLASS_ONCE: Once = Once::new();
    let cls = wide("AvelloProfileDialog");
    unsafe {
        let instance = GetModuleHandleW(null());
        CLASS_ONCE.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(profile_dlg_proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: cls.as_ptr(),
                ..Default::default()
            };
            RegisterClassW(&wc);
        });
        let dpi = GetDpiForWindow(parent).max(96) as f32 / 96.0;
        let px = |v: i32| (v as f32 * dpi).round() as i32;
        let c = design::colors(prefs);
        let init_color = existing.map_or(0, |e| e.color % design::ACCENTS);
        let init_icon = existing.map_or(0, |e| e.icon % ICONS.len());
        let mut st = ProfileDlgState {
            bg: CreateSolidBrush(rgb(c.base)),
            field_bg: CreateSolidBrush(rgb(c.field)),
            ink: c.ink,
            dim: c.dim,
            field: c.field,
            font: paint::font(px(14), 400, "Segoe UI"),
            edit_name: null_mut(),
            btn_color: null_mut(),
            btn_icon: null_mut(),
            color: init_color,
            icon: init_icon,
            done: false,
            result: None,
        };
        let dw = px(400);
        let dh = px(230);
        let mut pr = RECT::default();
        GetWindowRect(parent, &mut pr);
        let x = pr.left + ((pr.right - pr.left) - dw) / 2;
        let y = pr.top + ((pr.bottom - pr.top) - dh) / 2;
        let title = if existing.is_some() {
            "Настроить профиль"
        } else {
            "Новый профиль"
        };
        let dlg = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            cls.as_ptr(),
            wide(title).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            dw,
            dh,
            parent,
            null_mut(),
            instance,
            &mut st as *mut ProfileDlgState as _,
        );
        if dlg.is_null() {
            DeleteObject(st.bg);
            DeleteObject(st.field_bg);
            DeleteObject(st.font);
            return None;
        }
        design::apply_dwm(dlg, prefs.light, landscape::mix(c.base, c.accent, 0.28));

        let add_ctrl =
            |class: &str, text: &str, style: u32, cx: i32, cy: i32, cw: i32, ch: i32, id: usize| -> HWND {
                let hwnd = CreateWindowExW(
                    0,
                    wide(class).as_ptr(),
                    wide(text).as_ptr(),
                    WS_CHILD | WS_VISIBLE | style,
                    px(cx),
                    px(cy),
                    px(cw),
                    px(ch),
                    dlg,
                    id as HMENU,
                    instance,
                    null(),
                );
                SendMessageW(hwnd, WM_SETFONT, st.font as usize, 1);
                hwnd
            };

        add_ctrl("STATIC", "Название профиля", 0, 20, 14, 344, 20, 0);
        st.edit_name = add_ctrl(
            "EDIT",
            existing.map_or("", |e| e.name.as_str()),
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            20,
            38,
            344,
            26,
            ID_NAME,
        );
        st.btn_color = add_ctrl(
            "BUTTON",
            &format!("Цвет: {}", design::ACCENT_NAMES[init_color]),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            20,
            78,
            166,
            28,
            ID_COLOR,
        );
        st.btn_icon = add_ctrl(
            "BUTTON",
            &format!("Значок: {}", ICONS[init_icon].0),
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            198,
            78,
            166,
            28,
            ID_ICON,
        );
        add_ctrl(
            "BUTTON",
            if existing.is_some() {
                "Сохранить"
            } else {
                "Создать"
            },
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            172,
            136,
            94,
            30,
            1,
        );
        add_ctrl(
            "BUTTON",
            "Отмена",
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            274,
            136,
            90,
            30,
            2,
        );

        EnableWindow(parent, 0);
        SetFocus(st.edit_name);
        SendMessageW(st.edit_name, EM_SETSEL, 0, -1);

        let mut msg = MSG::default();
        while !st.done && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_QUIT {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if IsDialogMessageW(dlg, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        EnableWindow(parent, 1);
        SetActiveWindow(parent);
        DestroyWindow(dlg);
        DeleteObject(st.bg);
        DeleteObject(st.field_bg);
        DeleteObject(st.font);
        st.result
    }
}

impl Browser {
    pub fn refresh_profiles(&mut self) {
        self.profiles.registry = Registry::load(&active_root());
    }

    pub fn current_profile_entry(&self) -> Option<&ProfileEntry> {
        if self.profiles.guest {
            return None;
        }
        self.profiles
            .registry
            .items
            .iter()
            .find(|e| e.id == self.profiles.current_id)
    }

    pub fn update_window_title(&self) {
        let title = if self.profiles.incognito {
            i18n::tr("Avello Native — Инкогнито").into_owned()
        } else if self.profiles.guest {
            i18n::tr("Avello Native — Гость").into_owned()
        } else if let Some(entry) = self.current_profile_entry() {
            if entry.id == "default" && entry.name == "Основной" {
                "Avello Native".to_string()
            } else {
                format!("Avello Native — {}", entry.name)
            }
        } else {
            "Avello Native".to_string()
        };
        unsafe {
            SetWindowTextW(self.h, wide(&title).as_ptr());
        }
    }

    pub fn profile_rows(&self) -> Vec<ProfileRow> {
        let mut rows = vec![
            ProfileRow::Create,
            ProfileRow::Incognito,
            ProfileRow::Guest,
            ProfileRow::Section("Профили"),
        ];
        for i in 0..self.profiles.registry.items.len() {
            rows.push(ProfileRow::Entry(i));
        }
        let status = if self.profiles.incognito {
            "Режим инкогнито (без сохранения)".into()
        } else if self.profiles.guest {
            "Гостевая сессия (временная)".into()
        } else {
            let name = self
                .current_profile_entry()
                .map_or("Основной", |e| e.name.as_str());
            format!("Профиль: {name}")
        };
        rows.push(ProfileRow::Status(status));
        rows
    }

    pub fn profile_action(&mut self, op: u8) {
        self.refresh_profiles();
        match op {
            0 => {
                let Some((name, color, icon)) = prompt_profile(self.h, &self.prefs, None) else {
                    return;
                };
                let created = self.profiles.registry.create(name, color, icon);
                if self.profiles.registry.save(&active_root()).is_err() {
                    self.notify("Ошибка сохранения profiles.json");
                    return;
                }
                if spawn_profile(Some(&created.id), false).is_ok() {
                    self.notify(&format!("Профиль создан: {}", created.name));
                } else {
                    self.notify("Профиль создан, но не удалось открыть окно");
                }
            }
            1 => {
                if spawn_profile(None, true).is_ok() {
                    self.notify("Открыто гостевое окно");
                } else {
                    self.notify("Не удалось открыть гостевое окно");
                }
            }
            _ => {}
        }
    }

    pub fn profile_item_action(&mut self, index: usize, op: u8) {
        let Some(entry) = self.profiles.registry.items.get(index).cloned() else {
            return;
        };
        let root = active_root();
        let is_current = !self.profiles.guest && entry.id == self.profiles.current_id;
        let is_open = is_current || is_profile_open(&profile_dir(&root, &entry.id));

        match op {
            0 => {
                if !is_current && !is_open {
                    self.profile_item_action(index, 1);
                } else {
                    self.profile_item_action(index, 2);
                }
            }
            1 => {
                if is_open {
                    self.notify("Этот профиль уже открыт");
                    return;
                }
                if spawn_profile(Some(&entry.id), false).is_ok() {
                    self.notify(&format!("Открыт профиль: {}", entry.name));
                } else {
                    self.notify("Не удалось запустить окно профиля");
                }
            }
            2 => {
                let open_act = if !is_open {
                    A::ProfileItem(index, 1)
                } else {
                    A::None
                };
                let switch_act = if !is_open && !is_current {
                    A::ProfileItem(index, 3)
                } else {
                    A::None
                };
                let del_act = if entry.id != "default" && !is_open {
                    A::ProfileItem(index, 5)
                } else {
                    A::None
                };
                let picked = actions::choose(
                    self.h,
                    &[
                        ("Открыть в новом окне", open_act),
                        ("Переключиться", switch_act),
                        ("Настроить / переименовать…", A::ProfileItem(index, 4)),
                        ("", A::None),
                        ("Удалить профиль…", del_act),
                    ],
                );
                self.act(picked);
            }
            3 => {
                if is_open || is_current {
                    self.notify("Профиль уже открыт в другом окне");
                    return;
                }
                self.profiles.registry.active = entry.id.clone();
                if self.profiles.registry.save(&root).is_err() {
                    self.notify("Ошибка записи profiles.json");
                    return;
                }
                if spawn_profile(Some(&entry.id), false).is_ok() {
                    self.dirty = true;
                    self.save();
                    unsafe {
                        PostQuitMessage(0);
                    }
                } else {
                    self.notify("Не удалось переключить профиль");
                }
            }
            4 => {
                let Some((name, color, icon)) = prompt_profile(self.h, &self.prefs, Some(&entry))
                else {
                    return;
                };
                self.profiles
                    .registry
                    .rename_and_style(&entry.id, name, color, icon);
                if self.profiles.registry.save(&root).is_err() {
                    self.notify("Ошибка сохранения profiles.json");
                    return;
                }
                if is_current {
                    self.update_window_title();
                }
                self.notify("Профиль обновлён");
            }
            5 => {
                if entry.id == "default" {
                    self.notify("Основной профиль нельзя удалить");
                    return;
                }
                if is_open {
                    self.notify("Закройте окно профиля перед удалением");
                    return;
                }
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide(&format!(
                            "Удалить профиль «{}» и все его данные (вкладки, историю, пароли и расширения)? Отменить действие нельзя.",
                            entry.name
                        ))
                        .as_ptr(),
                        wide("Avello · Подтверждение удаления").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    )
                } != IDYES
                {
                    return;
                }
                match self.profiles.registry.remove(&root, &entry.id) {
                    Ok(()) => {
                        let _ = self.profiles.registry.save(&root);
                        self.notify("Профиль удалён");
                    }
                    Err(msg) => self.notify(msg),
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_default_and_roundtrip() {
        let dir = std::env::temp_dir().join(format!("Avello-ProfReg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let reg = Registry::load(&dir);
        assert_eq!(reg.active, "default");
        assert_eq!(reg.items.len(), 1);
        assert_eq!(reg.items[0].id, "default");
        reg.save(&dir).unwrap();
        let loaded = Registry::load(&dir);
        assert_eq!(loaded.items, reg.items);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_crud_and_isolation() {
        let root = std::env::temp_dir().join(format!("Avello-ProfCrud-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut reg = Registry::load(&root);
        let work = reg.create("Работа".into(), 2, 1);
        assert_eq!(work.id, "p-2");
        assert_ne!(profile_dir(&root, "default"), profile_dir(&root, &work.id));
        assert!(profile_dir(&root, &work.id).starts_with(root.join("Profiles")));
        assert!(reg.rename_and_style(&work.id, "Офис".into(), 4, 3));
        assert_eq!(reg.items[1].name, "Офис");
        assert_eq!(reg.items[1].color, 4);
        assert_eq!(reg.items[1].icon, 3);
        reg.save(&root).unwrap();
        let reloaded = Registry::load(&root);
        assert_eq!(reloaded.next_id, 3);
        assert_eq!(reloaded.items.len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cli_arg_parsing() {
        assert_eq!(
            parse_cli(["--profile".into(), "P-2".into(), "--test-profile".into()]),
            (Some("p-2".into()), false, true)
        );
        assert_eq!(
            parse_cli(["--profile=work_1".into(), "--guest".into()]),
            (Some("work_1".into()), true, false)
        );
        assert_eq!(
            parse_cli(["--profile=../bad".into()]),
            (None, false, false)
        );
        assert_eq!(parse_cli(["--profile=guest".into()]), (None, false, false));
        assert!(!is_valid_id("incognito"));
        assert!(!is_valid_id("guest"));
    }

    #[test]
    fn safe_profile_delete_scope() {
        let root = std::env::temp_dir().join(format!("Avello-ProfDel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut reg = Registry::load(&root);
        let p = reg.create("Temp".into(), 1, 2);
        let p_dir = profile_dir(&root, &p.id);
        fs::create_dir_all(&p_dir).unwrap();
        fs::write(p_dir.join("marker.txt"), b"x").unwrap();

        assert!(reg.remove(&root, "default").is_err());
        assert!(reg.remove(&root, "../escape").is_err());
        reg.remove(&root, &p.id).unwrap();
        assert!(!p_dir.exists());
        assert_eq!(reg.items.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
