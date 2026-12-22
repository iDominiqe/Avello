//! Safe yt-dlp runner and verified GitHub downloader for MSE/HLS/stream media.
use super::*;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Networking::WinHttp::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RELEASE_API: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const FFMPEG_RELEASE_API: &str = "https://api.github.com/repos/yt-dlp/FFmpeg-Builds/releases/latest";
const FFMPEG_ASSET_NAME: &str = "ffmpeg-master-latest-win64-gpl-shared.zip";
const MAX_API_BYTES: usize = 512 * 1024;
const MAX_BIN_BYTES: usize = 64 * 1024 * 1024;
const MAX_FFMPEG_ZIP_BYTES: usize = 160 * 1024 * 1024;
const MAX_FFMPEG_UNPACK_BYTES: u64 = 400 * 1024 * 1024;
const MAX_REDIRECTS: usize = 6;

const STATE_RUNNING: u8 = 0;
const STATE_COMPLETED: u8 = 1;
const STATE_FAILED: u8 = 2;
const STATE_CANCELLED: u8 = 3;

struct WinHttpHandle(*mut core::ffi::c_void);
impl WinHttpHandle {
    fn new(ptr: *mut core::ffi::c_void) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }
}
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0); }
    }
}

pub fn tools_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("Avello").join("Tools"))
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Some(dir) = tools_dir() {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

pub fn find_ytdlp() -> Option<PathBuf> {
    find_in_path("yt-dlp.exe")
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Some(dir) = tools_dir() {
        let bundled = dir.join("ffmpeg").join("ffmpeg.exe");
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    find_in_path("ffmpeg.exe")
}

fn sanitize_title(raw: &str, video: bool) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = if trimmed.is_empty() {
        if video { "video" } else { "audio" }.to_string()
    } else {
        trimmed.chars().take(80).collect::<String>()
    };
    let lower = base.to_ascii_lowercase();
    let ext = if video { ".mp4" } else { ".mp3" };
    if lower.ends_with(".mp4") || lower.ends_with(".webm") || lower.ends_with(".mp3") || lower.ends_with(".m4a") {
        base
    } else {
        format!("{base}{ext}")
    }
}

pub fn parse_release_asset_named(
    bytes: &[u8],
    asset_name: &str,
    max_bytes: u64,
) -> Option<(String, u64, String)> {
    let val: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let assets = val.get("assets")?.as_array()?;
    let asset = assets
        .iter()
        .find(|a| a.get("name").and_then(|v| v.as_str()) == Some(asset_name))?;
    let url = asset.get("browser_download_url")?.as_str()?;
    let parsed = url::Url::parse(url).ok()?;
    if parsed.scheme() != "https" || !parsed.has_host() {
        return None;
    }
    let size = asset.get("size")?.as_u64()?;
    if size == 0 || size > max_bytes {
        return None;
    }
    let digest = asset
        .get("digest")?
        .as_str()?
        .strip_prefix("sha256:")?
        .to_ascii_lowercase();
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((url.to_string(), size, digest))
}

pub fn parse_release_asset(bytes: &[u8]) -> Option<(String, u64, String)> {
    parse_release_asset_named(bytes, "yt-dlp.exe", MAX_BIN_BYTES as u64)
}

fn http_get_https(initial_url: &str, max_bytes: usize, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let mut current = url::Url::parse(initial_url).map_err(|_| "Некорректный URL".to_string())?;
    let ua = wide(concat!("Avello/", env!("CARGO_PKG_VERSION")));

    for _ in 0..=MAX_REDIRECTS {
        if current.scheme() != "https" {
            return Err("Требуется HTTPS".into());
        }
        let host = current.host_str().ok_or("Некорректный хост")?.to_string();
        let port = current.port_or_known_default().unwrap_or(443);
        let mut path = current.path().to_string();
        if let Some(q) = current.query() {
            path.push('?');
            path.push_str(q);
        }
        unsafe {
            let session = WinHttpHandle::new(WinHttpOpen(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))
            .ok_or("Ошибка WinHTTP")?;
            WinHttpSetTimeouts(session.0, 4000, 5000, 5000, timeout_ms);
            let server =
                WinHttpHandle::new(WinHttpConnect(session.0, wide(&host).as_ptr(), port, 0))
                    .ok_or("Не удалось подключиться к GitHub")?;
            let req = WinHttpHandle::new(WinHttpOpenRequest(
                server.0,
                null(),
                wide(&path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))
            .ok_or("Ошибка запроса")?;
            let disable = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
            WinHttpSetOption(req.0, WINHTTP_OPTION_DISABLE_FEATURE, (&disable as *const u32).cast(), 4);
            let accept = wide("Accept: application/vnd.github+json\r\n");
            if host == "api.github.com" {
                WinHttpAddRequestHeaders(req.0, accept.as_ptr(), u32::MAX, WINHTTP_ADDREQ_FLAG_ADD);
            }
            if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(req.0, null_mut()) == 0
            {
                return Err("Нет ответа от GitHub".into());
            }
            let mut status = 0u32;
            let mut sz = 4u32;
            if WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut sz,
                null_mut(),
            ) == 0
            {
                return Err("Не прочитан HTTP статус".into());
            }
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut len = 0u32;
                WinHttpQueryHeaders(req.0, WINHTTP_QUERY_LOCATION, null(), null_mut(), &mut len, null_mut());
                if len == 0 || len > 8192 {
                    return Err("Некорректный редирект".into());
                }
                let mut loc_buf = vec![0u16; (len as usize / 2) + 1];
                if WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    loc_buf.as_mut_ptr().cast(),
                    &mut len,
                    null_mut(),
                ) == 0
                {
                    return Err("Ошибка редиректа".into());
                }
                let loc = String::from_utf16_lossy(&loc_buf)
                    .trim_end_matches('\0')
                    .trim()
                    .to_string();
                current = current.join(&loc).map_err(|_| "Некорректный URL редиректа".to_string())?;
                continue;
            }
            if status != 200 {
                return Err(format!("GitHub HTTP {status}"));
            }
            let mut out = Vec::with_capacity(65_536.min(max_bytes));
            let mut chunk = [0u8; 32_768];
            loop {
                let mut read = 0u32;
                if WinHttpReadData(req.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read) == 0 {
                    return Err("Сбой скачивания yt-dlp".into());
                }
                if read == 0 {
                    break;
                }
                if out.len() + read as usize > max_bytes {
                    return Err("Превышен размер файла yt-dlp".into());
                }
                out.extend_from_slice(&chunk[..read as usize]);
            }
            return Ok(out);
        }
    }
    Err("Слишком много редиректов".into())
}

