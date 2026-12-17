use super::*;
use std::fs::{self, OpenOptions};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Networking::WinHttp::*;

pub const MIN_MULTI_SIZE: u64 = 2 * 1024 * 1024;

const STATE_RUNNING: u8 = 0;
const STATE_PAUSED: u8 = 1;
const STATE_COMPLETED: u8 = 2;
const STATE_FAILED: u8 = 3;
const STATE_CANCELLED: u8 = 4;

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

#[derive(Clone, Debug)]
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
    pub progress: f32,
}

pub struct Job {
    url: String,
    cookies: String,
    dest: PathBuf,
    part_path: PathBuf,
    total: u64,
    threads: usize,
    chunks: Mutex<Vec<ChunkState>>,
    downloaded: AtomicU64,
    state: AtomicU8,
    active_workers: AtomicUsize,
    started_at: Mutex<Instant>,
    base_bytes: AtomicU64,
    final_name: Mutex<String>,
    err: Mutex<Option<String>>,
}

pub fn format_size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} Б"),
        1024..=1_048_575 => format!("{} КБ", bytes / 1024),
        1_048_576..=1_073_741_823 => format!("{:.1} МБ", bytes as f64 / 1_048_576.0),
        _ => format!("{:.2} ГБ", bytes as f64 / 1_073_741_824.0),
    }
}

pub fn parse_content_range_total(header: &str) -> Option<u64> {
    let trimmed = header.trim();
    let rest = if trimmed.len() >= 6 && trimmed[..6].eq_ignore_ascii_case("bytes ") {
        trimmed[6..].trim()
    } else {
        return None;
    };
    let (_, total_str) = rest.split_once('/')?;
    let total_str = total_str.trim();
    if total_str == "*" {
        return None;
    }
    let total = total_str.parse::<u64>().ok()?;
    (total > 0).then_some(total)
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
    content_range: Option<String>,
}

fn open_range_request(
    url_str: &str,
    cookies: &str,
    start: u64,
    end: u64,
    timeout_ms: i32,
) -> Result<OpenedRange, String> {
    let (host, port, path, https) =
        parse_target(url_str).ok_or_else(|| "Недопустимый URL загрузки".to_string())?;
    let ua = wide(concat!("Avello/", env!("CARGO_PKG_VERSION")));
    unsafe {
        let session = WinHttpHandle::new(WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))
        .ok_or_else(|| "Не удалось инициализировать WinHTTP".to_string())?;
        WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms * 2, timeout_ms * 2, timeout_ms * 4);
        let server = WinHttpHandle::new(WinHttpConnect(session.0, wide(&host).as_ptr(), port, 0))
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
        let disable_cookies = WINHTTP_DISABLE_COOKIES;
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&disable_cookies as *const u32).cast(),
            4,
        );
        let range_hdr = wide(&format!("Range: bytes={start}-{end}\r\n"));
        WinHttpAddRequestHeaders(
            req.0,
            range_hdr.as_ptr(),
            u32::MAX,
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        );
        if !cookies.is_empty() {
            let cookie_hdr = wide(&format!("Cookie: {cookies}\r\n"));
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
        if status != 206 {
            return Err(format!("Сервер не поддержал 206 Range (HTTP {status})"));
        }
        let content_range = query_header_string(req.0, WINHTTP_QUERY_CONTENT_RANGE);
        Ok(OpenedRange {
            _session: session,
            _server: server,
            req,
            content_range,
        })
    }
}

pub fn probe_range(url: &str, cookies: &str) -> Option<u64> {
    let opened = open_range_request(url, cookies, 0, 0, 2500).ok()?;
    let total = parse_content_range_total(opened.content_range.as_deref()?)?;
    (total >= MIN_MULTI_SIZE).then_some(total)
}

