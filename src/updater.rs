use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
    Arc, Mutex,
};
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Networking::WinHttp::*;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO_API_HOST: &str = "api.github.com";
const REPO_API_PATH: &str = "/repos/iDominiqe/Avello/releases/latest";
const ARCHIVE_NAME: &str = "Avello-Native-x64.zip";
const MAX_API_BYTES: usize = 512 * 1024;
const MAX_ARCHIVE_BYTES: usize = 104_857_600;
const AUTO_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const STATE_FILE: &str = "update-state.json";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const CANCELLED_ERR: &str = "Установка отменена";
mod overlay;
mod rollback;
#[cfg(test)]
mod transaction_test;
use rollback::{Package, Previous};

#[derive(Default)]
pub struct DownloadProgress {
    pub got: AtomicU64,
    pub total: AtomicU64,
    pub stage: AtomicU8,
    pub cancelled: AtomicBool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub version: String,
    pub digest: String,
    pub size: u64,
    pub html_url: String,
    pub notes: String,
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(ReleaseInfo),
    Downloading(ReleaseInfo),
    Ready {
        info: ReleaseInfo,
        package: Package,
    },
    Error(String),
}

pub enum BgResult {
    Checked {
        manual: bool,
        res: Result<Option<ReleaseInfo>, String>,
    },
    Staged {
        info: ReleaseInfo,
        res: Result<Package, String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateRow {
    CurrentVersion,
    CheckButton,
    PrimaryAction,
    Progress(u8, String),
    ShowOverlay,
    OpenRelease,
    ToggleAuto,
    Rollback(String),
    Status(String),
    Notes(String),
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct PersistedState {
    last_check: u64,
    skipped_version: String,
}

#[derive(Default)]
pub struct Manager {
    pub status: Status,
    pub dismissed_version: String,
    pub last_check: u64,
    pub inbox: Arc<Mutex<Option<BgResult>>>,
    pub progress: Option<Arc<DownloadProgress>>,
    pub overlay: overlay::Overlay,
    pub auto_install: bool,
    previous: Option<Previous>,
}

impl Manager {
    pub fn load(root: &Path) -> Self {
        let state: PersistedState = fs::read(root.join(STATE_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            previous: Previous::installed(),
            last_check: state.last_check,
            dismissed_version: state.skipped_version,
            ..Default::default()
        }
    }
    fn save_state(&self, root: &Path) {
        use std::io::Write;
        let state = PersistedState {
            last_check: self.last_check,
            skipped_version: self.dismissed_version.clone(),
        };
        let Ok(bytes) = serde_json::to_vec(&state) else {
            return;
        };
        let dest = root.join(STATE_FILE);
        let temp = dest.with_extension("tmp");
        if let Ok(mut out) = fs::File::create(&temp) {
            if out.write_all(&bytes).is_ok() && out.sync_all().is_ok() {
                drop(out);
                let _ = fs::rename(temp, dest);
            }
        }
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn should_auto_check(last_check: u64, now: u64) -> bool {
    last_check == 0 || now.saturating_sub(last_check) >= AUTO_CHECK_INTERVAL_SECS
}

/// Strictly parses `X.Y.Z` semantic versions.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut parts = s.trim().split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Parses a `native-vX.Y.Z` GitHub Release tag.
pub fn parse_tag(tag: &str) -> Option<(String, (u32, u32, u32))> {
    let ver_str = tag.trim().strip_prefix("native-v")?;
    let parsed = parse_version(ver_str)?;
    Some((ver_str.to_owned(), parsed))
}

/// Parses GitHub Releases `/latest` JSON and checks whether a newer verified release exists.
pub fn parse_release_json(bytes: &[u8], current: &str) -> Result<Option<ReleaseInfo>, String> {
    let current_ver =
        parse_version(current).ok_or_else(|| "Некорректная текущая версия".to_string())?;
    let val: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| "Ошибка разбора ответа GitHub".to_string())?;
    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "В ответе GitHub отсутствует tag_name".to_string())?;
    let (version, remote_ver) =
        parse_tag(tag).ok_or_else(|| "Неподдерживаемый формат тега релиза".to_string())?;

    let assets = val
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "В выпуске отсутствуют файлы".to_string())?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(ARCHIVE_NAME))
        .ok_or_else(|| "В выпуске нет архива Avello-Native-x64.zip".to_string())?;
    let size = asset
        .get("size")
        .and_then(|v| v.as_u64())
        .filter(|&s| (1..=MAX_ARCHIVE_BYTES as u64).contains(&s))
        .ok_or_else(|| "Недопустимый размер архива обновления".to_string())?;
    let digest = asset
        .get("digest")
        .and_then(|v| v.as_str())
        .filter(|d| {
            d.strip_prefix("sha256:")
                .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        })
        .ok_or_else(|| "В выпуске отсутствует SHA-256 архива".to_string())?
        .to_ascii_lowercase();

    if remote_ver <= current_ver {
        return Ok(None);
    }

    let html_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| allowed(u))
        .unwrap_or("https://github.com/iDominiqe/Avello/releases/latest")
        .to_owned();
    let notes: String = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect();

    Ok(Some(ReleaseInfo {
        tag: tag.to_owned(),
        version,
        digest,
        size,
        html_url,
        notes,
    }))
}

/// Computes a FIPS 180-4 SHA-256 digest and returns 64 lowercase hex characters.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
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

pub(super) fn winhttp_get(
    host: &str,
    path: &str,
    accept: Option<&str>,
    allow_redirects: bool,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    winhttp_get_with_progress(host, path, accept, allow_redirects, max_bytes, None)
}

fn winhttp_get_with_progress(
    host: &str,
    path: &str,
    accept: Option<&str>,
    allow_redirects: bool,
    max_bytes: usize,
    progress: Option<(&DownloadProgress, usize)>,
) -> Result<Vec<u8>, String> {
    let path_w = wide(path);
    unsafe {
        let session = WinHttpHandle::new(WinHttpOpen(
            wide(&format!("Avello/{CURRENT_VERSION}")).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))
        .ok_or_else(|| "Не удалось инициализировать WinHTTP".to_string())?;
        WinHttpSetTimeouts(session.0, 5000, 10000, 10000, 30000);
        let server = WinHttpHandle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))
            .ok_or_else(|| "Не удалось подключиться к GitHub".to_string())?;
        let req = WinHttpHandle::new(WinHttpOpenRequest(
            server.0,
            null(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))
        .ok_or_else(|| "Не удалось создать HTTPS-запрос".to_string())?;
        let mut flags = WINHTTP_DISABLE_COOKIES;
        if !allow_redirects {
            flags |= WINHTTP_DISABLE_REDIRECTS;
        }
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        );
        if let Some(hdr) = accept {
            let line = wide(&format!("Accept: {hdr}\r\n"));
            WinHttpAddRequestHeaders(req.0, line.as_ptr(), u32::MAX, WINHTTP_ADDREQ_FLAG_ADD);
        }
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err("Нет соединения с GitHub".into());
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
            return Err("Не удалось прочитать статус ответа GitHub".into());
        }
        if status != 200 {
            return Err(format!("GitHub вернул код {status}"));
        }
        if let Some((prog, hwnd)) = progress {
            let mut cl = 0u32;
            let mut cl_sz = 4u32;
            if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut cl as *mut u32).cast(),
                &mut cl_sz,
                null_mut(),
            ) != 0
                && cl > 0
                && prog.total.load(Ordering::Relaxed) == 0
            {
                prog.total.store(cl as u64, Ordering::Relaxed);
                if hwnd != 0 {
                    PostMessageW(hwnd as HWND, WM_APP + 10, 0, 0);
                }
            }
        }
        let mut body = Vec::new();
        let mut part = [0u8; 16_384];
        loop {
            if let Some((prog, _)) = progress {
                if prog.cancelled.load(Ordering::Relaxed) {
                    return Err(CANCELLED_ERR.into());
                }
            }
            let mut n = 0u32;
            if WinHttpReadData(req.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 {
                return Err("Ошибка загрузки данных обновления".into());
            }
            if n == 0 {
                return Ok(body);
            }
            if body.len() + n as usize > max_bytes {
                return Err("Размер ответа превышает допустимый лимит".into());
            }
            let prev = body.len();
            body.extend_from_slice(&part[..n as usize]);
            if let Some((prog, hwnd)) = progress {
                prog.got.store(body.len() as u64, Ordering::Relaxed);
                if hwnd != 0 && (body.len() / 65_536 != prev / 65_536) {
                    PostMessageW(hwnd as HWND, WM_APP + 10, 0, 0);
                }
            }
        }
    }
}