// Each tool has one installer across worker threads and separate Avello
// processes. The OS drops the lock even if an installer exits unexpectedly.
fn installation_lock(dir: &Path, tool: &str, state: &AtomicU8) -> std::io::Result<fs::File> {
    fs::create_dir_all(dir)?;
    let file = fs::File::options().create(true).truncate(false).read(true).write(true)
        .open(dir.join(format!(".{tool}.lock")))?;
    loop {
        if state.load(Ordering::SeqCst) != STATE_RUNNING {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(fs::TryLockError::Error(err)) => return Err(err),
        }
    }
}

struct Stage(PathBuf);
impl Stage {
    fn create(dir: &Path) -> std::io::Result<Self> {
        let path = dir.join(format!(".install-{}", passwords::random_nonce()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ensure_ytdlp(task: &Task) -> Result<PathBuf, String> {
    if let Some(p) = find_ytdlp() {
        return Ok(p);
    }
    let dir = tools_dir().ok_or("Не определена папка LOCALAPPDATA")?;
    let _lock = installation_lock(&dir, "yt-dlp", &task.state)
        .map_err(|e| format!("Ошибка установки yt-dlp: {e}"))?;
    if let Some(p) = find_ytdlp() {
        return Ok(p);
    }
    let json = http_get_https(RELEASE_API, MAX_API_BYTES, 8000)?;
    let (dl_url, expected_size, expected_hash) =
        parse_release_asset(&json).ok_or("Не найден yt-dlp.exe в релизе GitHub")?;
    let bytes = http_get_https(&dl_url, MAX_BIN_BYTES, 25000)?;
    if bytes.len() as u64 != expected_size {
        return Err("Размер yt-dlp.exe не совпал".into());
    }
    if !updater::sha256_hex(&bytes).eq_ignore_ascii_case(&expected_hash) {
        return Err("SHA-256 yt-dlp.exe не совпал".into());
    }
    let dest = dir.join("yt-dlp.exe");
    let stage = Stage::create(&dir).map_err(|e| format!("Ошибка установки yt-dlp: {e}"))?;
    let tmp = stage.0.join("yt-dlp.exe");
    fs::write(&tmp, &bytes).map_err(|e| format!("Не удалось записать yt-dlp: {e}"))?;
    fs::rename(&tmp, &dest).map_err(|e| format!("Не удалось сохранить yt-dlp: {e}"))?;
    Ok(dest)
}

fn find_file_in(dir: &Path, filename: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for entry in rd.flatten() {
        let p = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if let Some(found) = find_file_in(&p, filename) {
                return Some(found);
            }
        } else if entry.file_name().eq_ignore_ascii_case(filename) && p.is_file() {
            return Some(p);
        }
    }
    None
}

fn ensure_ffmpeg(task: &Task) -> Option<PathBuf> {
    if let Some(p) = find_ffmpeg() {
        return Some(p);
    }
    let dir = tools_dir()?;
    *task.status.lock().unwrap() = "Установка ffmpeg…".into();
    let _lock = installation_lock(&dir, "ffmpeg", &task.state).ok()?;
    if let Some(p) = find_ffmpeg() {
        return Some(p);
    }
    let json = http_get_https(FFMPEG_RELEASE_API, MAX_API_BYTES, 8000).ok()?;
    let (dl_url, expected_size, expected_hash) =
        parse_release_asset_named(&json, FFMPEG_ASSET_NAME, MAX_FFMPEG_ZIP_BYTES as u64)?;
    let bytes = http_get_https(&dl_url, MAX_FFMPEG_ZIP_BYTES, 60_000).ok()?;
    if bytes.len() as u64 != expected_size
        || !updater::sha256_hex(&bytes).eq_ignore_ascii_case(&expected_hash)
    {
        return None;
    }
    extensions::validate_zip_with_limit(&bytes, MAX_FFMPEG_UNPACK_BYTES).ok()?;

    let work = Stage::create(&dir).ok()?;
    let zip_tmp = work.0.join("ffmpeg.zip");
    let stage = work.0.join("unpacked");
    fs::write(&zip_tmp, &bytes).ok()?;
    drop(bytes);
    fs::create_dir(&stage).ok()?;
    let ok = Command::new(r"C:\Windows\System32\tar.exe")
        .arg("-xf")
        .arg(&zip_tmp)
        .arg("-C")
        .arg(&stage)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        return None;
    }
    let exe = find_file_in(&stage, "ffmpeg.exe")?;
    publish_ffmpeg(&dir, &work, exe.parent()?).ok()
}

fn publish_ffmpeg(dir: &Path, work: &Stage, bin_dir: &Path) -> std::io::Result<PathBuf> {
    let ready = work.0.join("ready");
    fs::create_dir(&ready)?;
    for entry in fs::read_dir(bin_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_ascii_lowercase();
        if entry.file_type()?.is_file() && (lower.ends_with(".exe") || lower.ends_with(".dll")) {
            fs::rename(entry.path(), ready.join(name))?;
        }
    }
    if !ready.join("ffmpeg.exe").is_file() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let dest = dir.join("ffmpeg");
    let exe = dest.join("ffmpeg.exe");
    if exe.is_file() {return Ok(exe)}
    if dest.exists() {
        // Preserve incomplete directories from older versions outside staging.
        fs::rename(&dest, dir.join(format!("ffmpeg-incomplete-{}", passwords::random_nonce())))?;
    }
    fs::rename(ready, dest)?;
    Ok(exe)
}

pub fn parse_progress_line(line: &str) -> Option<(u64, u64)> {
    let body = line.trim().strip_prefix("AVP:")?;
    let mut parts = body.split('|');
    let got = parts.next()?.trim().parse::<u64>().ok()?;
    let total = parts
        .next()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&v| v > 0);
    let est = parts
        .next()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .filter(|&v| v > 0);
    Some((got, total.or(est).unwrap_or(0)))
}

pub fn build_args(
    video: bool,
    ffmpeg: Option<&Path>,
    dest_dir: &Path,
    page_url: &str,
) -> Vec<String> {
    let mut args = vec![
        "--no-playlist".into(),
        "--newline".into(),
        "--no-warnings".into(),
        "--encoding".into(),
        "utf-8".into(),
        "--windows-filenames".into(),
        "--progress-template".into(),
        "download:AVP:%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s".into(),
        "--print".into(),
        "after_move:AVDONE:%(filepath)s".into(),
    ];
    if let Some(ff) = ffmpeg {
        if let Some(dir) = ff.parent() {
            args.push("--ffmpeg-location".into());
            args.push(dir.to_string_lossy().into_owned());
        }
        if video {
            args.push("-f".into());
            args.push("bestvideo[vcodec^=avc1]+bestaudio[ext=m4a]/bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo*+bestaudio/best".into());
            args.push("--merge-output-format".into());
            args.push("mp4".into());
        } else {
            args.push("-f".into());
            args.push("bestaudio/best".into());
            args.push("-x".into());
            args.push("--audio-format".into());
            args.push("mp3".into());
        }
    } else if video {
        args.push("-f".into());
        args.push("best[ext=mp4]/best/bestvideo[ext=mp4]/bestvideo".into());
    } else {
        args.push("-f".into());
        args.push("bestaudio[ext=m4a]/bestaudio/best".into());
    }
    args.push("-P".into());
    args.push(dest_dir.to_string_lossy().into_owned());
    args.push("-o".into());
    args.push("%(title).85s [%(id)s].%(ext)s".into());
    args.push(page_url.to_string());
    args
}

pub struct Task {
    name: Mutex<String>,
    status: Mutex<String>,
    path: Mutex<PathBuf>,
    got: AtomicU64,
    total: AtomicU64,
    state: AtomicU8,
    child: Mutex<Option<Child>>,
}

impl Task {
    pub fn start(
        page_url: String,
        fallback_url: Option<String>,
        title: String,
        video: bool,
        dest_dir: PathBuf,
    ) -> Arc<Self> {
        let initial_name = sanitize_title(&title, video);
        let initial_status = if find_ytdlp().is_some() {
            "Подготовка yt-dlp…"
        } else {
            "Установка yt-dlp…"
        };
        let task = Arc::new(Self {
            name: Mutex::new(initial_name.clone()),
            status: Mutex::new(initial_status.into()),
            path: Mutex::new(dest_dir.join(initial_name)),
            got: AtomicU64::new(0),
            total: AtomicU64::new(0),
            state: AtomicU8::new(STATE_RUNNING),
            child: Mutex::new(None),
        });
        let bg = Arc::clone(&task);
        std::thread::spawn(move || run_task(bg, page_url, fallback_url, video, dest_dir));
        task
    }

