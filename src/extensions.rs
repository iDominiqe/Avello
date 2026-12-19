use super::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Once};
use webview2_com::{
    take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
};
use windows::core::{Interface, HSTRING, PWSTR};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Shell::{
    SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
};

const EXT_DIR: &str = "Extensions";
const EXT_META_FILE: &str = "extensions.json";
const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
const MAX_UNPACK_BYTES: u64 = 150 * 1024 * 1024;
const MAX_FILES: usize = 5000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

static STAGE_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ExtensionMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u8,
    pub folder: String,
    pub source: String,
    pub popup_page: Option<String>,
    pub options_page: Option<String>,
    pub enabled: bool,
}

impl Default for ExtensionMeta {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            version: "0.0".into(),
            description: String::new(),
            manifest_version: 3,
            folder: String::new(),
            source: "webview2".into(),
            popup_page: None,
            options_page: None,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveExt {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub handle: ICoreWebView2BrowserExtension,
}

#[derive(Clone, Debug)]
pub struct DiscoveredExt {
    pub browser: String,
    pub external_id: String,
    pub name: String,
    pub version: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExtRow {
    InstallStore,
    InstallFolder,
    InstallArchive,
    ImportBrowser,
    Section(&'static str),
    Entry(usize),
    Status(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub manifest_version: u8,
    pub popup_page: Option<String>,
    pub options_page: Option<String>,
}

#[derive(Default)]
pub struct Manager {
    pub items: Vec<ExtensionMeta>,
    handles: HashMap<String, ICoreWebView2BrowserExtension>,
    pub temporary: Option<WebView>,
    pub synced: bool,
    pub busy: Option<String>,
    pub unavailable: bool,
    pub inbox: Arc<Mutex<Option<Result<ExtensionMeta, String>>>>,
}

impl Manager {
    pub fn load(dir: &Path) -> Self {
        Self {
            items: load_meta(dir),
            ..Default::default()
        }
    }
    pub fn count_enabled(&self) -> usize {
        self.items.iter().filter(|e| e.enabled).count()
    }
    fn save(&self) {
        let _ = save_meta(&path(), &self.items);
    }
}

/// Validates a 32-character Chromium/WebView2 extension identifier (`a`..`p`).
pub fn is_extension_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

#[derive(Debug, PartialEq)]
pub struct StoreItem {
    id: String,
    edge: bool,
}

pub fn store_item(input: &str) -> Option<StoreItem> {
    let input = input.trim().to_ascii_lowercase();
    if is_extension_id(&input) {
        return Some(StoreItem { id: input, edge: false });
    }
    let url = url::Url::parse(&input).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let edge = match url.host_str()? {
        "chromewebstore.google.com" if url.path().starts_with("/detail/") => false,
        "chrome.google.com" if url.path().starts_with("/webstore/detail/") => false,
        "microsoftedge.microsoft.com" if url.path().starts_with("/addons/detail/") => true,
        _ => return None,
    };
    let id = url.path().trim_end_matches('/').rsplit('/').next()?;
    is_extension_id(id).then(|| StoreItem { id: id.to_owned(), edge })
}

/// Returns true only for well-formed `chrome-extension://<32-char-id>/...` URLs without credentials.
pub fn is_extension_url(s: &str) -> bool {
    let Ok(u) = url::Url::parse(s) else {
        return false;
    };
    u.scheme() == "chrome-extension"
        && u.username().is_empty()
        && u.password().is_none()
        && u.host_str().is_some_and(is_extension_id)
}

fn sanitize_rel_page(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('/');
    if s.is_empty() || s.contains('\\') || s.contains("://") || s.contains('\0') {
        return None;
    }
    let p = Path::new(s);
    for c in p.components() {
        if matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return None;
        }
    }
    Some(s.to_owned())
}

/// Builds a validated `chrome-extension://<id>/<relative_page>` URL.
pub fn extension_url(id: &str, relative_page: &str) -> Option<String> {
    if !is_extension_id(id) {
        return None;
    }
    let clean = sanitize_rel_page(relative_page)?;
    let url = format!("chrome-extension://{id}/{clean}");
    is_extension_url(&url).then_some(url)
}

fn load_locale_messages(dir: &Path, default_locale: Option<&str>) -> HashMap<String, String> {
    let locales_dir = dir.join("_locales");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(loc) = default_locale.and_then(sanitize_rel_page) {
        candidates.push(locales_dir.join(loc).join("messages.json"));
    }
    for fallback in ["en", "en_US", "ru"] {
        candidates.push(locales_dir.join(fallback).join("messages.json"));
    }
    if let Ok(rd) = fs::read_dir(&locales_dir) {
        for entry in rd.flatten().take(12) {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                candidates.push(entry.path().join("messages.json"));
            }
        }
    }
    for cand in candidates {
        let Ok(raw) = fs::read_to_string(&cand) else {
            continue;
        };
        let clean = raw.trim_start_matches('\u{feff}');
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(clean)
        else {
            continue;
        };
        let mut out = HashMap::new();
        for (k, v) in map {
            if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
                out.insert(k.to_ascii_lowercase(), msg.to_owned());
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    HashMap::new()
}

fn resolve_msg(raw: &str, messages: &HashMap<String, String>) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix("__MSG_")
        .and_then(|s| s.strip_suffix("__"))
    {
        if let Some(val) = messages.get(&inner.to_ascii_lowercase()) {
            return val.clone();
        }
    }
    trimmed.to_owned()
}

/// Parses and validates an unpacked Chromium extension `manifest.json`.
pub fn parse_manifest(dir: &Path) -> Result<ManifestInfo, String> {
    let raw = fs::read_to_string(dir.join("manifest.json"))
        .map_err(|_| "Не найден файл manifest.json".to_string())?;
    let clean = raw.trim_start_matches('\u{feff}');
    let json: serde_json::Value =
        serde_json::from_str(clean).map_err(|_| "Ошибка разбора manifest.json".to_string())?;
    let mv = json
        .get("manifest_version")
        .and_then(|v| v.as_u64())
        .and_then(|v| u8::try_from(v).ok())
        .filter(|&v| v == 2 || v == 3)
        .ok_or_else(|| "Поддерживаются только Manifest V2 и V3".to_string())?;
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("0.0")
        .to_owned();
    let default_locale = json.get("default_locale").and_then(|v| v.as_str());
    let messages = load_locale_messages(dir, default_locale);
    let name = json
        .get("name")
        .and_then(|v| v.as_str())
        .map(|s| resolve_msg(s, &messages))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "В manifest.json отсутствует name".to_string())?;
    let description = json
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| resolve_msg(s, &messages))
        .unwrap_or_default();

