use super::*;
use std::fs::{self, OpenOptions};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Networking::WinHttp::*;
use std::os::windows::fs::MetadataExt;
use std::time::Duration;
mod manager;
#[cfg(test)]
#[path = "downloads/tests.rs"]
mod transfer_tests;
mod history;
pub use manager::{category,rate_label,Control,Manager,PARALLEL,RATES,STATES,TYPES};
pub(crate) use history::Loaded;

pub fn eta(total:u64, got:u64, rate:u64) -> Option<String> {
    if rate == 0 || total <= got { return None; }
    let secs = (total - got).div_ceil(rate);
    let s_u = i18n::pick(["с", "s", "s", "s", "s"]);
    let m_u = i18n::pick(["мин", "m", "m", "min", "min"]);
    let h_u = i18n::pick(["ч", "h", "Std", "h", "h"]);
    Some(match secs {
        0..=59 => format!("{secs} {s_u}"),
        60..=3599 => format!("{} {m_u} {} {s_u}", secs/60, secs%60),
        _ => format!("{} {h_u} {} {m_u}",secs/3600,secs/60%60),
    })
}

pub const MIN_MULTI_SIZE: u64 = 2 * 1024 * 1024;

const STATE_RUNNING: u8 = 0;
const STATE_PAUSED: u8 = 1;
const STATE_COMPLETED: u8 = 2;
const STATE_FAILED: u8 = 3;
const STATE_CANCELLED: u8 = 4;
const STATE_FINISHING: u8 = 5;

// A single bucket is shared by every range worker in the profile.
pub struct Limiter {
    rate: AtomicUsize,
    foreground_limit: AtomicUsize,
    bucket: Mutex<(Instant, f64)>,
}
impl Limiter {
    pub fn new(kib: usize) -> Arc<Self> {
        Arc::new(Self {
            rate: AtomicUsize::new(kib * 1024),
            foreground_limit: AtomicUsize::new(0),
            bucket: Mutex::new((Instant::now(), 0.0)),
        })
    }
    pub fn set(&self, kib: usize) {
        let mut bucket = self.bucket.lock().unwrap();
        *bucket = (Instant::now(), 0.0);
        self.rate.store(kib * 1024, Ordering::Relaxed);
    }
    // A temporary ceiling in bytes/s, independent of the saved user limit.
    pub fn prioritize(&self, ceiling: usize) {
        if self.foreground_limit.swap(ceiling, Ordering::Relaxed) != ceiling {
            *self.bucket.lock().unwrap() = (Instant::now(), 0.0);
        }
    }
    pub fn effective_rate(&self) -> usize {
        let manual = self.rate.load(Ordering::Relaxed);
        let auto = self.foreground_limit.load(Ordering::Relaxed);
        match (manual, auto) {
            (0, n) | (n, 0) => n,
            _ => manual.min(auto),
        }
    }
    fn consume(&self, bytes: u32, state: &AtomicU8) -> bool {
        let mut need = f64::from(bytes);
        while state.load(Ordering::Relaxed) == STATE_RUNNING {
            let rate = self.effective_rate() as f64;
            if rate == 0.0 { return true; }
            let mut bucket = self.bucket.lock().unwrap();
            let now = Instant::now();
            let credit = (bucket.1 + now.duration_since(bucket.0).as_secs_f64() * rate).min(rate * 0.15);
            let spent = credit.min(need);
            *bucket = (now, credit - spent);
            drop(bucket);
            need -= spent;
            if need <= 0.0 { return true; }
            std::thread::sleep(Duration::from_secs_f64((need / rate).clamp(0.002, 0.025)));
        }
        false
    }
}

struct WinHttpHandle(*mut core::ffi::c_void);
impl WinHttpHandle {
    fn new(ptr: *mut core::ffi::c_void) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }
}
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct ChunkState {
    cursor: u64,
    end: u64,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub name: String,
    pub status: String,
    pub running: bool,
    pub resumable: bool,
    pub completed: bool,
    pub progress: f32,
    pub path: PathBuf,
    pub got: u64,
    pub total: u64,
}

const MAX_REDIRECTS: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProbeInfo {
    pub final_url: String,
    pub cookies: String,
    pub total: u64,
    pub validator: Option<String>,
}

pub struct Job {
    limiter: Arc<Limiter>,
    created: u64,
    url: String,
    cookies: String,
    referer: String,
    single_stream: bool,
    validator: Option<String>,
    dest: PathBuf,
    part_path: PathBuf,
    total: AtomicU64,
    threads: usize,
    chunks: Mutex<Vec<ChunkState>>,
    downloaded: AtomicU64,
    state: AtomicU8,
    active_workers: AtomicUsize,
    final_name: Mutex<String>,
    final_path: Mutex<PathBuf>,
    err: Mutex<Option<String>>,
}

pub fn format_size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} {}", i18n::pick(["Б", "B", "B", "B", "o"])),
        1024..=1_048_575 => format!("{} {}", bytes / 1024, i18n::pick(["КБ", "KB", "KB", "KB", "Ko"])),
        1_048_576..=1_073_741_823 => format!("{:.1} {}", bytes as f64 / 1_048_576.0, i18n::pick(["МБ", "MB", "MB", "MB", "Mo"])),
        _ => format!("{:.2} {}", bytes as f64 / 1_073_741_824.0, i18n::pick(["ГБ", "GB", "GB", "GB", "Go"])),
    }
}

pub fn parse_content_range(header: &str) -> Option<(u64, u64, u64)> {
    let trimmed = header.trim();
    let rest = if trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("bytes ") {
        trimmed[6..].trim()
    } else {
        return None;
    };
    let (span, total_str) = rest.split_once('/')?;
    let total_str = total_str.trim();
    if total_str == "*" {
        return None;
    }
    let total = total_str.parse::<u64>().ok()?;
    let (start_str, end_str) = span.trim().split_once('-')?;
    let start = start_str.trim().parse::<u64>().ok()?;
    let end = end_str.trim().parse::<u64>().ok()?;
    (total > 0 && start <= end && end < total).then_some((start, end, total))
}