fn fetch_latest_release(current: &str) -> Result<Option<ReleaseInfo>, String> {
    let bytes = winhttp_get(
        REPO_API_HOST,
        REPO_API_PATH,
        Some("application/vnd.github+json"),
        true,
        MAX_API_BYTES,
    )?;
    parse_release_json(&bytes, current)
}

fn download_and_stage(
    info: &ReleaseInfo,
    root: &Path,
    progress: Option<(&DownloadProgress, usize)>,
) -> Result<Package, String> {
    let set_stage = |st: u8| {
        if let Some((prog, hwnd)) = progress {
            prog.stage.store(st, Ordering::Relaxed);
            if hwnd != 0 {
                unsafe {
                    PostMessageW(hwnd as HWND, WM_APP + 10, 0, 0);
                }
            }
        }
    };
    let path_str = format!(
        "/iDominiqe/Avello/releases/download/{}/{}",
        info.tag, ARCHIVE_NAME
    );
    let zip_bytes =
        winhttp_get_with_progress("github.com", &path_str, None, true, MAX_ARCHIVE_BYTES, progress)?;
    set_stage(1);
    let actual_digest = format!("sha256:{}", sha256_hex(&zip_bytes));
    if !actual_digest.eq_ignore_ascii_case(&info.digest) {
        return Err("Контрольная сумма SHA-256 архива не совпала".into());
    }
    extensions::validate_zip_entries(&zip_bytes).map_err(str::to_owned)?;

    set_stage(2);
    let updates_root = root.join("Updates");
    fs::create_dir_all(&updates_root)
        .map_err(|e| format!("Не удалось создать папку Updates: {e}"))?;
    let stage_dir = updates_root.join(&info.version);
    if stage_dir.exists() {
        let _ = fs::remove_dir_all(&stage_dir);
    }
    fs::create_dir_all(&stage_dir).map_err(|e| format!("Ошибка создания папки этапа: {e}"))?;

    let zip_path = updates_root.join(format!("avello-{}.zip", info.version));
    if let Err(e) = fs::write(&zip_path, &zip_bytes) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(format!("Ошибка записи архива: {e}"));
    }
    let status = Command::new(r"C:\Windows\System32\tar.exe")
        .arg("-xf")
        .arg(&zip_path)
        .arg("-C")
        .arg(&stage_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = fs::remove_file(&zip_path);
    if !status.is_ok_and(|s| s.success()) {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("Не удалось распаковать архив обновления".into());
    }

    let valid_file = |name: &str| {
        stage_dir
            .join(name)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0)
    };
    if !valid_file("AvelloNative.exe") || !valid_file("WebView2Loader.dll") {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err("В архиве отсутствуют обязательные файлы Avello".into());
    }
    Package::inspect(stage_dir)
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "''"))
}