    let popup_page = ["action", "browser_action", "page_action"]
        .into_iter()
        .find_map(|key| {
            json.get(key)
                .and_then(|o| o.get("default_popup"))
                .and_then(|v| v.as_str())
                .and_then(sanitize_rel_page)
        });
    let options_page = json
        .get("options_ui")
        .and_then(|o| o.get("page"))
        .and_then(|v| v.as_str())
        .and_then(sanitize_rel_page)
        .or_else(|| {
            json.get("options_page")
                .and_then(|v| v.as_str())
                .and_then(sanitize_rel_page)
        });

    Ok(ManifestInfo {
        name,
        version,
        description,
        manifest_version: mv,
        popup_page,
        options_page,
    })
}

/// Strips a CRX2/CRX3 header (if present) and returns the inner ZIP payload slice.
pub fn crx_to_zip(bytes: &[u8]) -> Result<&[u8], &'static str> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Ok(bytes);
    }
    if bytes.len() < 12 || !bytes.starts_with(b"Cr24") {
        return Err("Неподдерживаемый формат архива (ожидается CRX или ZIP)");
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let offset = match version {
        2 => {
            if bytes.len() < 16 {
                return Err("Повреждённый заголовок CRX2");
            }
            let pub_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
            let sig_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            16usize
                .checked_add(pub_len)
                .and_then(|n| n.checked_add(sig_len))
                .ok_or("Переполнение заголовка CRX2")?
        }
        3 => {
            let hdr_len = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
            12usize
                .checked_add(hdr_len)
                .ok_or("Переполнение заголовка CRX3")?
        }
        _ => return Err("Неподдерживаемая версия CRX"),
    };
    if offset >= bytes.len() || !bytes[offset..].starts_with(b"PK\x03\x04") {
        return Err("Внутри CRX не найден корректный ZIP-архив");
    }
    Ok(&bytes[offset..])
}

/// Validates ZIP central directory headers to block path traversal, symlinks, and zip bombs.
pub fn validate_zip_entries(zip: &[u8]) -> Result<(), &'static str> {
    if zip.len() < 22 {
        return Err("Повреждённый ZIP-архив");
    }
    let min_pos = zip.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for pos in (min_pos..=zip.len() - 22).rev() {
        if &zip[pos..pos + 4] == b"PK\x05\x06" {
            let comment_len = u16::from_le_bytes(zip[pos + 20..pos + 22].try_into().unwrap()) as usize;
            if pos + 22 + comment_len == zip.len() {
                eocd_pos = Some(pos);
                break;
            }
        }
    }
    let eocd = eocd_pos.ok_or("Не найден каталог ZIP (EOCD)")?;
    let count = u16::from_le_bytes(zip[eocd + 10..eocd + 12].try_into().unwrap()) as usize;
    let cd_size = u32::from_le_bytes(zip[eocd + 12..eocd + 16].try_into().unwrap()) as usize;
    let cd_off = u32::from_le_bytes(zip[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    if count == 0 || count > MAX_FILES {
        return Err("Недопустимое число файлов в архиве");
    }
    let cd_end = cd_off
        .checked_add(cd_size)
        .filter(|&end| end <= eocd)
        .ok_or("Повреждённый центральный каталог ZIP")?;

    let mut p = cd_off;
    let mut total_uncomp: u64 = 0;
    for _ in 0..count {
        if p + 46 > cd_end || &zip[p..p + 4] != b"PK\x01\x02" {
            return Err("Некорректная запись в каталоге ZIP");
        }
        let uncomp = u32::from_le_bytes(zip[p + 24..p + 28].try_into().unwrap()) as u64;
        total_uncomp = total_uncomp
            .checked_add(uncomp)
            .filter(|&s| s <= MAX_UNPACK_BYTES)
            .ok_or("Превышен допустимый размер распакованного расширения")?;
        let name_len = u16::from_le_bytes(zip[p + 28..p + 30].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(zip[p + 30..p + 32].try_into().unwrap()) as usize;
        let comment_len = u16::from_le_bytes(zip[p + 32..p + 34].try_into().unwrap()) as usize;
        let ext_attr = u32::from_le_bytes(zip[p + 38..p + 42].try_into().unwrap());
        if ((ext_attr >> 16) & 0o170000) == 0o120000 {
            return Err("Символические ссылки в архивах запрещены");
        }
        let name_end = p + 46 + name_len;
        let rec_end = name_end + extra_len + comment_len;
        if rec_end > cd_end {
            return Err("Запись ZIP выходит за границы каталога");
        }
        let name = std::str::from_utf8(&zip[p + 46..name_end])
            .map_err(|_| "Некорректная кодировка имени файла в ZIP")?;
        if name.is_empty()
            || name.contains('\0')
            || name.contains(':')
            || name.starts_with('/')
            || name.starts_with('\\')
            || name.split(['/', '\\']).any(|seg| seg == "..")
        {
            return Err("Небезопасный путь файла в архиве");
        }
        p = rec_end;
    }
    Ok(())
}

fn copy_dir_safe_inner(
    src: &Path,
    dst: &Path,
    root: bool,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("Ошибка создания папки: {e}"))?;
    let rd = fs::read_dir(src).map_err(|e| format!("Ошибка чтения папки: {e}"))?;
    for entry in rd {
        let entry = entry.map_err(|e| format!("Ошибка чтения записи: {e}"))?;
        // Chromium reserves this directory for store verification data.
        if root && entry.file_name().eq_ignore_ascii_case("_metadata") { continue; }
        let sp = entry.path();
        let meta = fs::symlink_metadata(&sp)
            .map_err(|e| format!("Ошибка чтения метаданных: {e}"))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let dp = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_safe_inner(&sp, &dp, false, files, bytes)?;
        } else if meta.is_file() {
            *files += 1;
            if *files > MAX_FILES {
                return Err("Слишком много файлов в расширении".into());
            }
            *bytes = bytes
                .checked_add(meta.len())
                .filter(|&b| b <= MAX_UNPACK_BYTES)
                .ok_or_else(|| "Расширение превышает лимит размера (150 МБ)".to_string())?;
            fs::copy(&sp, &dp).map_err(|e| format!("Ошибка копирования файла: {e}"))?;
        }
    }
    Ok(())
}

pub(super) fn copy_dir_safe(src: &Path, dst: &Path) -> Result<(), String> {
    let mut files = 0usize;
    let mut bytes = 0u64;
    copy_dir_safe_inner(src, dst, true, &mut files, &mut bytes)
}

fn locate_manifest_root(dir: &Path) -> Result<PathBuf, String> {
    if dir.join("manifest.json").is_file() {
        return Ok(dir.to_path_buf());
    }
    let mut subdirs = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for entry in rd.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                subdirs.push(entry.path());
            }
        }
    }
    if subdirs.len() == 1 && subdirs[0].join("manifest.json").is_file() {
        return Ok(subdirs.remove(0));
    }
    Err("В архиве не найден manifest.json".into())
}