#[cfg(test)]
pub fn parse_content_range_total(header: &str) -> Option<u64> {
    parse_content_range(header).map(|(_, _, total)| total)
}

fn unique_dest_path(dest: &Path) -> PathBuf {
    if !dest.exists() {
        return dest.to_path_buf();
    }
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "download".into());
    let ext = dest
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..1000u32 {
        let candidate = parent.join(format!("{stem} ({i}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dest.to_path_buf()
}

fn parse_target(raw_url: &str) -> Option<(String, u16, String, bool)> {
    let u = url::Url::parse(raw_url).ok()?;
    let https = match u.scheme() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let host = u.host_str()?.to_owned();
    let port = u.port_or_known_default().unwrap_or(if https { 443 } else { 80 });
    let mut path = u.path().to_owned();
    if path.is_empty() {
        path.push('/');
    }
    if let Some(q) = u.query() {
        path.push('?');
        path.push_str(q);
    }
    Some((host, port, path, https))
}

unsafe fn query_header_string(req: *mut core::ffi::c_void, query_id: u32) -> Option<String> {
    let mut len = 0u32;
    WinHttpQueryHeaders(req, query_id, null(), null_mut(), &mut len, null_mut());
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize / 2) + 2];
    let mut bytes_len = (buf.len() * 2) as u32;
    if WinHttpQueryHeaders(
        req,
        query_id,
        null(),
        buf.as_mut_ptr().cast(),
        &mut bytes_len,
        null_mut(),
    ) == 0
    {
        return None;
    }
    let chars = (bytes_len as usize) / 2;
    Some(
        String::from_utf16_lossy(&buf[..chars.min(buf.len())])
            .trim_end_matches('\0')
            .to_owned(),
    )
}

struct OpenedRange {
    _session: WinHttpHandle,
    _server: WinHttpHandle,
    req: WinHttpHandle,
    final_url: String,
    cookies_kept: String,
    total: u64,
    validator: Option<String>,
}

fn same_cookie_scope(a: &url::Url, b: &url::Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str()
            .zip(b.host_str())
            .is_some_and(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
        && a.port_or_known_default() == b.port_or_known_default()
}

fn validator_header(etag: Option<String>, last_modified: Option<String>) -> Option<String> {
    etag.filter(|s| !s.trim().is_empty() && !s.starts_with("W/"))
        .or_else(|| last_modified.filter(|s| !s.trim().is_empty()))
}

fn open_range_request(
    initial_url: &str,
    initial_cookies: &str,
    start: u64,
    end: u64,
    expected_total: Option<u64>,
    expected_validator: Option<&str>,
    timeout_ms: i32,
) -> Result<OpenedRange, String> {
    open_http_request(
        initial_url,
        initial_cookies,
        None,
        Some((start, end)),
        expected_total,
        expected_validator,
        timeout_ms,
    )
}

fn open_http_request(
    initial_url: &str,
    initial_cookies: &str,
    referer: Option<&str>,
    range: Option<(u64, u64)>,
    expected_total: Option<u64>,
    expected_validator: Option<&str>,
    timeout_ms: i32,
) -> Result<OpenedRange, String> {
    let mut current_url =
        url::Url::parse(initial_url).map_err(|_| "Недопустимый URL загрузки".to_string())?;
    let mut active_cookies = initial_cookies.to_string();
    let ua = wide(concat!("Avello/", env!("CARGO_PKG_VERSION")));

    for _hop in 0..=MAX_REDIRECTS {
        let (host, port, path, https) = parse_target(current_url.as_str())
            .ok_or_else(|| "Недопустимый URL загрузки".to_string())?;
        unsafe {
            let session = WinHttpHandle::new(WinHttpOpen(
                ua.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))
            .ok_or_else(|| "Не удалось инициализировать WinHTTP".to_string())?;
            WinHttpSetTimeouts(
                session.0,
                timeout_ms,
                timeout_ms * 2,
                timeout_ms * 2,
                timeout_ms * 4,
            );
            let server =
                WinHttpHandle::new(WinHttpConnect(session.0, wide(&host).as_ptr(), port, 0))
                    .ok_or_else(|| "Не удалось подключиться к серверу".to_string())?;
            let flags = if https { WINHTTP_FLAG_SECURE } else { 0 };
            let req = WinHttpHandle::new(WinHttpOpenRequest(
                server.0,
                null(),
                wide(&path).as_ptr(),
                null(),
                null(),
                null(),
                flags,
            ))
            .ok_or_else(|| "Не удалось создать запрос загрузки".to_string())?;
            // Disable both auto-cookies and auto-redirects so cookies never cross origins.
            let disable = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS;
            WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&disable as *const u32).cast(),
                4,
            );
            if let Some((start, end)) = range {
                let range_hdr = wide(&format!("Range: bytes={start}-{end}\r\n"));
                WinHttpAddRequestHeaders(
                    req.0,
                    range_hdr.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                );
            }
            if let Some(tag) = expected_validator.filter(|t| !t.chars().any(char::is_control)) {
                let hdr = wide(&format!("If-Range: {tag}\r\n"));
                WinHttpAddRequestHeaders(
                    req.0,
                    hdr.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                );
            }
            if let Some(ref_url) = referer.filter(|r| !r.is_empty() && !r.chars().any(char::is_control)) {
                let hdr = wide(&format!("Referer: {ref_url}\r\n"));
                WinHttpAddRequestHeaders(
                    req.0,
                    hdr.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                );
            }
            if !active_cookies.is_empty() {
                let cookie_hdr = wide(&format!("Cookie: {active_cookies}\r\n"));
                WinHttpAddRequestHeaders(
                    req.0,
                    cookie_hdr.as_ptr(),
                    u32::MAX,
                    WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
                );
            }
            if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(req.0, null_mut()) == 0
            {
                return Err("Ошибка соединения при загрузке".into());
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
                return Err("Не удалось прочитать статус ответа".into());
            }
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let Some(loc) = query_header_string(req.0, WINHTTP_QUERY_LOCATION) else {
                    return Err("Некорректный редирект сервера".into());
                };
                let next_url = current_url
                    .join(loc.trim())
                    .map_err(|_| "Некорректный адрес редиректа".to_string())?;
                if !crate::allowed(next_url.as_str()) {
                    return Err("Запрещённая схема редиректа".into());
                }
                if !same_cookie_scope(&current_url, &next_url) {
                    active_cookies.clear();
                }
                current_url = next_url;
                continue;
            }
            let validator = validator_header(
                query_header_string(req.0, WINHTTP_QUERY_ETAG),
                query_header_string(req.0, WINHTTP_QUERY_LAST_MODIFIED),
            );
            if let Some((start, end)) = range {
                if status == 412 || (status == 200 && expected_validator.is_some()) {
                    return Err("Файл на сервере изменился".into());
                }
                if status != 206 {
                    return Err(format!("Сервер не поддержал 206 Range (HTTP {status})"));
                }
                let content_range = query_header_string(req.0, WINHTTP_QUERY_CONTENT_RANGE)
                    .ok_or_else(|| "Отсутствует заголовок Content-Range".to_string())?;
                let (resp_start, resp_end, resp_total) = parse_content_range(&content_range)
                    .ok_or_else(|| "Некорректный заголовок Content-Range".to_string())?;
                if resp_start != start || resp_end != end {
                    return Err("Неверные границы Content-Range".into());
                }
                if expected_total.is_some_and(|t| t != resp_total) {
                    return Err("Размер файла на сервере изменился".into());
                }
                if expected_validator.is_some() && validator.as_deref() != expected_validator {
                    return Err("Файл на сервере изменился".into());
                }
                return Ok(OpenedRange {
                    _session: session,
                    _server: server,
                    req,
                    final_url: current_url.into(),
                    cookies_kept: active_cookies,
                    total: resp_total,
                    validator,
                });
            }
            if status != 200 {
                return Err(format!("Ошибка сервера (HTTP {status})"));
            }
            let total = query_header_string(req.0, WINHTTP_QUERY_CONTENT_LENGTH)
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            return Ok(OpenedRange {
                _session: session,
                _server: server,
                req,
                final_url: current_url.into(),
                cookies_kept: active_cookies,
                total,
                validator,
            });
        }
    }
    Err("Слишком много перенаправлений".into())
}