/// Builds a transactional PowerShell updater script with rollback and auto-relaunch.
#[cfg(test)]
fn build_apply_script(
    pid: u32,
    package: &Package,
    target_dir: &Path,
    version: &str,
    profile_id: Option<&str>,
    rollback: bool,
) -> String {
    build_apply_script_inner(pid, package, target_dir, version, profile_id, rollback, None)
}

fn build_apply_script_inner(
    pid: u32,
    package: &Package,
    target_dir: &Path,
    version: &str,
    profile_id: Option<&str>,
    rollback: bool,
    splash: Option<(u32, u32, u32)>,
) -> String {
    let stage_q = ps_quote(&package.dir);
    let target_q = ps_quote(target_dir);
    let ver_q = format!("'{}'", version.replace('\'', "''"));
    let mut args = Vec::new();
    if let Some(id) = profile_id.filter(|id| profiles::is_valid_id(id)) {
        args.push(format!("'--profile', '{id}'"));
    }
    if std::env::args().any(|arg| arg == "--test-profile") {
        args.push("'--test-profile'".to_owned());
    }
    let args_line = args.join(", ");
    let [exe, dll] = &package.hashes;
    let (show_splash, ui_base, ui_accent, ui_ink) = match splash {
        Some((b, a, i)) => ("$true", b, a, i),
        None => ("$false", 0x1014_1c, 0x7aa2_f7, 0xeef2_ff),
    };
    let body = include_str!("updater/apply.ps1").trim_start_matches('\u{FEFF}');
    format!(
        r#"$ErrorActionPreference = 'Stop'
$pidToWait = {pid}
$stage = {stage_q}
$target = {target_q}
$currentVersion = '{CURRENT_VERSION}'
$version = {ver_q}
$launchArgs = @({args_line})
$rollback = ${rollback}
$showSplash = {show_splash}
$uiBase = 0x{ui_base:06x}
$uiAccent = 0x{ui_accent:06x}
$uiInk = 0x{ui_ink:06x}
$expectedHashes = @('{exe}', '{dll}')
{body}
"#
    )
}