    pub fn cancel(&self) {
        if self
            .state
            .compare_exchange(
                STATE_RUNNING,
                STATE_CANCELLED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
        {
            if let Ok(mut guard) = self.child.lock() {
                if let Some(child) = guard.as_mut() {
                    let _ = child.kill();
                }
            }
            *self.status.lock().unwrap() = "Отменено".into();
        }
    }

    pub fn snapshot(&self) -> downloads::Snapshot {
        let st = self.state.load(Ordering::SeqCst);
        let total = self.total.load(Ordering::Relaxed);
        let raw_got = self.got.load(Ordering::Relaxed);
        let got = if total > 0 { raw_got.min(total) } else { raw_got };
        let progress = if st == STATE_COMPLETED {
            1.0
        } else if total > 0 {
            (got as f64 / total as f64).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        downloads::Snapshot {
            name: self.name.lock().unwrap().clone(),
            status: self.status.lock().unwrap().clone(),
            running: st == STATE_RUNNING,
            resumable: false,
            completed: st == STATE_COMPLETED,
            progress,
            path: self.path.lock().unwrap().clone(),
            got,
            total,
        }
    }
}

fn update_dest(task: &Task, path_str: &str) {
    let trimmed = path_str.trim().trim_matches('"');
    if trimmed.is_empty() {
        return;
    }
    let p = PathBuf::from(trimmed);
    if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
        *task.name.lock().unwrap() = fname.to_string();
    }
    *task.path.lock().unwrap() = p;
}

pub fn is_unsupported_error(msg: &str) -> bool {
    msg.to_ascii_lowercase().contains("unsupported url")
}

fn exec_ytdlp_once(
    task: &Arc<Task>,
    bin: &Path,
    video: bool,
    ffmpeg: Option<&Path>,
    dest_dir: &Path,
    target_url: &str,
) -> Result<(), String> {
    let args = build_args(video, ffmpeg, dest_dir, target_url);
    let mut cmd = Command::new(bin);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить yt-dlp: {e}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    *task.child.lock().unwrap() = Some(child);

    let err_tail = Arc::new(Mutex::new(String::new()));
    let err_ref = Arc::clone(&err_tail);
    let err_thread = stderr.map(|se| {
        std::thread::spawn(move || {
            let reader = BufReader::new(se);
            for line in reader.lines().map_while(Result::ok) {
                let t = line.trim();
                if let Some(msg) = t.strip_prefix("ERROR:") {
                    *err_ref.lock().unwrap() = msg.trim().chars().take(90).collect();
                } else if !t.is_empty() && err_ref.lock().unwrap().is_empty() {
                    *err_ref.lock().unwrap() = t.chars().take(90).collect();
                }
            }
        })
    });

    if let Some(so) = stdout {
        let reader = BufReader::new(so);
        for line in reader.lines().map_while(Result::ok) {
            if task.state.load(Ordering::SeqCst) != STATE_RUNNING {
                break;
            }
            if let Some((got, total)) = parse_progress_line(&line) {
                task.got.store(got, Ordering::Relaxed);
                if total > 0 {
                    task.total.store(total, Ordering::Relaxed);
                    let pct = got.saturating_mul(100) / total;
                    *task.status.lock().unwrap() = format!(
                        "{pct}% · {} / {}",
                        downloads::format_size(got),
                        downloads::format_size(total)
                    );
                } else {
                    *task.status.lock().unwrap() = downloads::format_size(got);
                }
            } else if let Some(path) = line.strip_prefix("AVDONE:") {
                update_dest(task, path);
            } else if let Some(rest) = line.strip_prefix("[download] Destination:") {
                update_dest(task, rest);
            } else if let Some(rest) = line.strip_prefix("[ExtractAudio] Destination:") {
                update_dest(task, rest);
                *task.status.lock().unwrap() = "Конвертация аудио…".into();
            } else if let Some(rest) = line.strip_prefix("[Merger] Merging formats into ") {
                update_dest(task, rest);
                *task.status.lock().unwrap() = "Сборка видео и аудио…".into();
            }
        }
    }

    let ok = {
        let mut guard = task.child.lock().unwrap();
        guard
            .as_mut()
            .and_then(|c| c.wait().ok())
            .is_some_and(|s| s.success())
    };
    *task.child.lock().unwrap() = None;
    if let Some(t) = err_thread {
        let _ = t.join();
    }
    if ok {
        Ok(())
    } else {
        let msg = err_tail.lock().unwrap().clone();
        Err(if msg.is_empty() {
            "Ошибка yt-dlp".into()
        } else {
            msg
        })
    }
}

fn run_task(
    task: Arc<Task>,
    page_url: String,
    fallback_url: Option<String>,
    video: bool,
    dest_dir: PathBuf,
) {
    if task.state.load(Ordering::SeqCst) != STATE_RUNNING {
        return;
    }
    if !allowed(&page_url) {
        *task.status.lock().unwrap() = "Недопустимый URL".into();
        task.state.store(STATE_FAILED, Ordering::SeqCst);
        return;
    }
    if fs::create_dir_all(&dest_dir).is_err() {
        *task.status.lock().unwrap() = "Ошибка папки загрузок".into();
        task.state.store(STATE_FAILED, Ordering::SeqCst);
        return;
    }
    let bin = match ensure_ytdlp(&task) {
        Ok(p) => p,
        Err(e) => {
            if task.state.load(Ordering::SeqCst) == STATE_RUNNING {
                *task.status.lock().unwrap() = e;
                task.state.store(STATE_FAILED, Ordering::SeqCst);
            }
            return;
        }
    };
    if task.state.load(Ordering::SeqCst) != STATE_RUNNING {
        return;
    }
    let ffmpeg = ensure_ffmpeg(&task);
    if task.state.load(Ordering::SeqCst) != STATE_RUNNING {
        return;
    }
    *task.status.lock().unwrap() = "Запуск yt-dlp…".into();
    let mut res = exec_ytdlp_once(&task, &bin, video, ffmpeg.as_deref(), &dest_dir, &page_url);
    if let Err(ref err) = res {
        if task.state.load(Ordering::SeqCst) == STATE_RUNNING && is_unsupported_error(err) {
            if let Some(fb) = fallback_url.as_deref().filter(|u| allowed(u)) {
                res = exec_ytdlp_once(&task, &bin, video, ffmpeg.as_deref(), &dest_dir, fb);
            }
        }
    }
    if task.state.load(Ordering::SeqCst) == STATE_CANCELLED {
        return;
    }
    match res {
        Ok(()) => {
            let final_path = task.path.lock().unwrap().clone();
            if let Ok(meta) = fs::metadata(&final_path) {
                let size = meta.len();
                task.total.store(size, Ordering::Relaxed);
                task.got.store(size, Ordering::Relaxed);
                *task.status.lock().unwrap() = format!("Готово · {}", downloads::format_size(size));
            } else {
                *task.status.lock().unwrap() = "Готово".into();
            }
            task.state.store(STATE_COMPLETED, Ordering::SeqCst);
        }
        Err(msg) => {
            *task.status.lock().unwrap() = msg;
            task.state.store(STATE_FAILED, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_installers_publish_one_complete_tool_and_keep_the_previous_copy() {
        let dir = Stage::create(&std::env::temp_dir()).unwrap();
        let starts = std::sync::Barrier::new(4);
        let installs = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let state = AtomicU8::new(STATE_RUNNING);
                    starts.wait();
                    let _lock = installation_lock(&dir.0, "ffmpeg", &state).unwrap();
                    if !dir.0.join("ffmpeg/ffmpeg.exe").exists() {
                        installs.fetch_add(1, Ordering::SeqCst);
                        let stage = Stage::create(&dir.0).unwrap();
                        let bin = stage.0.join("bin");
                        fs::create_dir(&bin).unwrap();
                        fs::write(bin.join("ffmpeg.exe"), b"exe").unwrap();
                        fs::write(bin.join("codec.dll"), b"dll").unwrap();
                        fs::write(bin.join("notes.txt"), b"notes").unwrap();
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        publish_ffmpeg(&dir.0, &stage, &bin).unwrap();
                    }
                    assert_eq!(fs::read(dir.0.join("ffmpeg/codec.dll")).unwrap(), b"dll");
                    assert!(!dir.0.join("ffmpeg/notes.txt").exists());
                });
            }
        });
        assert_eq!(installs.load(Ordering::SeqCst), 1);
        let failed = Stage::create(&dir.0).unwrap();
        let empty = failed.0.join("empty");
        fs::create_dir(&empty).unwrap();
        assert!(publish_ffmpeg(&dir.0, &failed, &empty).is_err());
        assert_eq!(fs::read(dir.0.join("ffmpeg/ffmpeg.exe")).unwrap(), b"exe");
        let cancel = AtomicU8::new(STATE_CANCELLED);
        assert_eq!(installation_lock(&dir.0, "ffmpeg", &cancel).unwrap_err().kind(),
            std::io::ErrorKind::Interrupted);
    }