pub fn probe_download(url: &str, cookies: &str) -> Option<ProbeInfo> {
    let opened = open_range_request(url, cookies, 0, 0, None, None, 2500).ok()?;
    (opened.total >= MIN_MULTI_SIZE).then_some(ProbeInfo {
        final_url: opened.final_url,
        cookies: opened.cookies_kept,
        total: opened.total,
        validator: opened.validator,
    })
}

#[cfg(test)]
pub fn probe_range(url: &str, cookies: &str) -> Option<u64> {
    probe_download(url, cookies).map(|p| p.total)
}

fn spawn_workers(job: Arc<Job>) {
    let mut to_run = Vec::new();
    {
        let chunks = job.chunks.lock().unwrap();
        for (idx, c) in chunks.iter().enumerate() {
            if c.cursor <= c.end {
                to_run.push(idx);
            }
        }
    }
    if to_run.is_empty() {
        finalize_job(&job);
        return;
    }
    job.active_workers.store(to_run.len(), Ordering::SeqCst);
    for idx in to_run {
        let job_ref = Arc::clone(&job);
        std::thread::spawn(move || {
            worker_loop(&job_ref, idx);
            if job_ref.active_workers.fetch_sub(1, Ordering::SeqCst) == 1 {
                finalize_job(&job_ref);
            }
        });
    }
}