fn launch_apply_and_relaunch(
    package: &Package,
    version: &str,
    profile_id: Option<&str>,
    rollback: bool,
    splash: Option<(u32, u32, u32)>,
) -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|_| "Не удалось определить путь Avello".to_string())?;
    let target_dir = exe
        .parent()
        .ok_or_else(|| "Некорректная папка программы".to_string())?;
    let probe = target_dir.join(".avello-update-test");
    fs::write(&probe, b"ok").map_err(|_| {
        "Нет прав на запись в папку программы (закройте другие окна или переместите папку)"
            .to_string()
    })?;
    let _ = fs::remove_file(&probe);

    let pid = std::process::id();
    if Package::inspect(package.dir.clone())? != *package {
        return Err("Файлы обновления изменились. Повторите загрузку".into());
    }
    let script =
        build_apply_script_inner(pid, package, target_dir, version, profile_id, rollback, splash);
    let script_path = std::env::temp_dir().join(format!("avello-update-{pid}.ps1"));
    let mut payload = Vec::with_capacity(3 + script.len());
    payload.extend_from_slice(&[0xEF, 0xBB, 0xBF]); // UTF-8 BOM for Windows PowerShell 5.1
    payload.extend_from_slice(script.as_bytes());
    fs::write(&script_path, payload)
        .map_err(|e| format!("Ошибка записи скрипта обновления: {e}"))?;

    Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Не удалось запустить установщик обновления: {e}"))?;
    Ok(())
}

impl Browser {
    pub fn has_update_banner(&self) -> bool {
        if self.has_password_offer() {
            return false;
        }
        let info = match &self.updater.status {
            Status::Available(info) | Status::Downloading(info) | Status::Ready { info, .. } => {
                info
            }
            _ => return false,
        };
        self.updater.dismissed_version != info.version
    }

    pub fn start_update_check(&mut self, manual: bool) {
        if matches!(
            self.updater.status,
            Status::Checking | Status::Downloading(_)
        ) {
            if manual {
                self.notify("Проверка или загрузка уже выполняется");
            }
            return;
        }
        let now = now_unix();
        if !manual && (!self.prefs.auto_update || !should_auto_check(self.updater.last_check, now))
        {
            return;
        }
        self.updater.status = Status::Checking;
        let hwnd = self.h as usize;
        let inbox = self.updater.inbox.clone();
        std::thread::spawn(move || {
            let res = fetch_latest_release(CURRENT_VERSION);
            *inbox.lock().unwrap() = Some(BgResult::Checked { manual, res });
            unsafe {
                PostMessageW(hwnd as HWND, WM_APP + 7, 0, 0);
            }
        });
    }