fn unique_managed_dir(root: &Path, prefix: &str) -> PathBuf {
    let n = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    root.join(format!("{prefix}-{ts}-{n}"))
}

fn install_unpacked_from(
    src_dir: &Path,
    source: &str,
    hint_id: Option<&str>,
) -> Result<ExtensionMeta, String> {
    let info = parse_manifest(src_dir)?;
    let ext_root = path().join(EXT_DIR);
    fs::create_dir_all(&ext_root).map_err(|e| format!("Не удалось создать папку Extensions: {e}"))?;
    let target = unique_managed_dir(&ext_root, hint_id.unwrap_or("ext"));
    if let Err(e) = copy_dir_safe(src_dir, &target) {
        let _ = fs::remove_dir_all(&target);
        return Err(e);
    }
    Ok(ExtensionMeta {
        id: hint_id.unwrap_or_default().to_owned(),
        name: info.name,
        version: info.version,
        description: info.description,
        manifest_version: info.manifest_version,
        folder: target.to_string_lossy().into_owned(),
        source: source.to_owned(),
        popup_page: info.popup_page,
        options_page: info.options_page,
        enabled: true,
    })
}

fn extract_archive_and_stage(
    bytes: &[u8],
    source: &str,
    hint_id: Option<&str>,
) -> Result<ExtensionMeta, String> {
    let zip = crx_to_zip(bytes).map_err(str::to_owned)?;
    validate_zip_entries(zip).map_err(str::to_owned)?;

    let ext_root = path().join(EXT_DIR);
    fs::create_dir_all(&ext_root).map_err(|e| format!("Не удалось создать папку Extensions: {e}"))?;
    let stage = unique_managed_dir(&ext_root, "stage");
    let zip_file = ext_root.join(format!("pkg-{}.zip", STAGE_SEQ.fetch_add(1, Ordering::Relaxed)));

    fs::create_dir_all(&stage).map_err(|e| format!("Не удалось создать временную папку: {e}"))?;
    if let Err(e) = fs::write(&zip_file, zip) {
        let _ = fs::remove_dir_all(&stage);
        let _ = fs::remove_file(&zip_file);
        return Err(format!("Ошибка записи временного архива: {e}"));
    }

    let status = Command::new(r"C:\Windows\System32\tar.exe")
        .arg("-xf")
        .arg(&zip_file)
        .arg("-C")
        .arg(&stage)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = fs::remove_file(&zip_file);

    let ok = status.is_ok_and(|s| s.success());
    if !ok {
        let _ = fs::remove_dir_all(&stage);
        return Err("Не удалось распаковать архив расширения (tar.exe)".into());
    }

    let root = match locate_manifest_root(&stage) {
        Ok(r) => r,
        Err(e) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(e);
        }
    };
    let res = install_unpacked_from(&root, source, hint_id);
    let _ = fs::remove_dir_all(&stage);
    res
}