    #[test]
    fn parses_ytdlp_release_asset_with_sha256() {
        let digest = "a".repeat(64);
        let payload = serde_json::json!({
            "assets": [
                {"name": "other.zip", "browser_download_url": "https://github.com/o.zip", "size": 100, "digest": format!("sha256:{digest}")},
                {"name": "yt-dlp.exe", "browser_download_url": "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe", "size": 23000000, "digest": format!("sha256:{digest}")}
            ]
        });
        let (url, size, hex) = parse_release_asset(payload.to_string().as_bytes()).unwrap();
        assert_eq!(size, 23_000_000);
        assert_eq!(hex, digest);
        assert!(url.ends_with("yt-dlp.exe"));

        let ff_payload = serde_json::json!({
            "assets": [
                {"name": FFMPEG_ASSET_NAME, "browser_download_url": "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip", "size": 92_954_904, "digest": format!("sha256:{digest}")}
            ]
        });
        let (ff_url, ff_size, ff_hex) = parse_release_asset_named(
            ff_payload.to_string().as_bytes(),
            FFMPEG_ASSET_NAME,
            MAX_FFMPEG_ZIP_BYTES as u64,
        )
        .unwrap();
        assert_eq!(ff_size, 92_954_904);
        assert_eq!(ff_hex, digest);
        assert!(ff_url.ends_with(FFMPEG_ASSET_NAME));
    }