    pub fn on_update_result(&mut self) {
        let msg = self.updater.inbox.lock().unwrap().take();
        let Some(msg) = msg else { return };
        let root = profiles::active_root();
        match msg {
            BgResult::Checked { manual, res } => {
                self.updater.last_check = now_unix();
                self.updater.save_state(&root);
                match res {
                    Ok(Some(info)) => {
                        let ver = info.version.clone();
                        self.updater.status = Status::Available(info);
                        self.layout(false);
                        if manual {
                            self.notify(&format!("Доступно обновление Avello v{ver}"));
                        }
                    }
                    Ok(None) => {
                        self.updater.status = Status::UpToDate;
                        self.layout(false);
                        if manual {
                            self.notify("У вас установлена последняя версия");
                        }
                    }
                    Err(err) => {
                        self.updater.status = Status::Error(err.clone());
                        if manual {
                            self.notify(&err);
                        }
                    }
                }
            }
            BgResult::Staged { info, res } => {
                let auto = self.updater.auto_install;
                self.updater.auto_install = false;
                match res {
                    Ok(package) => {
                        if let Some(p) = &self.updater.progress {
                            p.stage.store(3, Ordering::Relaxed);
                        }
                        if auto && !self.profiles.guest {
                            unsafe { self.updater.overlay.refresh() };
                        } else {
                            unsafe { self.updater.overlay.hide() };
                            self.updater.progress = None;
                        }
                        let ver = info.version.clone();
                        self.updater.status = Status::Ready { info, package };
                        self.layout(false);
                        if auto && !self.profiles.guest {
                            self.apply_staged_update(false, true);
                        } else {
                            self.notify(&format!("Avello v{ver} готов к установке"));
                        }
                    }
                    Err(err) => {
                        unsafe { self.updater.overlay.hide() };
                        self.updater.progress = None;
                        if err == CANCELLED_ERR {
                            self.updater.status = Status::Available(info);
                            self.layout(false);
                            self.notify(CANCELLED_ERR);
                        } else {
                            self.updater.status = Status::Error(err.clone());
                            self.layout(false);
                            self.notify(&err);
                        }
                    }
                }
            }
        }
    }

    pub fn update_progress_pct(&self) -> (u8, String) {
        let Some(p) = &self.updater.progress else {
            return (0, String::new());
        };
        let stage = p.stage.load(Ordering::Relaxed);
        let got = p.got.load(Ordering::Relaxed);
        let total = p.total.load(Ordering::Relaxed).max(1);
        let pct = match stage {
            0 => ((got * 86) / total).min(86) as u8,
            1 => 92,
            2 => 97,
            _ => 100,
        };
        let label = match stage {
            0 => format!(
                "{:.1} / {:.1} {}",
                got as f64 / 1_048_576.0,
                total as f64 / 1_048_576.0,
                i18n::tr("МБ")
            ),
            1 => i18n::tr("Проверка подлинности SHA-256…").into_owned(),
            2 => i18n::tr("Распаковка и проверка файлов…").into_owned(),
            _ => i18n::tr("Перезапуск браузера…").into_owned(),
        };
        (pct, label)
    }

    pub fn on_update_progress(&mut self) {
        unsafe { self.updater.overlay.refresh() };
        if self.internal_page == 11 || self.has_update_banner() {
            self.redraw();
        }
    }

    pub fn update_rows(&self) -> Vec<UpdateRow> {
        let mut rows = vec![UpdateRow::CurrentVersion, UpdateRow::CheckButton];
        match &self.updater.status {
            Status::Available(info) => {
                rows.push(UpdateRow::PrimaryAction);
                rows.push(UpdateRow::OpenRelease);
                rows.push(UpdateRow::Status(format!(
                    "Доступна версия {} ({:.1} МБ)",
                    info.version,
                    info.size as f64 / 1_048_576.
                )));
                if !info.notes.is_empty() {
                    rows.push(UpdateRow::Notes(info.notes.clone()));
                }
            }
            Status::Downloading(info) => {
                let (pct, detail) = self.update_progress_pct();
                rows.push(UpdateRow::Progress(
                    pct,
                    format!("Avello v{} · {detail}", info.version),
                ));
                if !self.updater.overlay.is_open() {
                    rows.push(UpdateRow::ShowOverlay);
                }
            }
            Status::Ready { info, .. } => {
                rows.push(UpdateRow::PrimaryAction);
                rows.push(UpdateRow::OpenRelease);
                rows.push(UpdateRow::Status(format!(
                    "Avello v{} проверен и готов",
                    info.version
                )));
            }
            Status::Checking => {
                rows.push(UpdateRow::Status("Проверка обновлений на GitHub…".into()));
            }
            Status::UpToDate => {
                rows.push(UpdateRow::Status("Установлена актуальная версия".into()));
            }
            Status::Error(err) => {
                rows.push(UpdateRow::Status(err.clone()));
            }
            Status::Idle => {
                rows.push(UpdateRow::Status("Проверка через GitHub Releases".into()));
            }
        }
        rows.push(UpdateRow::ToggleAuto);
        if !self.profiles.guest {
            if let Some(previous) = &self.updater.previous {
                rows.push(UpdateRow::Rollback(previous.previous.clone()));
            }
        }
        rows
    }