fn worker_loop(job: &Arc<Job>, idx: usize) {
    let file = match OpenOptions::new().write(true).open(&job.part_path) {
        Ok(f) => f,
        Err(e) => {
            *job.err.lock().unwrap() = Some(format!("Ошибка файла: {e}"));
            let _ = job.state.compare_exchange(
                STATE_RUNNING,
                STATE_FAILED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            return;
        }
    };

    let mut retries = 0u32;
    let mut buf = vec![0u8; 65_536];

    loop {
        if job.state.load(Ordering::SeqCst) != STATE_RUNNING {
            return;
        }
        let (cursor, end) = {
            let chunks = job.chunks.lock().unwrap();
            let c = &chunks[idx];
            (c.cursor, c.end)
        };
        if cursor > end {
            return;
        }

        let referer = (!job.referer.is_empty()).then_some(job.referer.as_str());
        let opened = match open_http_request(
            &job.url,
            &job.cookies,
            referer,
            Some((cursor, end)),
            Some(job.total.load(Ordering::Relaxed)),
            job.validator.as_deref(),
            4000,
        ) {
            Ok(o) => o,
            Err(e) => {
                if job.state.load(Ordering::SeqCst) != STATE_RUNNING {
                    return;
                }
                // Non-retryable integrity mismatch aborts immediately.
                if e.contains("изменился") || e.contains("Content-Range") {
                    *job.err.lock().unwrap() = Some(e);
                    let _ = job.state.compare_exchange(
                        STATE_RUNNING,
                        STATE_FAILED,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    );
                    return;
                }
                retries += 1;
                if retries > 3 {
                    *job.err.lock().unwrap() = Some(e);
                    let _ = job.state.compare_exchange(
                        STATE_RUNNING,
                        STATE_FAILED,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    );
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(180 * retries as u64));
                continue;
            }
        };

        let mut pos = cursor;
        let mut need_retry = false;
        while pos <= end {
            if job.state.load(Ordering::SeqCst) != STATE_RUNNING {
                break;
            }
            let remaining = (end - pos + 1).min(buf.len() as u64) as u32;
            let mut n = 0u32;
            let ok = unsafe {
                WinHttpReadData(
                    opened.req.0,
                    buf.as_mut_ptr().cast(),
                    remaining,
                    &mut n,
                ) != 0
            };
            if !ok {
                need_retry = true;
                break;
            }
            if n == 0 {
                if pos <= end {
                    need_retry = true;
                }
                break;
            }
            if !job.limiter.consume(n, &job.state) {
                break;
            }
            let mut written = 0usize;
            let slice = &buf[..n as usize];
            while written < slice.len() {
                match file.seek_write(&slice[written..], pos + written as u64) {
                    Ok(0) | Err(_) => {
                        {
                            let mut chunks = job.chunks.lock().unwrap();
                            chunks[idx].cursor = pos;
                        }
                        *job.err.lock().unwrap() = Some("Ошибка записи фрагмента на диск".into());
                        let _ = job.state.compare_exchange(
                            STATE_RUNNING,
                            STATE_FAILED,
                            Ordering::SeqCst,
                            Ordering::SeqCst,
                        );
                        return;
                    }
                    Ok(w) => written += w,
                }
            }
            pos += slice.len() as u64;
            job.chunks.lock().unwrap()[idx].cursor = pos;
            job.downloaded.fetch_add(slice.len() as u64, Ordering::Relaxed);
            retries = 0;
        }
        {
            let mut chunks = job.chunks.lock().unwrap();
            chunks[idx].cursor = pos;
        }
        if job.state.load(Ordering::SeqCst) != STATE_RUNNING {
            return;
        }

        if !need_retry || pos > end {
            return;
        }
        retries += 1;
        if retries > 3 {
            *job.err.lock().unwrap() = Some("Обрыв потока загрузки".into());
            let _ = job.state.compare_exchange(
                STATE_RUNNING,
                STATE_FAILED,
                Ordering::SeqCst,
                Ordering::SeqCst,
            );
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(180 * retries as u64));
    }
}

fn single_stream_loop(job: &Arc<Job>) {
    use std::io::Write;
    let mut file = match OpenOptions::new().write(true).open(&job.part_path) {
        Ok(f) => f,
        Err(e) => {
            *job.err.lock().unwrap() = Some(format!("Ошибка файла: {e}"));
            job.state.store(STATE_FAILED, Ordering::SeqCst);
            return;
        }
    };
    let referer = (!job.referer.is_empty()).then_some(job.referer.as_str());
    let opened = match open_http_request(&job.url, &job.cookies, referer, None, None, None, 4000) {
        Ok(o) => o,
        Err(e) => {
            *job.err.lock().unwrap() = Some(e);
            job.state.store(STATE_FAILED, Ordering::SeqCst);
            return;
        }
    };
    let expected = job.total.load(Ordering::Relaxed);
    let known = if expected > 0 { expected } else { opened.total };
    if known > 0 && expected == 0 {
        job.total.store(known, Ordering::Relaxed);
    }
    let mut written = 0u64;
    let mut buf = vec![0u8; 65_536];
    while job.state.load(Ordering::SeqCst) == STATE_RUNNING {
        let mut n = 0u32;
        let ok = unsafe {
            WinHttpReadData(
                opened.req.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut n,
            ) != 0
        };
        if !ok {
            *job.err.lock().unwrap() = Some("Обрыв потока загрузки".into());
            job.state.store(STATE_FAILED, Ordering::SeqCst);
            return;
        }
        if n == 0 {
            break;
        }
        if !job.limiter.consume(n, &job.state) {
            return;
        }
        if file.write_all(&buf[..n as usize]).is_err() {
            *job.err.lock().unwrap() = Some("Ошибка записи файла на диск".into());
            job.state.store(STATE_FAILED, Ordering::SeqCst);
            return;
        }
        written += n as u64;
        job.downloaded.store(written, Ordering::Relaxed);
    }
    if job.state.load(Ordering::SeqCst) != STATE_RUNNING {
        return;
    }
    drop(file);
    let final_total = job.total.load(Ordering::Relaxed);
    if final_total == 0 {
        job.total.store(written, Ordering::Relaxed);
    } else if written < final_total {
        *job.err.lock().unwrap() = Some("Загрузка завершилась раньше времени".into());
        job.state.store(STATE_FAILED, Ordering::SeqCst);
        return;
    }
    if job.state.compare_exchange(STATE_RUNNING, STATE_FINISHING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let final_dest = unique_dest_path(&job.dest);
    #[link(name = "kernel32")]
    extern "system" { fn MoveFileW(existing: *const u16, new_name: *const u16) -> i32; }
    if unsafe { MoveFileW(wide(&job.part_path.to_string_lossy()).as_ptr(), wide(&final_dest.to_string_lossy()).as_ptr()) } == 0 {
        let e = std::io::Error::last_os_error();
        *job.err.lock().unwrap() = Some(format!("Не удалось сохранить файл: {e}"));
        job.state.store(STATE_FAILED, Ordering::SeqCst);
        return;
    }
    if let Some(name) = final_dest.file_name() {
        *job.final_name.lock().unwrap() = name.to_string_lossy().into_owned();
    }
    *job.final_path.lock().unwrap() = final_dest;
    job.state.store(STATE_COMPLETED, Ordering::SeqCst);
}

fn spawn_single_worker(job: Arc<Job>) {
    job.active_workers.store(1, Ordering::SeqCst);
    std::thread::spawn(move || {
        single_stream_loop(&job);
        job.active_workers.store(0, Ordering::SeqCst);
    });
}

fn finalize_job(job: &Arc<Job>) {
    let st = job.state.load(Ordering::SeqCst);
    if st == STATE_CANCELLED {
        if job.valid_part() { let _ = fs::remove_file(&job.part_path); }
        return;
    }
    if st != STATE_RUNNING {
        return;
    }
    let complete = {
        let chunks = job.chunks.lock().unwrap();
        chunks.iter().all(|c| c.cursor > c.end)
    };
    if !complete {
        let _ = job.state.compare_exchange(
            STATE_RUNNING,
            STATE_FAILED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        return;
    }
    if job.state.compare_exchange(STATE_RUNNING, STATE_FINISHING, Ordering::SeqCst, Ordering::SeqCst).is_err() {
        return;
    }
    let final_dest = unique_dest_path(&job.dest);
    // Windows MoveFileW fails if another download won the filename race.
    #[link(name="kernel32")]
    extern "system" { fn MoveFileW(existing: *const u16, new_name: *const u16) -> i32; }
    if unsafe { MoveFileW(wide(&job.part_path.to_string_lossy()).as_ptr(), wide(&final_dest.to_string_lossy()).as_ptr()) } == 0 {
        let e = std::io::Error::last_os_error();
        *job.err.lock().unwrap() = Some(format!("Не удалось сохранить файл: {e}"));
        job.state.store(STATE_FAILED, Ordering::SeqCst);
        return;
    }
    if let Some(name) = final_dest.file_name() {
        *job.final_name.lock().unwrap() = name.to_string_lossy().into_owned();
    }
    *job.final_path.lock().unwrap() = final_dest;
    job.state.store(STATE_COMPLETED, Ordering::SeqCst);
}

static PART_SEQ: OnceLock<AtomicU64> = OnceLock::new();

impl Job {
    #[cfg(test)]
    pub fn start_from_probe(
        info: ProbeInfo,
        dest: PathBuf,
        threads: usize,
    ) -> Result<Arc<Self>, String> {
        let job = Self::prepare(info, dest, threads, Limiter::new(0))?;
        job.resume()?;
        Ok(job)
    }

    #[cfg(test)]
    pub fn start(
        url: String,
        cookies: String,
        dest: PathBuf,
        total: u64,
        threads: usize,
    ) -> Result<Arc<Self>, String> {
        Self::start_from_probe(ProbeInfo {final_url:url, cookies, validator:None,total}, dest, threads)
    }

    pub fn prepare(
        info: ProbeInfo,
        dest: PathBuf,
        threads: usize,
        limiter: Arc<Limiter>,
    ) -> Result<Arc<Self>, String> {
        Self::prepare_with_referer(info, String::new(), dest, threads, limiter)
    }

    pub fn prepare_with_referer(
        info: ProbeInfo,
        referer: String,
        dest: PathBuf,
        threads: usize,
        limiter: Arc<Limiter>,
    ) -> Result<Arc<Self>, String> {
        let ProbeInfo { final_url:url, cookies, validator, total } = info;
        if total == 0 {
            return Err("Нулевой размер файла".into());
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Не удалось создать папку: {e}"))?;
        }
        let threads = threads.clamp(2, 8).min(total as usize).max(1);
        let seq = PART_SEQ
            .get_or_init(|| AtomicU64::new(1))
            .fetch_add(1, Ordering::Relaxed);
        let part_name = format!(
            "{}.{}.{}.avpart",
            dest.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "download".into()),
            std::process::id(),
            seq
        );
        let part_path = dest
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(part_name);

        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&part_path)
            .map_err(|e| format!("Ошибка создания временного файла: {e}"))?;
        if let Err(e) = file.set_len(total) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(format!("Недостаточно места на диске: {e}"));
        }
        let created = match file.metadata() {
            Ok(meta) => meta.creation_time(),
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err(e.to_string());
            }
        };
        drop(file);

        let mut chunks = Vec::with_capacity(threads);
        let base = total / threads as u64;
        let rem = total % threads as u64;
        let mut offset = 0u64;
        for i in 0..threads {
            let len = base + u64::from((i as u64) < rem);
            let end = offset + len - 1;
            chunks.push(ChunkState {
                cursor: offset,
                end,
            });
            offset = end + 1;
        }

        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Загрузка".into());

        let dest_init = dest.clone();
        let job = Arc::new(Self {
            limiter,
            created,
            url,
            cookies,
            referer,
            single_stream: false,
            validator,
            dest,
            part_path,
            total: AtomicU64::new(total),
            threads,
            chunks: Mutex::new(chunks),
            downloaded: AtomicU64::new(0),
            state: AtomicU8::new(STATE_PAUSED),
            active_workers: AtomicUsize::new(0),
            final_name: Mutex::new(name),
            final_path: Mutex::new(dest_init),
            err: Mutex::new(None),
        });
        Ok(job)
    }

    pub fn prepare_single_stream(
        url: String,
        cookies: String,
        referer: String,
        total: u64,
        dest: PathBuf,
        limiter: Arc<Limiter>,
    ) -> Result<Arc<Self>, String> {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Не удалось создать папку: {e}"))?;
        }
        let seq = PART_SEQ
            .get_or_init(|| AtomicU64::new(1))
            .fetch_add(1, Ordering::Relaxed);
        let part_name = format!(
            "{}.{}.{}.avpart",
            dest.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "download".into()),
            std::process::id(),
            seq
        );
        let part_path = dest
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(part_name);
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&part_path)
            .map_err(|e| format!("Ошибка создания временного файла: {e}"))?;
        let created = match file.metadata() {
            Ok(meta) => meta.creation_time(),
            Err(e) => {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err(e.to_string());
            }
        };
        drop(file);
        let name = dest
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Загрузка".into());
        let dest_init = dest.clone();
        Ok(Arc::new(Self {
            limiter,
            created,
            url,
            cookies,
            referer,
            single_stream: true,
            validator: None,
            dest,
            part_path,
            total: AtomicU64::new(total),
            threads: 1,
            chunks: Mutex::new(Vec::new()),
            downloaded: AtomicU64::new(0),
            state: AtomicU8::new(STATE_PAUSED),
            active_workers: AtomicUsize::new(0),
            final_name: Mutex::new(name),
            final_path: Mutex::new(dest_init),
            err: Mutex::new(None),
        }))
    }

    pub fn pause(&self) {
        let _ = self.state.compare_exchange(
            STATE_RUNNING,
            STATE_PAUSED,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }

    pub fn resume(self: &Arc<Self>) -> Result<(), String> {
        if !matches!(self.state.load(Ordering::SeqCst), STATE_PAUSED | STATE_FAILED) {
            return Err("Возобновление недоступно".into());
        }
        if self.active_workers.load(Ordering::SeqCst) != 0 {
            return Err("Потоки ещё останавливаются".into());
        }
        if !self.valid_part() {
            return Err("Частичный файл отсутствует или заменён".into());
        }
        *self.err.lock().unwrap() = None;
        self.state.store(STATE_RUNNING, Ordering::SeqCst);
        if self.single_stream {
            self.downloaded.store(0, Ordering::Relaxed);
            spawn_single_worker(Arc::clone(self));
        } else {
            spawn_workers(Arc::clone(self));
        }
        Ok(())
    }

    pub fn cancel(&self) {
        if self.state.try_update(Ordering::SeqCst, Ordering::SeqCst, |s| {
            matches!(s,STATE_RUNNING | STATE_PAUSED | STATE_FAILED).then_some(STATE_CANCELLED)
        }).is_err() { return; }
        // Rust opens files with FILE_SHARE_DELETE. Mark cancelled data for
        // removal even if the browser exits before a blocked worker returns.
        if self.valid_part() {
            let _ = fs::remove_file(&self.part_path);
        }
    }

    fn valid_part(&self) -> bool {
        let total = self.total.load(Ordering::Relaxed);
        self.part_path.symlink_metadata().is_ok_and(|m|
            m.is_file()
                && (self.single_stream || m.len() == total)
                && m.creation_time() == self.created
                && m.file_attributes() & 0x400 == 0)
    }

    pub fn segments(&self)->Vec<f32> {
        let mut start=0;
        self.chunks.lock().unwrap().iter().map(|c|{
            let fraction=(c.cursor-start) as f32/(c.end+1-start) as f32;
            start=c.end+1;
            fraction
        }).collect()
    }

    pub fn snapshot(&self) -> Snapshot {
        let st = self.state.load(Ordering::SeqCst);
        let total = self.total.load(Ordering::Relaxed);
        let raw_got = self.downloaded.load(Ordering::Relaxed);
        let got = if total > 0 { raw_got.min(total) } else { raw_got };
        let progress = if total > 0 {
            (got as f64 / total as f64) as f32
        } else {
            0.0
        };
        let pct = if total > 0 {
            got.saturating_mul(100) / total
        } else {
            0
        };
        let name = self.final_name.lock().unwrap().clone();
        let running = matches!(st, STATE_RUNNING | STATE_FINISHING);
        let resumable = matches!(st, STATE_PAUSED | STATE_FAILED);
        let status = match st {
            STATE_RUNNING => {
                if total > 0 {
                    format!("{pct}% · {} / {} · {} пот.", format_size(got), format_size(total), self.threads)
                } else {
                    format!("{} · {} пот.", format_size(got), self.threads)
                }
            }
            STATE_FINISHING => "Сохранение файла…".into(),
            STATE_COMPLETED => format!("Готово · {} · {} пот.", format_size(total), self.threads),
            STATE_PAUSED => format!("Пауза · {pct}% · {} пот.", self.threads),
            STATE_CANCELLED => "Отменено".into(),
            _ => self
                .err
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| "Прервано".into()),
        };
        Snapshot {
            got,
            total,
            name,
            status,
            running,
            resumable,
            completed: st == STATE_COMPLETED,
            progress,
            path: self.final_path.lock().unwrap().clone(),
        }
    }
}