    #[test]
    fn rejects_insecure_or_missing_sha256_asset() {
        let payload = serde_json::json!({
            "assets": [
                {"name": "yt-dlp.exe", "browser_download_url": "http://github.com/yt-dlp.exe", "size": 100, "digest": format!("sha256:{}", "b".repeat(64))}
            ]
        });
        assert!(parse_release_asset(payload.to_string().as_bytes()).is_none());
    }

    #[test]
    fn parses_progress_lines_with_exact_or_estimated_total() {
        assert_eq!(parse_progress_line("AVP:1024|4096|NA|512.0"), Some((1024, 4096)));
        assert_eq!(parse_progress_line("AVP:500|NA|2000|NA"), Some((500, 2000)));
        assert_eq!(parse_progress_line("AVP:500|NA|NA|NA"), Some((500, 0)));
        assert!(parse_progress_line("[download] 10% of 5MiB").is_none());
    }

    #[test]
    fn detects_unsupported_url_messages() {
        assert!(is_unsupported_error("Unsupported URL: https://www.reddit.com/"));
        assert!(!is_unsupported_error("HTTP Error 403"));
    }

    #[test]
    fn builds_safe_args_with_and_without_ffmpeg() {
        let args_no_ff = build_args(true, None, Path::new("C:\\Downloads"), "https://youtube.com/watch?v=1");
        assert!(args_no_ff.contains(&"best[ext=mp4]/best/bestvideo[ext=mp4]/bestvideo".to_string()));
        assert!(!args_no_ff.contains(&"--ffmpeg-location".to_string()));

        let args_ff = build_args(
            false,
            Some(Path::new("C:\\Tools\\ffmpeg\\ffmpeg.exe")),
            Path::new("C:\\Downloads"),
            "https://example.com/audio",
        );
        assert!(args_ff.contains(&"--ffmpeg-location".to_string()));
        assert!(args_ff.contains(&"mp3".to_string()));
    }
}