    fn apply_staged_update(&mut self, rollback: bool, skip_confirm: bool) {
        if self.profiles.guest {
            self.notify("Для обновления откройте обычный профиль");
            return;
        }
        let (package, version, question) = if rollback {
            if matches!(
                self.updater.status,
                Status::Checking | Status::Downloading(_)
            ) {
                self.notify("Дождитесь завершения проверки или загрузки");
                return;
            }
            let Some(old) = &self.updater.previous else {
                return;
            };
            let Ok(package) = old.verify() else {
                self.notify("Не удалось проверить файлы предыдущей версии");
                return;
            };
            (
                package,
                old.previous.clone(),
                format!(
                    "Вернуть Avello Native {} и перезапустить браузер? Профиль останется текущим. Закройте другие окна Avello.",
                    old.previous
                ),
            )
        } else {
            let Status::Ready { info, package } = self.updater.status.clone() else {
                return;
            };
            let question = format!(
                "Установить Avello Native {} и перезапустить браузер? Перед заменой файлов закройте другие окна Avello.",
                info.version
            );
            (package, info.version, question)
        };
        if !skip_confirm
            && unsafe {
                MessageBoxW(
                    self.h,
                    wide(&question).as_ptr(),
                    wide("Avello · Обновление").as_ptr(),
                    MB_YESNO | MB_ICONQUESTION,
                )
            } != IDYES
        {
            return;
        }
        self.recovery.force_backup();
        self.dirty = true;
        self.save();
        if self.dirty {
            unsafe { self.updater.overlay.hide() };
            self.updater.progress = None;
            self.notify("Обновление отменено. Не удалось сохранить профиль");
            return;
        }
        let col = design::colors(&self.prefs);
        match launch_apply_and_relaunch(
            &package,
            &version,
            Some(&self.profiles.current_id),
            rollback,
            Some((col.base, col.accent, col.ink)),
        ) {
            Ok(()) => unsafe {
                PostQuitMessage(0);
            },
            Err(err) => {
                unsafe { self.updater.overlay.hide() };
                self.updater.progress = None;
                self.notify(&err);
            }
        }
    }