struct WinHttpHandle(*mut std::ffi::c_void);
impl WinHttpHandle {
    fn new(raw: *mut std::ffi::c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn download_crx(item: &StoreItem) -> Result<Vec<u8>, String> {
    let id = &item.id;
    let (host, path_str) = if item.edge {
        ("edge.microsoft.com", format!("/extensionwebstorebase/v1/crx?response=redirect&x=id%3D{id}%26installsource%3Dondemand%26uc"))
    } else {
        ("clients2.google.com", format!("/service/update2/crx?response=redirect&prodversion=140.0.0.0&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc"))
    };
    fetch_package(host, &path_str)
}

fn fetch_package(host: &str, path_str: &str) -> Result<Vec<u8>,String> {
    let path_w = wide(path_str);
    unsafe {
        let session = WinHttpHandle::new(WinHttpOpen(
            wide(concat!("Avello/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))
        .ok_or_else(|| "Не удалось инициализировать WinHTTP".to_string())?;
        WinHttpSetTimeouts(session.0, 5000, 10000, 10000, 20000);
        let server = WinHttpHandle::new(WinHttpConnect(
            session.0,
            wide(host).as_ptr(),
            443,
            0,
        ))
        .ok_or_else(|| "Не удалось подключиться к магазину".to_string())?;
        let req = WinHttpHandle::new(WinHttpOpenRequest(
            server.0,
            null(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))
        .ok_or_else(|| "Не удалось создать запрос к магазину".to_string())?;
        let flags = WINHTTP_DISABLE_COOKIES;
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        );
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err("Ошибка соединения с магазином".into());
        }
        let mut status = 0u32;
        let mut size = 4u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err("Не удалось получить статус ответа сервера".into());
        }
        // Edge sometimes responds with a legacy HTTP delivery URL. Only
        // use its path on the matching TLS endpoint, never follow HTTP.
        if host == "edge.microsoft.com" && status == 302 {
            let mut location = [0u16; 8192];
            let mut size = std::mem::size_of_val(&location) as u32;
            if WinHttpQueryHeaders(req.0, WINHTTP_QUERY_LOCATION, null(),
                location.as_mut_ptr().cast(), &mut size, null_mut()) != 0 {
                let target=String::from_utf16_lossy(&location[..size as usize/2]);
                if let Some(path)=target.strip_prefix("http://msedgeextensions.f.tlu.dl.delivery.mp.microsoft.com/filestreamingservice/files/") {
                    return fetch_package("msedgeextensions.sf.tlu.dl.delivery.mp.microsoft.com",
                        &format!("/filestreamingservice/files/{path}"));
                }
            }
        }
        if status == 204 {
            return Err("Расширение не найдено в магазине".into());
        }
        if status != 200 {
            return Err(format!("Магазин вернул код {status}"));
        }
        let mut body = Vec::new();
        let mut part = [0u8; 16_384];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(req.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 {
                return Err("Ошибка загрузки архива расширения".into());
            }
            if n == 0 {
                return Ok(body);
            }
            if body.len() + n as usize > MAX_ARCHIVE_BYTES {
                return Err("Архив расширения превышает 64 МБ".into());
            }
            body.extend_from_slice(&part[..n as usize]);
        }
    }
}

fn remove_managed_dir(folder: &str) {
    if folder.is_empty() {
        return;
    }
    let root = path().join(EXT_DIR);
    let target = Path::new(folder);
    if target.starts_with(&root) && target != root {
        let _ = fs::remove_dir_all(target);
    }
}

pub fn load_meta(dir: &Path) -> Vec<ExtensionMeta> {
    let Ok(bytes) = fs::read(dir.join(EXT_META_FILE)) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_meta(dir: &Path, items: &[ExtensionMeta]) -> std::io::Result<()> {
    use std::io::Write;
    let dest = dir.join(EXT_META_FILE);
    let temp = dest.with_extension("tmp");
    let mut out = fs::File::create(&temp)?;
    out.write_all(&serde_json::to_vec(items)?)?;
    out.sync_all()?;
    drop(out);
    fs::rename(temp, dest)
}

fn version_parts(value: &str) -> Vec<u32> {
    value.split(['.', '_']).map(|v| v.parse().unwrap_or(0)).collect()
}

pub fn discover_external() -> Vec<DiscoveredExt> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let base = PathBuf::from(local);
    let browsers: [(&str, &[&str]); 5] = [
        ("Chrome", &["Google", "Chrome", "User Data"]),
        ("Edge", &["Microsoft", "Edge", "User Data"]),
        ("Brave", &["BraveSoftware", "Brave-Browser", "User Data"]),
        ("Vivaldi", &["Vivaldi", "User Data"]),
        ("Yandex", &["Yandex", "YandexBrowser", "User Data"]),
    ];
    let mut found = Vec::new();
    for (browser, parts) in browsers {
        let mut user_data = base.clone();
        for p in parts {
            user_data.push(p);
        }
        let Ok(profiles) = fs::read_dir(user_data) else { continue };
        for profile in profiles.flatten() {
            let name = profile.file_name().to_string_lossy().into_owned();
            if !(name == "Default" || name.strip_prefix("Profile ").is_some_and(|n| n.parse::<u32>().is_ok()))
                || !profile.file_type().is_ok_and(|t| t.is_dir()) { continue; }
            let ext_dir = profile.path().join("Extensions");
            let Ok(ids) = fs::read_dir(&ext_dir) else {
                continue;
            };
            for id_entry in ids.flatten() {
                let ext_id = id_entry.file_name().to_string_lossy().into_owned();
                if !is_extension_id(&ext_id) || !id_entry.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let Ok(vers) = fs::read_dir(id_entry.path()) else {
                    continue;
                };
                let Some(ver_path) = vers.flatten()
                    .filter(|v| v.file_type().is_ok_and(|t| t.is_dir()) && v.path().join("manifest.json").is_file())
                    .max_by_key(|v| version_parts(&v.file_name().to_string_lossy()))
                    .map(|v| v.path()) else { continue };
                if let Ok(info) = parse_manifest(&ver_path) {
                    found.push(DiscoveredExt {
                        browser: format!("{browser} · {name}"),
                        external_id: ext_id,
                        name: info.name,
                        version: info.version,
                        path: ver_path,
                    });
                }
            }
        }
    }
    found.sort_by(|a, b| a.browser.cmp(&b.browser).then(a.name.cmp(&b.name)));
    found
}

fn pick_folder(parent: HWND) -> Option<PathBuf> {
    unsafe {
        let title = wide("Выберите распакованную папку расширения (с manifest.json)");
        let mut bi: BROWSEINFOW = std::mem::zeroed();
        bi.hwndOwner = parent;
        bi.lpszTitle = title.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0;
        CoTaskMemFree(pidl.cast());
        if !ok {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

fn pick_archive(parent: HWND) -> Option<PathBuf> {
    unsafe {
        let filter: Vec<u16> = "Расширения (*.crx;*.zip)\0*.crx;*.zip\0Все файлы (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title = wide("Выберите файл расширения (.crx или .zip)");
        let mut file = vec![0u16; 1024];
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
        let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
    }
}

struct StoreDlgState {
    free_text: bool,
    title_edit:HWND,
    tile:Option<start::Tile>,
    bg: HBRUSH,
    field_bg: HBRUSH,
    ink: u32,
    dim: u32,
    field: u32,
    font: HFONT,
    edit: HWND,
    done: bool,
    result: Option<String>,
}

unsafe extern "system" fn store_dlg_proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        let cs = &*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(h, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(h, m, w, l);
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut StoreDlgState;
    if ptr.is_null() {
        return DefWindowProcW(h, m, w, l);
    }
    let st = &mut *ptr;
    match m {
        WM_ERASEBKGND => {
            let mut rc=RECT::default();
            GetClientRect(h,&mut rc);
            FillRect(w as HDC,&rc,st.bg);
            return 1;
        }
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
            1 /* IDOK */ => {
                let len = GetWindowTextLengthW(st.edit);
                let mut buf = vec![0u16; len.max(0) as usize + 1];
                let n = GetWindowTextW(st.edit, buf.as_mut_ptr(), buf.len() as i32);
                let text = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
                if !st.title_edit.is_null(){
                    let mut title=[0u16; 128];
                    let n=GetWindowTextW(st.title_edit,title.as_mut_ptr(),128);
                    if let Some(t)=start::tile(&String::from_utf16_lossy(&title[..n.max(0) as usize]),&text){
                      st.tile=Some(t);st.done=true;
                    }else{
                      MessageBoxW(h,wide("Введите адрес сайта HTTP или HTTPS без логина и пароля.").as_ptr(),wide("Ярлык").as_ptr(),MB_OK|MB_ICONWARNING);
                      SetFocus(st.edit);
                    }
                }else if st.free_text || store_item(&text).is_some() {
                    st.result = Some(text.to_owned());
                    st.done = true;
                } else {
                    MessageBoxW(
                        h,
                        wide("Вставьте ссылку из Chrome Web Store или Edge Add-ons, либо ID из Chrome.").as_ptr(),
                        wide("Avello · Расширения").as_ptr(),
                        MB_OK | MB_ICONWARNING,
                    );
                    SetFocus(st.edit);
                }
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

fn prompt_store_input(parent: HWND, prefs: &Prefs, initial: Option<&str>) -> Option<String> {
    input_dialog(parent,prefs,initial,None,false,None)?.0
}
pub fn prompt_tile(parent:HWND,prefs:&Prefs,initial:Option<&start::Tile>,active:Option<&str>)->Option<start::Tile>{
 input_dialog(parent,prefs,initial.map(|t|t.url.as_str()).or(active),Some(initial.map_or("",|t|t.title.as_str())),false,None)?.1
}
pub fn theme_link(parent:HWND,prefs:&Prefs,initial:Option<&str>)->Option<String>{
    input_dialog(parent,prefs,initial,None,true,None)?.0
}
pub fn prompt_text(parent:HWND,prefs:&Prefs,label:&str,value:&str)->Option<String>{
    input_dialog(parent,prefs,Some(value),None,false,Some(label))?.0
}
fn input_dialog(parent:HWND,prefs:&Prefs,initial:Option<&str>,title:Option<&str>,theme:bool,label:Option<&str>)->Option<(Option<String>,Option<start::Tile>)>{
    let shortcut=title.is_some();
    static CLASS_ONCE: Once = Once::new();
    let cls = wide("AvelloExtStoreDialog");
    unsafe {
        let instance = GetModuleHandleW(null());
        CLASS_ONCE.call_once(|| {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(store_dlg_proc),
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
        let mut st = StoreDlgState {
            free_text:theme || label.is_some(),
            title_edit:null_mut(),tile:None,
            bg: CreateSolidBrush(rgb(c.base)),
            field_bg: CreateSolidBrush(rgb(c.field)),
            ink: c.ink,
            dim: c.dim,
            field: c.field,
            font: paint::font(px(14), 400, "Segoe UI"),
            edit: null_mut(),
            done: false,
            result: None,
        };
        let dw = px(440);
        let dh = px(if shortcut{235}else{178});
        let mut pr = RECT::default();
        GetWindowRect(parent, &mut pr);
        let x = pr.left + ((pr.right - pr.left) - dw) / 2;
        let y = pr.top + ((pr.bottom - pr.top) - dh) / 2;
        let dlg = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            cls.as_ptr(),
            wide(if label.is_some(){"Avello · Студия"}else if theme{"Avello · Тема с GitHub"}else if shortcut{"Avello · Ярлык"}else{"Avello · Установка расширения"}).as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            x,
            y,
            dw,
            dh,
            parent,
            null_mut(),
            instance,
            &mut st as *mut StoreDlgState as _,
        );
        if dlg.is_null() {
            DeleteObject(st.bg);
            DeleteObject(st.field_bg);
            DeleteObject(st.font);
            return None;
        }
        let dark = (!prefs.light) as i32;
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            dlg,
            20,
            &dark as *const _ as _,
            4,
        );

        let add_ctrl = |class: &str, text: &str, style: u32, cx: i32, cy: i32, cw: i32, ch: i32, id: usize| -> HWND {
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

        add_ctrl(
            "STATIC",
            if let Some(text)=label{text}else if theme{"Ссылка GitHub на файл темы .json"}else if shortcut{"Адрес сайта"}else{"Ссылка Chrome / Edge или ID Chrome"},
            0,
            20,
            14,
            390,
            20,
            0,
        );
        st.edit = add_ctrl(
            "EDIT",
            initial.unwrap_or(""),
            WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            20,
            38,
            384,
            26,
            101,
        );
        if label.is_some(){SendMessageW(st.edit,EM_SETLIMITTEXT,96,0);}
        if let Some(value)=title{
          add_ctrl("STATIC","Название · можно оставить пустым",0,20,75,390,20,0);
          st.title_edit=add_ctrl("EDIT",value,WS_TABSTOP|WS_BORDER|ES_AUTOHSCROLL as u32,20,100,384,26,102);
          SendMessageW(st.title_edit,EM_SETLIMITTEXT,40,0);
          SendMessageW(st.edit,EM_SETLIMITTEXT,4096,0);
        }
        add_ctrl(
            "BUTTON",
            if theme{"Просмотр"}else if shortcut || label.is_some(){"Сохранить"}else{"Установить"},
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            208,
            if shortcut{143}else{84},
            98,
            30,
            1,
        );
        add_ctrl(
            "BUTTON",
            "Отмена",
            WS_TABSTOP | BS_PUSHBUTTON as u32,
            314,
            if shortcut{143}else{84},
            90,
            30,
            2,
        );

        EnableWindow(parent, 0);
        ShowWindow(dlg, SW_SHOW);
        SetFocus(st.edit);
        SendMessageW(st.edit, EM_SETSEL, 0, -1);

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
        Some((st.result,st.tile))
    }
}

fn read_live_ext(ext: &ICoreWebView2BrowserExtension) -> windows::core::Result<LiveExt> {
    unsafe {
        let mut id_p = PWSTR::null();
        let mut name_p = PWSTR::null();
        let mut enabled = Default::default();
        ext.Id(&mut id_p)?;
        ext.Name(&mut name_p)?;
        ext.IsEnabled(&mut enabled)?;
        Ok(LiveExt {
            id: take_pwstr(id_p),
            name: take_pwstr(name_p),
            enabled: enabled.as_bool(),
            handle: ext.clone(),
        })
    }
}

/// Queries WebView2 for the currently mounted browser extensions.
pub fn sync_from_view(view: &WebView, h: HWND) -> windows::core::Result<()> {
    unsafe {
        let profile = view
            .webview()
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile7>()?;
        profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(
            Box::new(move |status, list| {
                if status.is_err() {
                    return Ok(());
                }
                let mut live = Vec::new();
                if let Some(list) = list {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for idx in 0..count {
                            if let Ok(ext) = list.GetValueAtIndex(idx) {
                                if let Ok(item) = read_live_ext(&ext) {
                                    live.push(item);
                                }
                            }
                        }
                    }
                }
                send(h, Event::ExtSynced(live));
                Ok(())
            }),
        ))
    }
}

/// Mounts an unpacked extension folder into the shared WebView2 profile.
pub fn add_to_view(view: &WebView, h: HWND, meta: ExtensionMeta) -> windows::core::Result<()> {
    unsafe {
        let profile = view
            .webview()
            .cast::<ICoreWebView2_13>()?
            .Profile()?
            .cast::<ICoreWebView2Profile7>()?;
        let folder_hs = HSTRING::from(Path::new(&meta.folder));
        profile.AddBrowserExtension(
            &folder_hs,
            &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |status, ext| {
                if status.is_err() {
                    remove_managed_dir(&meta.folder);
                    send(
                        h,
                        Event::ExtAdded(Err("WebView2 отклонил расширение".into())),
                    );
                    return Ok(());
                }
                let Some(ext) = ext else {
                    remove_managed_dir(&meta.folder);
                    send(
                        h,
                        Event::ExtAdded(Err("WebView2 не вернул объект расширения".into())),
                    );
                    return Ok(());
                };
                match read_live_ext(&ext) {
                    Ok(live) => {
                        let mut final_meta = meta;
                        final_meta.id = live.id;
                        if final_meta.name.is_empty() {
                            final_meta.name = live.name;
                        }
                        final_meta.enabled = live.enabled;
                        send(h, Event::ExtAdded(Ok((final_meta, live.handle))));
                    }
                    Err(_) => {
                        remove_managed_dir(&meta.folder);
                        send(
                            h,
                            Event::ExtAdded(Err("Ошибка чтения свойств расширения".into())),
                        );
                    }
                }
                Ok(())
            })),
        )
    }
}

fn toggle_handle(
    ext: &ICoreWebView2BrowserExtension,
    id: String,
    next: bool,
    h: HWND,
) -> windows::core::Result<()> {
    unsafe {
        ext.Enable(
            next,
            &BrowserExtensionEnableCompletedHandler::create(Box::new(move |status| {
                send(h, Event::ExtToggled(id, next, status.is_ok()));
                Ok(())
            })),
        )
    }
}

fn remove_handle(
    ext: &ICoreWebView2BrowserExtension,
    id: String,
    h: HWND,
) -> windows::core::Result<()> {
    unsafe {
        ext.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(
            move |status| {
                send(h, Event::ExtRemoved(id, status.is_ok()));
                Ok(())
            },
        )))
    }
}

impl Browser {
    fn ensure_ext_view(&mut self) -> Option<&WebView> {
        if self.tabs.iter().any(|t| t.web.is_some()) || self.extensions.temporary.is_some() {
            return self
                .tabs
                .iter()
                .find_map(|t| t.web.as_ref())
                .or(self.extensions.temporary.as_ref());
        }
        let env = self.webview_env();
        let mut builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_additional_browser_args(WEB_ARGS)
            .with_visible(false)
            .with_browser_extensions_enabled(true)
            .with_general_autofill_enabled(self.prefs.forms);
        if let Some(env) = env {
            builder = builder.with_environment(env);
        }
        let Ok(view) = builder.build_as_child(&Host(self.h)) else {
            self.extensions.unavailable = true;
            self.notify("Расширения WebView2 недоступны");
            return None;
        };
        self.extensions.temporary = Some(view);
        self.extensions.temporary.as_ref()
    }

    pub fn sync_extensions(&mut self) {
        let h = self.h;
        let Some(view) = self.ensure_ext_view() else {
            return;
        };
        if sync_from_view(view, h).is_err() {
            self.extensions.unavailable = true;
        }
    }

    pub fn extension_rows(&self) -> Vec<ExtRow> {
        let mut rows = vec![
            ExtRow::InstallStore,
            ExtRow::InstallFolder,
            ExtRow::InstallArchive,
            ExtRow::ImportBrowser,
        ];
        if self.extensions.items.is_empty() {
            rows.push(ExtRow::Section("Нет установленных расширений"));
        } else {
            rows.push(ExtRow::Section("Установленные"));
            for i in 0..self.extensions.items.len() {
                rows.push(ExtRow::Entry(i));
            }
        }
        let status = if let Some(msg) = &self.extensions.busy {
            msg.clone()
        } else if self.extensions.unavailable {
            "WebView2 Extensions недоступны".into()
        } else {
            format!(
                "Активно: {} из {}",
                self.extensions.count_enabled(),
                self.extensions.items.len()
            )
        };
        rows.push(ExtRow::Status(status));
        rows
    }

    fn mount_staged(&mut self, meta: ExtensionMeta) {
        let h = self.h;
        let folder = meta.folder.clone();
        let res = {
            let Some(view) = self.ensure_ext_view() else {
                remove_managed_dir(&folder);
                self.extensions.busy = None;
                return;
            };
            add_to_view(view, h, meta)
        };
        if res.is_ok() {
            self.extensions.busy = Some("Подключение в WebView2…".into());
        } else {
            remove_managed_dir(&folder);
            self.extensions.busy = None;
            self.extensions.unavailable = true;
            self.notify("WebView2 отклонил расширение");
        }
    }

    pub fn extension_action(&mut self, op: u8) {
        if self.extensions.busy.is_some() {
            self.notify("Дождитесь завершения установки");
            return;
        }
        match op {
            0 => {
                let initial = store_item(&self.site_tab().url).map(|_| self.site_tab().url.clone());
                let Some(item) = prompt_store_input(self.h, &self.prefs, initial.as_deref()).and_then(|s| store_item(&s)) else {
                    return;
                };
                self.extensions.busy = Some(if item.edge { "Загрузка из Edge Add-ons…" } else { "Загрузка из Chrome Web Store…" }.into());
                let hwnd = self.h as usize;
                let inbox = self.extensions.inbox.clone();
                std::thread::spawn(move || {
                    let res = download_crx(&item)
                        .and_then(|bytes| extract_archive_and_stage(&bytes, if item.edge { "edge" } else { "webstore" }, Some(&item.id)));
                    *inbox.lock().unwrap() = Some(res);
                    unsafe {
                        PostMessageW(hwnd as HWND, WM_APP + 6, 0, 0);
                    }
                });
            }
            1 => {
                let Some(dir) = pick_folder(self.h) else {
                    return;
                };
                match install_unpacked_from(&dir, "folder", None) {
                    Ok(meta) => self.mount_staged(meta),
                    Err(e) => self.notify(&e),
                }
            }
            2 => {
                let Some(file) = pick_archive(self.h) else {
                    return;
                };
                let Ok(bytes) = fs::read(&file) else {
                    self.notify("Не удалось прочитать файл архива");
                    return;
                };
                if bytes.len() > MAX_ARCHIVE_BYTES {
                    self.notify("Архив превышает 64 МБ");
                    return;
                }
                match extract_archive_and_stage(&bytes, "archive", None) {
                    Ok(meta) => self.mount_staged(meta),
                    Err(e) => self.notify(&e),
                }
            }
            3 => {
                let discovered = discover_external();
                if discovered.is_empty() {
                    self.notify("Расширения других браузеров не найдены");
                    return;
                }
                let labels: Vec<String> = discovered
                    .iter()
                    .map(|d| format!("{} · {}\tv{}", d.browser, d.name, d.version))
                    .collect();
                let menu: Vec<(&str, A)> = labels
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (s.as_str(), A::Item(i)))
                    .collect();
                let A::Item(idx) = actions::choose(self.h, &menu) else {
                    return;
                };
                let picked = &discovered[idx];
                match install_unpacked_from(&picked.path, "import", Some(&picked.external_id)) {
                    Ok(meta) => self.mount_staged(meta),
                    Err(e) => self.notify(&e),
                }
            }
            _ => {}
        }
    }

    pub fn extension_item_action(&mut self, index: usize, op: u8) {
        let Some(item) = self.extensions.items.get(index).cloned() else {
            return;
        };
        match op {
            0 => {
                if item.enabled {
                    if item.popup_page.is_some() {
                        self.extension_item_action(index, 3);
                        return;
                    }
                    if item.options_page.is_some() {
                        self.extension_item_action(index, 4);
                        return;
                    }
                }
                self.extension_item_action(index, 2);
            }
            1 => {
                let Some(handle) = self.extensions.handles.get(&item.id).cloned() else {
                    self.sync_extensions();
                    self.notify("Синхронизация расширений…");
                    return;
                };
                let next = !item.enabled;
                if toggle_handle(&handle, item.id, next, self.h).is_err() {
                    self.notify("Не удалось переключить расширение");
                }
            }
            2 => {
                let popup_act = if item.enabled && item.popup_page.is_some() {
                    A::ExtensionItem(index, 3)
                } else {
                    A::None
                };
                let opts_act = if item.enabled && item.options_page.is_some() {
                    A::ExtensionItem(index, 4)
                } else {
                    A::None
                };
                let picked = actions::choose(
                    self.h,
                    &[
                        ("Открыть окно (Popup)", popup_act),
                        ("Настройки расширения", opts_act),
                        (
                            if item.enabled { "Выключить" } else { "Включить" },
                            A::ExtensionItem(index, 1),
                        ),
                        ("Копировать ID", A::ExtensionItem(index, 5)),
                        ("", A::None),
                        ("Удалить", A::ExtensionItem(index, 6)),
                    ],
                );
                self.act(picked);
            }
            3 => {
                let Some(page) = item.popup_page.as_deref() else {
                    return;
                };
                if let Some(url) = extension_url(&item.id, page) {
                    self.handle(Event::Open(url));
                }
            }
            4 => {
                let Some(page) = item.options_page.as_deref() else {
                    return;
                };
                if let Some(url) = extension_url(&item.id, page) {
                    self.handle(Event::Open(url));
                }
            }
            5 => {
                if passwords::copy_to_clipboard(self.h, &item.id).is_some() {
                    self.passwords.clipboard_seq = None;
                    self.notify("ID расширения скопирован");
                }
            }
            6 => {
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide(&format!("Удалить расширение «{}»?", item.name)).as_ptr(),
                        wide("Avello · Расширения").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                    )
                } != IDYES
                {
                    return;
                }
                if let Some(handle) = self.extensions.handles.get(&item.id).cloned() {
                    self.extensions.busy = Some("Удаление расширения…".into());
                    if remove_handle(&handle, item.id, self.h).is_err() {
                        self.extensions.busy = None;
                        self.notify("Не удалось удалить расширение");
                    }
                } else {
                    remove_managed_dir(&item.folder);
                    self.extensions.items.remove(index);
                    self.extensions.save();
                    self.notify("Расширение удалено");
                }
            }
            _ => {}
        }
    }

    pub fn on_ext_synced(&mut self, live: Vec<LiveExt>) {
        self.extensions.synced = true;
        self.extensions.unavailable = false;
        let old_meta = std::mem::take(&mut self.extensions.items);
        self.extensions.handles.clear();

        let mut by_id: HashMap<String, ExtensionMeta> =
            old_meta.into_iter().map(|m| (m.id.clone(), m)).collect();
        let mut merged = Vec::with_capacity(live.len());
        for ext in live {
            self.extensions.handles.insert(ext.id.clone(), ext.handle);
            if let Some(mut m) = by_id.remove(&ext.id) {
                if !ext.name.is_empty() {
                    m.name = ext.name;
                }
                m.enabled = ext.enabled;
                merged.push(m);
            } else {
                merged.push(ExtensionMeta {
                    id: ext.id,
                    name: ext.name,
                    enabled: ext.enabled,
                    ..Default::default()
                });
            }
        }
        for stale in by_id.into_values() {
            remove_managed_dir(&stale.folder);
        }
        merged.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.extensions.items = merged;
        self.extensions.save();
        self.extensions.temporary = None;
    }

    pub fn on_ext_downloaded(&mut self, res: Result<ExtensionMeta, String>) {
        match res {
            Ok(meta) => self.mount_staged(meta),
            Err(err) => {
                self.extensions.busy = None;
                self.notify(&err);
            }
        }
    }

    pub fn on_ext_added(
        &mut self,
        res: Result<(ExtensionMeta, ICoreWebView2BrowserExtension), String>,
    ) {
        self.extensions.busy = None;
        self.extensions.temporary = None;
        match res {
            Ok((meta, handle)) => {
                let name = meta.name.clone();
                if let Some(pos) = self.extensions.items.iter().position(|e| e.id == meta.id) {
                    let old_folder = self.extensions.items[pos].folder.clone();
                    if old_folder != meta.folder {
                        remove_managed_dir(&old_folder);
                    }
                    self.extensions.items[pos] = meta.clone();
                } else {
                    self.extensions.items.push(meta.clone());
                }
                self.extensions.items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                self.extensions.handles.insert(meta.id, handle);
                self.extensions.synced = true;
                self.extensions.save();
                self.notify(&format!("Установлено: {name}"));
            }
            Err(err) => self.notify(&err),
        }
    }

    pub fn on_ext_toggled(&mut self, id: String, enabled: bool, ok: bool) {
        if !ok {
            self.notify("Ошибка переключения расширения");
            return;
        }
        if let Some(item) = self.extensions.items.iter_mut().find(|e| e.id == id) {
            item.enabled = enabled;
            let name = item.name.clone();
            self.extensions.save();
            self.notify(if enabled {
                format!("Включено: {name}")
            } else {
                format!("Отключено: {name}")
            }.as_str());
        }
    }

    pub fn on_ext_removed(&mut self, id: String, ok: bool) {
        self.extensions.busy = None;
        if !ok {
            self.notify("Ошибка удаления расширения");
            return;
        }
        self.extensions.handles.remove(&id);
        if let Some(pos) = self.extensions.items.iter().position(|e| e.id == id) {
            let removed = self.extensions.items.remove(pos);
            remove_managed_dir(&removed.folder);
        }
        self.extensions.save();
        self.notify("Расширение удалено");
    }
}

#[cfg(test)]
pub fn verify_runtime(
    view: &WebView,
    h: HWND,
    ext_dir: &Path,
    mut pump_until: impl FnMut(&mut dyn FnMut() -> bool),
) {
    let info = parse_manifest(ext_dir).unwrap();
    let meta = ExtensionMeta {
        name: info.name,
        version: info.version,
        description: info.description,
        manifest_version: info.manifest_version,
        folder: ext_dir.to_string_lossy().into_owned(),
        source: "test".into(),
        popup_page: info.popup_page,
        options_page: info.options_page,
        enabled: true,
        ..Default::default()
    };
    add_to_view(view, h, meta).unwrap();
    let mut added: Option<(ExtensionMeta, ICoreWebView2BrowserExtension)> = None;
    pump_until(&mut || {
        QUEUE.with(|q| match q.borrow_mut().pop_front() {
            Some(Event::ExtAdded(res)) => {
                added = Some(res.unwrap());
                true
            }
            _ => false,
        })
    });
    let (added_meta, handle) = added.unwrap();
    assert!(is_extension_id(&added_meta.id));
    assert!(added_meta.enabled);

    sync_from_view(view, h).unwrap();
    let mut synced = false;
    pump_until(&mut || {
        QUEUE.with(|q| match q.borrow_mut().pop_front() {
            Some(Event::ExtSynced(list)) => {
                synced = list.iter().any(|e| e.id == added_meta.id && e.enabled);
                true
            }
            _ => false,
        })
    });
    assert!(synced);

    toggle_handle(&handle, added_meta.id.clone(), false, h).unwrap();
    pump_until(&mut || {
        QUEUE.with(|q| match q.borrow_mut().pop_front() {
            Some(Event::ExtToggled(id, false, true)) => id == added_meta.id,
            _ => false,
        })
    });

    toggle_handle(&handle, added_meta.id.clone(), true, h).unwrap();
    pump_until(&mut || {
        QUEUE.with(|q| match q.borrow_mut().pop_front() {
            Some(Event::ExtToggled(id, true, true)) => id == added_meta.id,
            _ => false,
        })
    });

    remove_handle(&handle, added_meta.id.clone(), h).unwrap();
    pump_until(&mut || {
        QUEUE.with(|q| match q.borrow_mut().pop_front() {
            Some(Event::ExtRemoved(id, true)) => id == added_meta.id,
            _ => false,
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    fn build_minimal_zip(name: &str, content: &[u8], ext_attr: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let name_b = name.as_bytes();
        let crc = crc32(content);
        let size = content.len() as u32;

        // Local file header
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(content);

        let cd_off = out.len() as u32;
        // Central directory header
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&ext_attr.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(name_b);
        let cd_size = (out.len() as u32) - cd_off;

        // EOCD
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn parse_store_ids() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(store_item(id), Some(StoreItem { id: id.into(), edge: false }));
        assert_eq!(
            store_item("https://chromewebstore.google.com/detail/ublock-origin/cjpalhdlnbpafiamejdnhcphjbkeiagm"),
            Some(StoreItem { id: id.into(), edge: false })
        );
        assert_eq!(
            store_item("https://chrome.google.com/webstore/detail/ublock-origin/CJPALHDLNBPAFIAMEJDNHCPHJBKEIAGM?hl=ru"),
            Some(StoreItem { id: id.into(), edge: false })
        );
        assert!(store_item("https://example.com/cjpalhdlnbpafiamejdnhcphjbkeiagm").is_none());
        assert!(store_item("not-an-extension-id").is_none());
        assert_eq!(store_item(&format!("https://microsoftedge.microsoft.com/addons/detail/test/{id}/?hl=ru")), Some(StoreItem { id: id.into(), edge: true }));
        assert!(store_item(&format!("https://microsoftedge.microsoft.com.example/addons/detail/{id}")).is_none());
        assert!(store_item(&format!("http://chromewebstore.google.com/detail/{id}")).is_none());
        assert!(version_parts("10.0_0") > version_parts("9.2_0"));
    }

    #[test]
    fn official_packages_when_requested() {
        if std::env::var_os("AVELLO_STORE_TEST").is_none() {return;}
        for (edge, id) in [(false, "aapbdbdomjkkjkaonfhkkikfgjllcleb"),(true,"odfafepnkmbhccpbejgmiehpchacaeak")] {
            let bytes = download_crx(&StoreItem { id: id.into(), edge }).unwrap();
            let meta = extract_archive_and_stage(&bytes, "test", Some(id)).unwrap();
            println!("{} {}",meta.name,meta.version);
            assert!(!Path::new(&meta.folder).join("_metadata").exists());
            remove_managed_dir(&meta.folder);
        }
    }

    #[test]
    fn crx_v2_and_v3_stripping() {
        let zip = build_minimal_zip("manifest.json", br#"{"manifest_version":3,"name":"Test","version":"1.0"}"#, 0);
        assert_eq!(crx_to_zip(&zip).unwrap(), zip.as_slice());

        let mut crx2 = Vec::new();
        crx2.extend_from_slice(b"Cr24");
        crx2.extend_from_slice(&2u32.to_le_bytes());
        crx2.extend_from_slice(&4u32.to_le_bytes());
        crx2.extend_from_slice(&3u32.to_le_bytes());
        crx2.extend_from_slice(b"PUBK");
        crx2.extend_from_slice(b"SIG");
        crx2.extend_from_slice(&zip);
        assert_eq!(crx_to_zip(&crx2).unwrap(), zip.as_slice());

        let mut crx3 = Vec::new();
        crx3.extend_from_slice(b"Cr24");
        crx3.extend_from_slice(&3u32.to_le_bytes());
        crx3.extend_from_slice(&5u32.to_le_bytes());
        crx3.extend_from_slice(b"HDR3!");
        crx3.extend_from_slice(&zip);
        assert_eq!(crx_to_zip(&crx3).unwrap(), zip.as_slice());
    }

    #[test]
    fn zip_validation_blocks_traversal() {
        let ok = build_minimal_zip("popup.html", b"<h1>Hi</h1>", 0);
        assert!(validate_zip_entries(&ok).is_ok());

        let bad_trav = build_minimal_zip("../evil.txt", b"x", 0);
        assert!(validate_zip_entries(&bad_trav).is_err());

        let bad_abs = build_minimal_zip("/evil.txt", b"x", 0);
        assert!(validate_zip_entries(&bad_abs).is_err());

        let bad_sym = build_minimal_zip("link", b"x", 0o120000 << 16);
        assert!(validate_zip_entries(&bad_sym).is_err());
    }

    #[test]
    fn manifest_parsing_and_locales() {
        let dir = std::env::temp_dir().join(format!("Avello-ExtManifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("_locales").join("ru")).unwrap();
        fs::write(
            dir.join("_locales").join("ru").join("messages.json"),
            "\u{feff}{\"extName\":{\"message\":\"Тёмная тема\"},\"extDesc\":{\"message\":\"Описание\"}}",
        )
        .unwrap();
        fs::write(
            dir.join("manifest.json"),
            "\u{feff}{\"manifest_version\":3,\"name\":\"__MSG_extName__\",\"description\":\"__MSG_extDesc__\",\"version\":\"2.1.0\",\"default_locale\":\"ru\",\"action\":{\"default_popup\":\"/popup.html\"},\"options_ui\":{\"page\":\"options.html\"}}",
        )
        .unwrap();
        let info = parse_manifest(&dir).unwrap();
        assert_eq!(info.name, "Тёмная тема");
        assert_eq!(info.description, "Описание");
        assert_eq!(info.version, "2.1.0");
        assert_eq!(info.manifest_version, 3);
        assert_eq!(info.popup_page.as_deref(), Some("popup.html"));
        assert_eq!(info.options_page.as_deref(), Some("options.html"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_url_validation() {
        let id = "cjpalhdlnbpafiamejdnhcphjbkeiagm";
        assert_eq!(
            extension_url(id, "/popup.html"),
            Some(format!("chrome-extension://{id}/popup.html"))
        );
        assert!(extension_url(id, "../secret.html").is_none());
        assert!(extension_url("badid", "popup.html").is_none());
        assert!(is_extension_url(&format!("chrome-extension://{id}/options.html")));
        assert!(!is_extension_url("chrome-extension://notvalid/options.html"));
    }
}