pub fn start_media_download(
    url: &str,
    cookies: &str,
    referer: &str,
    dest: PathBuf,
    threads: usize,
    limiter: Arc<Limiter>,
) -> Result<Arc<Job>, String> {
    let ref_opt = (!referer.is_empty()).then_some(referer);
    if let Ok(opened) = open_http_request(url, cookies, ref_opt, Some((0, 0)), None, None, 3000) {
        if opened.total > 0 {
            let job = Job::prepare_with_referer(
                ProbeInfo {
                    final_url: opened.final_url,
                    cookies: opened.cookies_kept,
                    total: opened.total,
                    validator: opened.validator,
                },
                referer.to_string(),
                dest,
                threads.max(2),
                limiter,
            )?;
            return Ok(job);
        }
    }
    let opened = open_http_request(url, cookies, ref_opt, None, None, None, 3000)?;
    Job::prepare_single_stream(
        opened.final_url,
        opened.cookies_kept,
        referer.to_string(),
        opened.total,
        dest,
        limiter,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn parse_content_range_valid_and_invalid() {
        assert_eq!(parse_content_range("bytes 0-0/10485760"), Some((0, 0, 10485760)));
        assert_eq!(parse_content_range_total("bytes 0-0/10485760"), Some(10485760));
        assert_eq!(parse_content_range_total("BYTES 0-1023/4096"), Some(4096));
        assert_eq!(parse_content_range("bytes 10-5/100"), None);
        assert_eq!(parse_content_range("bytes 0-100/100"), None);
        assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
        assert_eq!(parse_content_range_total("items 0-0/100"), None);
        assert_eq!(parse_content_range_total(""), None);
    }

    #[test]
    fn multi_thread_range_download_and_sha256() {
        let payload: Vec<u8> = (0..(MIN_MULTI_SIZE as usize))
            .map(|i| ((i * 31 + 7) % 251) as u8)
            .collect();
        let expected_sha = updater::sha256_hex(&payload);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let data = Arc::new(payload.clone());

        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let d = Arc::clone(&data);
                std::thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = stream.read(&mut buf) else { return };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut range = None;
                    for line in req.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("Range") {
                                if let Some(spec) = v.trim().strip_prefix("bytes=") {
                                    if let Some((a, b)) = spec.split_once('-') {
                                        if let (Ok(s), Ok(e)) =
                                            (a.parse::<usize>(), b.parse::<usize>())
                                        {
                                            range = Some((s, e.min(d.len() - 1)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some((s, e)) = range {
                        let slice = &d[s..=e];
                        let hdr = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            d.len(),
                            slice.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(slice);
                    } else {
                        let hdr = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            d.len()
                        );
                        let _ = stream.write_all(hdr.as_bytes());
                        let _ = stream.write_all(&d);
                    }
                });
            }
        });

        let tmp_dir = std::env::temp_dir().join(format!("avello-dl-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let dest = tmp_dir.join("bundle.bin");

        let job = Job::start(
            format!("http://127.0.0.1:{port}/bundle.bin"),
            String::new(),
            dest.clone(),
            payload.len() as u64,
            4,
        )
        .unwrap();
        assert_eq!(job.threads, 4);

        for _ in 0..100 {
            let snap = job.snapshot();
            if !snap.running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let snap = job.snapshot();
        assert!(!snap.running, "status={}", snap.status);
        assert!(snap.completed, "status={}", snap.status);
        assert_eq!(snap.path, dest);
        assert!(snap.status.starts_with("Готово"), "status={}", snap.status);
        let written = fs::read(&dest).unwrap();
        assert_eq!(written.len(), payload.len());
        assert_eq!(updater::sha256_hex(&written), expected_sha);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn probe_non_range_server_falls_back() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
                );
            }
        });
        assert_eq!(
            probe_range(&format!("http://127.0.0.1:{port}/file.zip"), ""),
            None
        );
    }

    #[test]
    fn multi_thread_cancel_cleans_part_file() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    let _ = stream.write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-99/1000\r\nContent-Length: 100\r\nConnection: close\r\n\r\n",
                    );
                    std::thread::sleep(std::time::Duration::from_millis(400));
                });
            }
        });

        let tmp_dir =
            std::env::temp_dir().join(format!("avello-dl-cancel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let dest = tmp_dir.join("cancel.bin");
        let job = Job::start(
            format!("http://127.0.0.1:{port}/cancel.bin"),
            String::new(),
            dest.clone(),
            1000,
            4,
        )
        .unwrap();
        job.cancel();
        for _ in 0..40 {
            if !job.part_path.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!job.part_path.exists());
        assert!(!dest.exists());
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn range_boundary_mismatch_fails_cleanly() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    // Buggy server always replies bytes 0-99/1000 regardless of requested start!
                    let body = vec![0xAAu8; 100];
                    let _ = stream.write_all(
                        b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-99/1000\r\nContent-Length: 100\r\nConnection: close\r\n\r\n",
                    );
                    let _ = stream.write_all(&body);
                });
            }
        });
        let tmp_dir = std::env::temp_dir().join(format!("avello-dl-bounds-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let dest = tmp_dir.join("bad.bin");
        let job = Job::start(
            format!("http://127.0.0.1:{port}/bad.bin"),
            String::new(),
            dest.clone(),
            1000,
            4,
        )
        .unwrap();
        for _ in 0..80 {
            if !job.snapshot().running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let snap = job.snapshot();
        assert!(!snap.running);
        assert!(!snap.completed);
        assert!(!dest.exists());
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn server_file_change_aborts_cleanly() {
        let payload = vec![0x5Au8; MIN_MULTI_SIZE as usize];
        let req_num = Arc::new(AtomicUsize::new(0));
        let req_cnt = Arc::clone(&req_num);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let n_req = req_cnt.fetch_add(1, Ordering::SeqCst);
                let data = payload.clone();
                std::thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let _ = stream.read(&mut buf);
                    // Probe gets v1 ETag; worker 2+ gets mutated v2 ETag!
                    let etag = if n_req == 0 { "\"v1\"" } else { "\"v2\"" };
                    let req = String::from_utf8_lossy(&buf);
                    let mut s = 0usize;
                    let mut e = 0usize;
                    for line in req.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("Range") {
                                if let Some((a, b)) = v.trim().strip_prefix("bytes=").and_then(|x| x.split_once('-')) {
                                    s = a.parse().unwrap_or(0);
                                    e = b.parse().unwrap_or(0).min(data.len() - 1);
                                }
                            }
                        }
                    }
                    let slice = &data[s..=e];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nETag: {etag}\r\nContent-Range: bytes {s}-{e}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        data.len(),
                        slice.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(slice);
                });
            }
        });
        let probe = probe_download(&format!("http://127.0.0.1:{port}/app.bin"), "").unwrap();
        assert_eq!(probe.validator.as_deref(), Some("\"v1\""));
        let tmp_dir = std::env::temp_dir().join(format!("avello-dl-etag-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let dest = tmp_dir.join("app.bin");
        let job = Job::start_from_probe(probe, dest.clone(), 4).unwrap();
        for _ in 0..80 {
            if !job.snapshot().running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let snap = job.snapshot();
        assert!(!snap.running);
        assert!(!snap.completed);
        assert!(!dest.exists());
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn redirect_strips_cookies_on_cross_origin() {
        let payload: Vec<u8> = (0..(MIN_MULTI_SIZE as usize))
            .map(|i| (i % 251) as u8)
            .collect();
        let expected_sha = updater::sha256_hex(&payload);
        let cdn_seen_cookie = Arc::new(Mutex::new(Vec::<String>::new()));
        let origin_seen_cookie = Arc::new(Mutex::new(Vec::<String>::new()));

        let cdn_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let cdn_port = cdn_listener.local_addr().unwrap().port();
        let cdn_cookies_ref = Arc::clone(&cdn_seen_cookie);
        let cdn_data = Arc::new(payload.clone());
        std::thread::spawn(move || {
            for mut stream in cdn_listener.incoming().flatten() {
                let d = Arc::clone(&cdn_data);
                let cref = Arc::clone(&cdn_cookies_ref);
                std::thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = stream.read(&mut buf) else { return };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut range = (0usize, d.len() - 1);
                    for line in req.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("Cookie") {
                                cref.lock().unwrap().push(v.trim().to_string());
                            } else if k.trim().eq_ignore_ascii_case("Range") {
                                if let Some((a, b)) = v.trim().strip_prefix("bytes=").and_then(|x| x.split_once('-')) {
                                    range = (a.parse().unwrap_or(0), b.parse().unwrap_or(d.len() - 1).min(d.len() - 1));
                                }
                            }
                        }
                    }
                    let slice = &d[range.0..=range.1];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nETag: \"cdn1\"\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        range.0,
                        range.1,
                        d.len(),
                        slice.len()
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                    let _ = stream.write_all(slice);
                });
            }
        });

        // Origin on localhost redirects to 127.0.0.1 (different host -> must strip cookies!)
        let orig_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let orig_port = orig_listener.local_addr().unwrap().port();
        let orig_cookies_ref = Arc::clone(&origin_seen_cookie);
        std::thread::spawn(move || {
            for mut stream in orig_listener.incoming().flatten() {
                let cref = Arc::clone(&orig_cookies_ref);
                std::thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = stream.read(&mut buf) else { return };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    for line in req.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("Cookie") {
                                cref.lock().unwrap().push(v.trim().to_string());
                            }
                        }
                    }
                    let hdr = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{cdn_port}/asset.bin\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(hdr.as_bytes());
                });
            }
        });

        let info = probe_download(
            &format!("http://localhost:{orig_port}/dl"),
            "sid=top_secret_token",
        )
        .unwrap();
        assert_eq!(origin_seen_cookie.lock().unwrap().len(), 1);
        assert!(info.cookies.is_empty());
        assert_eq!(info.final_url, format!("http://127.0.0.1:{cdn_port}/asset.bin"));

        let tmp_dir = std::env::temp_dir().join(format!("avello-dl-redir-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let dest = tmp_dir.join("asset.bin");
        let job = Job::start_from_probe(info, dest.clone(), 4).unwrap();
        for _ in 0..100 {
            if !job.snapshot().running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let snap = job.snapshot();
        assert!(snap.completed, "status={}", snap.status);
        assert!(cdn_seen_cookie.lock().unwrap().is_empty(), "cookies leaked to cross-origin CDN!");
        assert_eq!(updater::sha256_hex(&fs::read(&dest).unwrap()), expected_sha);
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn thread_cap_enforced_between_2_and_8() {
        let tmp_dir = std::env::temp_dir().join(format!("avello-dl-cap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();
        let job_hi = Job::start("http://127.0.0.1:9/f".into(), String::new(), tmp_dir.join("a.bin"), 1024, 64).unwrap();
        assert_eq!(job_hi.threads, 8);
        job_hi.cancel();
        let job_lo = Job::start("http://127.0.0.1:9/f".into(), String::new(), tmp_dir.join("b.bin"), 3, 8).unwrap();
        assert_eq!(job_lo.threads, 3);
        job_lo.cancel();
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    #[ignore = "Local downloader speed comparison"]
    fn speed_1_vs_multi_thread_local_server() {
        let size = 8 * 1024 * 1024usize;
        let payload = vec![0x3Cu8; size];
        let expected_sha = updater::sha256_hex(&payload);
        let data = Arc::new(payload);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let d = Arc::clone(&data);
                std::thread::spawn(move || {
                    let mut buf = [0u8; 2048];
                    let Ok(n) = stream.read(&mut buf) else { return };
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let mut range = (0usize, d.len() - 1);
                    for line in req.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("Range") {
                                if let Some((a, b)) = v.trim().strip_prefix("bytes=").and_then(|x| x.split_once('-')) {
                                    range = (a.parse().unwrap_or(0), b.parse().unwrap_or(d.len() - 1).min(d.len() - 1));
                                }
                            }
                        }
                    }
                    let slice = &d[range.0..=range.1];
                    let hdr = format!(
                        "HTTP/1.1 206 Partial Content\r\nETag: \"spd\"\r\nContent-Range: bytes {}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        range.0, range.1, d.len(), slice.len()
                    );
                    if stream.write_all(hdr.as_bytes()).is_err() {
                        return;
                    }
                    // Pace per-connection stream (~16 MiB/s per connection: 128 KiB every 8 ms)
                    // when path is /paced so we can measure both paced and unpaced loopback.
                    let paced = req.contains("/paced ");
                    for chunk in slice.chunks(128 * 1024) {
                        if stream.write_all(chunk).is_err() {
                            return;
                        }
                        if paced {
                            std::thread::sleep(std::time::Duration::from_millis(8));
                        }
                    }
                });
            }
        });

        let tmp_dir = std::env::temp_dir().join(format!("avello-dl-spd-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).unwrap();

        for path in ["/fast", "/paced"] {
            let url = format!("http://127.0.0.1:{port}{path}");
            let single_dest = tmp_dir.join("single.bin");
            let t1 = Instant::now();
            let opened = open_range_request(&url, "", 0, (size - 1) as u64, None, None, 5000).unwrap();
            let mut single_out = fs::File::create(&single_dest).unwrap();
            let mut buf = vec![0u8; 65_536];
            loop {
                let mut n = 0u32;
                let ok = unsafe { WinHttpReadData(opened.req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) != 0 };
                if !ok || n == 0 {
                    break;
                }
                single_out.write_all(&buf[..n as usize]).unwrap();
            }
            drop(single_out);
            let single_ms = t1.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(updater::sha256_hex(&fs::read(&single_dest).unwrap()), expected_sha);

            let multi_dest = tmp_dir.join("multi.bin");
            let t6 = Instant::now();
            let info = probe_download(&url, "").unwrap();
            let job = Job::start_from_probe(info, multi_dest.clone(), 6).unwrap();
            while job.snapshot().running {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let multi_ms = t6.elapsed().as_secs_f64() * 1000.0;
            let snap = job.snapshot();
            assert!(snap.completed, "status={}", snap.status);
            assert_eq!(updater::sha256_hex(&fs::read(&multi_dest).unwrap()), expected_sha);
            let _ = fs::remove_file(&single_dest);
            let _ = fs::remove_file(&multi_dest);
            println!("{path} 8MiB: 1-thread={single_ms:.1} ms ({:.1} MiB/s), 6-thread={multi_ms:.1} ms ({:.1} MiB/s)",
                8.0 / (single_ms / 1000.0), 8.0 / (multi_ms / 1000.0));
        }
        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