    pub fn update_action(&mut self, op: u8) {
        match op {
            0 => self.start_update_check(true),
            1 => {
                if self.profiles.guest {
                    self.notify("Для обновления откройте обычный профиль");
                    return;
                }
                let Status::Available(info) = self.updater.status.clone() else {
                    return;
                };
                let prog = Arc::new(DownloadProgress::default());
                prog.total.store(info.size, Ordering::Relaxed);
                self.updater.progress = Some(prog.clone());
                self.updater.auto_install = true;
                self.updater.status = Status::Downloading(info.clone());
                unsafe {
                    self.updater.overlay.show(
                        self.h,
                        &info.version,
                        &self.prefs,
                        prog.clone(),
                    );
                }
                self.layout(false);
                let hwnd = self.h as usize;
                let inbox = self.updater.inbox.clone();
                let root = profiles::active_root();
                std::thread::spawn(move || {
                    let res = download_and_stage(&info, &root, Some((&prog, hwnd)));
                    *inbox.lock().unwrap() = Some(BgResult::Staged { info, res });
                    unsafe {
                        PostMessageW(hwnd as HWND, WM_APP + 7, 0, 0);
                    }
                });
            }
            2 | 6 => self.apply_staged_update(op == 6, false),
            7 => unsafe {
                self.updater.overlay.hide();
                self.layout(false);
            },
            8 => {
                if let Some(p) = &self.updater.progress {
                    p.cancelled.store(true, Ordering::Relaxed);
                }
                self.updater.auto_install = false;
                unsafe { self.updater.overlay.hide() };
                self.layout(false);
            }
            9 => {
                if let Status::Downloading(info) = &self.updater.status {
                    if let Some(prog) = &self.updater.progress {
                        let ver = info.version.clone();
                        let prog = prog.clone();
                        unsafe {
                            self.updater.overlay.show(self.h, &ver, &self.prefs, prog);
                        }
                        self.layout(false);
                    }
                }
            }
            3 => {
                let url = match &self.updater.status {
                    Status::Available(info) | Status::Ready { info, .. } => info.html_url.clone(),
                    _ => "https://github.com/iDominiqe/Avello/releases/latest".into(),
                };
                self.handle(Event::Open(url));
            }
            4 => {
                self.prefs.auto_update = !self.prefs.auto_update;
                self.dirty = true;
                self.save();
            }
            5 => {
                if let Status::Available(info) | Status::Ready { info, .. } = &self.updater.status {
                    self.updater.dismissed_version = info.version.clone();
                    self.updater.save_state(&profiles::active_root());
                    self.layout(false);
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
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_version("0.12.0"), Some((0, 12, 0)));
        assert_eq!(parse_version("1.0.0"), Some((1, 0, 0)));
        assert!(parse_version("1.0").is_none());
        assert!(parse_version("1.0.0-beta").is_none());
        assert_eq!(
            parse_tag("native-v1.2.3"),
            Some(("1.2.3".into(), (1, 2, 3)))
        );
        assert!(parse_tag("v1.2.3").is_none());
        assert!(parse_version("1.0.0").unwrap() > parse_version("0.12.0").unwrap());
    }

    #[test]
    fn github_release_json_parsing() {
        let digest = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let payload = format!(
            r#"{{
                "tag_name": "native-v1.0.0",
                "html_url": "https://github.com/iDominiqe/Avello/releases/tag/native-v1.0.0",
                "body": "Stable release 1.0",
                "assets": [
                    {{"name": "AvelloSetup.exe", "size": 70000, "digest": "{digest}"}},
                    {{"name": "Avello-Native-x64.zip", "size": 2150000, "digest": "{digest}"}}
                ]
            }}"#
        );
        let rel = parse_release_json(payload.as_bytes(), "0.12.0")
            .unwrap()
            .unwrap();
        assert_eq!(rel.version, "1.0.0");
        assert_eq!(rel.tag, "native-v1.0.0");
        assert_eq!(rel.size, 2_150_000);
        assert_eq!(rel.notes, "Stable release 1.0");
        assert!(parse_release_json(payload.as_bytes(), "1.0.0")
            .unwrap()
            .is_none());

        let missing_digest = r#"{"tag_name":"native-v1.0.0","assets":[{"name":"Avello-Native-x64.zip","size":1000}]}"#;
        assert!(parse_release_json(missing_digest.as_bytes(), "0.12.0").is_err());
    }

    #[test]
    fn sha256_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn legacy_profile_auto_update_default() {
        let p: Prefs = serde_json::from_str(r#"{"restore":false}"#).unwrap();
        assert!(p.auto_update);
    }

    #[test]
    fn update_script_generation_and_cooldown() {
        assert!(should_auto_check(0, 1000));
        assert!(!should_auto_check(1000, 1000 + 3600));
        assert!(should_auto_check(1000, 1000 + AUTO_CHECK_INTERVAL_SECS));

        let script = build_apply_script(
            4242,
            &Package {
                dir: PathBuf::from(r"C:\Temp\stage"),
                hashes: ["a".repeat(64), "b".repeat(64)],
            },
            Path::new(r"C:\Users\O'Connor\Avello"),
            "1.0.0",
            Some("p-2"),
            false,
        );
        assert!(script.contains("$pidToWait = 4242"));
        assert!(script.contains("O''Connor"));
        assert!(script.contains("'--profile', 'p-2'"));
    }

    #[test]
    fn release_version_is_valid_semver() {
        assert_eq!(CURRENT_VERSION, env!("CARGO_PKG_VERSION"));
        assert!(parse_version(CURRENT_VERSION).is_some_and(|v| v >= (1, 1, 0)));
    }

    #[test]
    #[ignore = "Live GitHub API redirect verification"]
    fn live_latest_release_check() {
        let info = fetch_latest_release("0.0.1").expect("fetch_latest_release should follow 301");
        assert!(info.is_some());
    }
}