fn spawn_workers(job: Arc<Job>) {
    let chunk_count = job.chunks.lock().unwrap().len();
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
        let _ = chunk_count;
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

        let opened = match open_range_request(&job.url, &job.cookies, cursor, end, 4000) {
            Ok(o) => o,
            Err(e) => {
                if job.state.load(Ordering::SeqCst) != STATE_RUNNING {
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
                return;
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
            let mut written = 0usize;
            let slice = &buf[..n as usize];
            while written < slice.len() {
                match file.seek_write(&slice[written..], pos + written as u64) {
                    Ok(0) | Err(_) => {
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
            {
                let mut chunks = job.chunks.lock().unwrap();
                chunks[idx].cursor = pos;
            }
            job.downloaded.fetch_add(slice.len() as u64, Ordering::Relaxed);
            retries = 0;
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

fn finalize_job(job: &Arc<Job>) {
    let st = job.state.load(Ordering::SeqCst);
    if st == STATE_CANCELLED {
        let _ = fs::remove_file(&job.part_path);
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
    let final_dest = unique_dest_path(&job.dest);
    if let Err(e) = fs::rename(&job.part_path, &final_dest) {
        *job.err.lock().unwrap() = Some(format!("Не удалось сохранить файл: {e}"));
        let _ = fs::remove_file(&job.part_path);
        job.state.store(STATE_FAILED, Ordering::SeqCst);
        return;
    }
    if let Some(name) = final_dest.file_name() {
        *job.final_name.lock().unwrap() = name.to_string_lossy().into_owned();
    }
    job.state.store(STATE_COMPLETED, Ordering::SeqCst);
}

static PART_SEQ: OnceLock<AtomicU64> = OnceLock::new();

impl Job {
    pub fn start(
        url: String,
        cookies: String,
        dest: PathBuf,
        total: u64,
        threads: usize,
    ) -> Result<Arc<Self>, String> {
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
            .create(true)
            .truncate(true)
            .write(true)
            .open(&part_path)
            .map_err(|e| format!("Ошибка создания временного файла: {e}"))?;
        file.set_len(total)
            .map_err(|e| format!("Недостаточно места на диске: {e}"))?;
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

        let job = Arc::new(Self {
            url,
            cookies,
            dest,
            part_path,
            total,
            threads,
            chunks: Mutex::new(chunks),
            downloaded: AtomicU64::new(0),
            state: AtomicU8::new(STATE_RUNNING),
            active_workers: AtomicUsize::new(0),
            started_at: Mutex::new(Instant::now()),
            base_bytes: AtomicU64::new(0),
            final_name: Mutex::new(name),
            err: Mutex::new(None),
        });
        spawn_workers(Arc::clone(&job));
        Ok(job)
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
        if self.state.load(Ordering::SeqCst) != STATE_PAUSED {
            return Err("Возобновление недоступно".into());
        }
        // Wait briefly if previous paused workers are still unwinding
        for _ in 0..20 {
            if self.active_workers.load(Ordering::SeqCst) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        if self.active_workers.load(Ordering::SeqCst) != 0 {
            return Err("Потоки ещё останавливаются".into());
        }
        self.base_bytes
            .store(self.downloaded.load(Ordering::Relaxed), Ordering::Relaxed);
        *self.started_at.lock().unwrap() = Instant::now();
        self.state.store(STATE_RUNNING, Ordering::SeqCst);
        spawn_workers(Arc::clone(self));
        Ok(())
    }

    pub fn cancel(&self) {
        let prev = self.state.swap(STATE_CANCELLED, Ordering::SeqCst);
        if prev != STATE_RUNNING || self.active_workers.load(Ordering::SeqCst) == 0 {
            let _ = fs::remove_file(&self.part_path);
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let st = self.state.load(Ordering::SeqCst);
        let got = self.downloaded.load(Ordering::Relaxed).min(self.total);
        let progress = if self.total > 0 {
            (got as f64 / self.total as f64) as f32
        } else {
            0.0
        };
        let pct = if self.total > 0 {
            got.saturating_mul(100) / self.total
        } else {
            0
        };
        let name = self.final_name.lock().unwrap().clone();
        let running = st == STATE_RUNNING;
        let resumable = st == STATE_PAUSED;
        let status = match st {
            STATE_RUNNING => {
                let elapsed = self.started_at.lock().unwrap().elapsed().as_secs_f64();
                let delta = got.saturating_sub(self.base_bytes.load(Ordering::Relaxed));
                let speed = if elapsed > 0.25 && delta > 0 {
                    let mbps = (delta as f64 / 1_048_576.0) / elapsed;
                    format!(" · {mbps:.1} МБ/с")
                } else {
                    String::new()
                };
                format!(
                    "{pct}% · {} / {}{speed} · {} пот.",
                    format_size(got),
                    format_size(self.total),
                    self.threads
                )
            }
            STATE_COMPLETED => format!("Готово · {} · {} пот.", format_size(self.total), self.threads),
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
            name,
            status,
            running,
            resumable,
            progress,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn parse_content_range_valid_and_invalid() {
        assert_eq!(parse_content_range_total("bytes 0-0/10485760"), Some(10485760));
        assert_eq!(parse_content_range_total("BYTES 0-1023/4096"), Some(4096));
        assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
        assert_eq!(parse_content_range_total("items 0-0/100"), None);
        assert_eq!(parse_content_range_total(""), None);
    }

    #[test]
    fn multi_thread_range_download_and_sha256() {
        let payload: Vec<u8> = (0..(256 * 1024))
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

        for _ in 0..100 {
            let snap = job.snapshot();
            if !snap.running {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let snap = job.snapshot();
        assert!(!snap.running, "status={}", snap.status);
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
}
