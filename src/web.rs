use super::*;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use webview2_com::{
    take_pwstr, DownloadStartingEventHandler, FaviconChangedEventHandler,
    GetCookiesCompletedHandler, GetFaviconCompletedHandler,
    IsDocumentPlayingAudioChangedEventHandler, IsMutedChangedEventHandler,
};
use windows::core::{Interface, HSTRING, PWSTR};
pub struct Icon(pub HICON, pub bool);
impl Icon {
    // Inspect the small favicon once when it is decoded, never in the paint loop.
    pub fn favicon(h: HICON) -> Self {
        unsafe {
            let mut info = ICONINFO::default();
            if GetIconInfo(h, &mut info) == 0 {
                return Self(h, false);
            }
            let mut bitmap = BITMAP::default();
            let mut light = false;
            if !info.hbmColor.is_null()
                && GetObjectW(
                    info.hbmColor,
                    std::mem::size_of::<BITMAP>() as i32,
                    (&mut bitmap as *mut BITMAP).cast(),
                ) != 0
                && (1..=64).contains(&bitmap.bmWidth)
                && (1..=64).contains(&bitmap.bmHeight)
            {
                let mut data = vec![0u32; (bitmap.bmWidth * bitmap.bmHeight) as usize];
                let mut desc = BITMAPINFO::default();
                desc.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bitmap.bmWidth,
                    biHeight: bitmap.bmHeight,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                };
                let dc = CreateCompatibleDC(null_mut());
                if !dc.is_null() {
                    if GetDIBits(
                        dc,
                        info.hbmColor,
                        0,
                        bitmap.bmHeight as u32,
                        data.as_mut_ptr().cast(),
                        &mut desc,
                        DIB_RGB_COLORS,
                    ) > 0
                    {
                        light = bright_icon(&data);
                    }
                    DeleteDC(dc);
                }
            }
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask);
            }
            Self(h, light)
        }
    }
}
fn bright_icon(data: &[u32]) -> bool {
    let mut count = 0;
    let mut luma = 0;
    for &pixel in data {
        if pixel >> 24 < 128 {
            continue;
        }
        luma += ((pixel >> 16) & 255) * 3 + ((pixel >> 8) & 255) * 6 + (pixel & 255);
        count += 1;
    }
    count > 0 && luma > count * 1700
}
#[test]
fn icon_contrast() {
    assert!(bright_icon(&[0, 0, 0xffffffff, 0xfff9f9f9]));
    assert!(!bright_icon(&[0, 0xff121218]));
}
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}
pub struct ProbeResult {
    pub id: u64,
    pub probe: Option<downloads::ProbeInfo>,
    pub threads: usize,
}

pub struct PendingProbe {
    pub args: ICoreWebView2DownloadStartingEventArgs,
    pub deferral: ICoreWebView2Deferral,
    pub op: ICoreWebView2DownloadOperation,
    pub dest: PathBuf,
}

thread_local! {
    static PENDING_PROBES: RefCell<HashMap<u64, PendingProbe>> = RefCell::new(HashMap::new());
}

static PROBE_SEQ: OnceLock<AtomicU64> = OnceLock::new();
static PROBE_INBOX: OnceLock<Mutex<VecDeque<ProbeResult>>> = OnceLock::new();

fn probe_inbox() -> &'static Mutex<VecDeque<ProbeResult>> {
    PROBE_INBOX.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn has_pending_downloads() -> bool {
    PENDING_PROBES.with(|m| !m.borrow().is_empty())
}

pub fn take_pending_probe(id: u64) -> Option<PendingProbe> {
    PENDING_PROBES.with(|m| m.borrow_mut().remove(&id))
}

pub fn take_probe_results() -> Vec<ProbeResult> {
    probe_inbox().lock().unwrap().drain(..).collect()
}

fn spawn_probe(id: u64, url: String, cookies: String, threads: usize, h: HWND) {
    let hwnd = h as usize;
    std::thread::spawn(move || {
        let probe = downloads::probe_download(&url, &cookies);
        probe_inbox().lock().unwrap().push_back(ProbeResult {
            id,
            probe,
            threads,
        });
        unsafe {
            PostMessageW(hwnd as HWND, WM_APP + 8, 0, 0);
        }
    });
}

pub struct PermissionReq {
    pub origin: String,
    pub kind: &'static str,
    pub capture: bool,
    pub args: ICoreWebView2PermissionRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}
impl Drop for PermissionReq {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

pub fn permission_kind_label(kind: &str) -> &'static str {
    match kind {
        "camera" => "камере",
        "microphone" => "микрофону",
        "geolocation" => "геолокации",
        "notifications" => "уведомлениям",
        "clipboard" => "буферу обмена",
        "downloads" => "множественным загрузкам",
        _ => "разрешению сайта",
    }
}

pub fn permission_kind_title(kind: &str) -> &'static str {
    match kind {
        "camera" => "Камера",
        "microphone" => "Микрофон",
        "geolocation" => "Геолокация",
        "notifications" => "Уведомления",
        "clipboard" => "Буфер обмена",
        "downloads" => "Загрузки",
        _ => "Доступ",
    }
}

pub fn attach(view: &WebView, h: HWND, id: u64, threads: Arc<AtomicUsize>) {
    unsafe {
        let mut token = 0;
        // Be conservative for the lifetime of a WebView which requested capture.
        if let Ok(v) = view.webview().cast::<ICoreWebView2_27>() {
            let _ = v.add_ScreenCaptureStarting(
                &webview2_com::ScreenCaptureStartingEventHandler::create(Box::new(move |_, _| {
                    send(h, Event::Capture(id));
                    Ok(())
                })),
                &mut token,
            );
        }
        let _ = view.webview().add_PermissionRequested(
            &webview2_com::PermissionRequestedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND_CAMERA;
                    a.PermissionKind(&mut kind)?;
                    let capture = kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA
                        || kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE;
                    let kind_key = match kind {
                        COREWEBVIEW2_PERMISSION_KIND_CAMERA => Some("camera"),
                        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => Some("microphone"),
                        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => Some("geolocation"),
                        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Some("notifications"),
                        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => Some("clipboard"),
                        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => Some("downloads"),
                        _ => None,
                    };
                    if let Some(key) = kind_key {
                        let mut uri_pw = PWSTR::null();
                        if a.Uri(&mut uri_pw).is_ok() {
                            let raw_uri = take_pwstr(uri_pw);
                            if let Some(origin) = url::Url::parse(&raw_uri)
                                .ok()
                                .filter(|u| matches!(u.scheme(), "http" | "https"))
                                .map(|u| u.origin().ascii_serialization())
                            {
                                if let Ok(deferral) = a.GetDeferral() {
                                    send(
                                        h,
                                        Event::Permission(
                                            id,
                                            PermissionReq {
                                                origin,
                                                kind: key,
                                                capture,
                                                args: a,
                                                deferral,
                                            },
                                        ),
                                    );
                                    return Ok(());
                                }
                            }
                        }
                    }
                    if capture {
                        send(h, Event::Capture(id));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
        let _ = view.webview().add_ProcessFailed(
            &webview2_com::ProcessFailedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED;
                    args.ProcessFailedKind(&mut kind)?;
                    if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                        send(h, Event::RendererExited(id));
                    } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE {
                        send(h, Event::RendererStalled(id));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
        if let Ok(v) = view.webview().cast::<ICoreWebView2_4>() {
            let wv_for_dl = view.webview();
            let _ = v.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, a| {
                    if let Some(args) = a {
                        let op = args.DownloadOperation()?;
                        let tcount = threads.load(Ordering::Relaxed);
                        let mut uri_pw = PWSTR::null();
                        let mut file_pw = PWSTR::null();
                        let mut total = 0i64;
                        let url = if op.Uri(&mut uri_pw).is_ok() {
                            take_pwstr(uri_pw)
                        } else {
                            String::new()
                        };
                        let dest_str = if op.ResultFilePath(&mut file_pw).is_ok() {
                            take_pwstr(file_pw)
                        } else {
                            String::new()
                        };
                        let _ = op.TotalBytesToReceive(&mut total);
                        if !dest_str.is_empty() {
                            let _ = args.SetHandled(true);
                        }

                        if tcount > 1
                            && allowed(&url)
                            && !dest_str.is_empty()
                            && (total <= 0 || total as u64 >= downloads::MIN_MULTI_SIZE)
                        {
                            if let Ok(deferral) = args.GetDeferral() {
                                let probe_id = PROBE_SEQ
                                    .get_or_init(|| AtomicU64::new(1))
                                    .fetch_add(1, Ordering::Relaxed);
                                PENDING_PROBES.with(|m| {
                                    m.borrow_mut().insert(
                                        probe_id,
                                        PendingProbe {
                                            args: args.clone(),
                                            deferral,
                                            op: op.clone(),
                                            dest: PathBuf::from(dest_str),
                                        },
                                    );
                                });
                                let cookie_started = if let Ok(v2) =
                                    wv_for_dl.cast::<ICoreWebView2_2>()
                                {
                                    if let Ok(mgr) = v2.CookieManager() {
                                        let url_probe = url.clone();
                                        mgr.GetCookies(
                                            &HSTRING::from(&url),
                                            &GetCookiesCompletedHandler::create(Box::new(
                                                move |res, list| {
                                                    let mut hdr = String::new();
                                                    if res.is_ok() {
                                                        if let Some(list) = list {
                                                            let mut cnt = 0u32;
                                                            if list.Count(&mut cnt).is_ok() {
                                                                for idx in 0..cnt {
                                                                    if let Ok(c) =
                                                                        list.GetValueAtIndex(idx)
                                                                    {
                                                                        let mut n = PWSTR::null();
                                                                        let mut v = PWSTR::null();
                                                                        if c.Name(&mut n).is_ok()
                                                                            && c.Value(&mut v)
                                                                                .is_ok()
                                                                        {
                                                                            let name =
                                                                                take_pwstr(n);
                                                                            let val = take_pwstr(v);
                                                                            if !hdr.is_empty() {
                                                                                hdr.push_str("; ");
                                                                            }
                                                                            hdr.push_str(&name);
                                                                            hdr.push('=');
                                                                            hdr.push_str(&val);
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                    spawn_probe(
                                                        probe_id,
                                                        url_probe.clone(),
                                                        hdr,
                                                        tcount,
                                                        h,
                                                    );
                                                    Ok(())
                                                },
                                            )),
                                        )
                                        .is_ok()
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                };
                                if !cookie_started {
                                    spawn_probe(probe_id, url, String::new(), tcount, h);
                                }
                                return Ok(());
                            }
                        }
                        send(h, Event::Download(op));
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
        if let Ok(v) = view.webview().cast::<ICoreWebView2_15>() {
            let _ = v.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |_, _| {
                    send(h, Event::Favicon(id));
                    Ok(())
                })),
                &mut token,
            );
        }
        if let Ok(v) = view.webview().cast::<ICoreWebView2_8>() {
            let read_audio = |core: &ICoreWebView2_8| {
                let mut playing = Default::default();
                let mut muted = Default::default();
                let _ = core.IsDocumentPlayingAudio(&mut playing);
                let _ = core.IsMuted(&mut muted);
                (playing.as_bool(), muted.as_bool())
            };
            let _ = v.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(core) = sender.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                        let (playing, muted) = read_audio(&core);
                        send(h, Event::Audio(id, playing, muted));
                    }
                    Ok(())
                })),
                &mut token,
            );
            let _ = v.add_IsMutedChanged(
                &IsMutedChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(core) = sender.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                        let (playing, muted) = read_audio(&core);
                        send(h, Event::Audio(id, playing, muted));
                    }
                    Ok(())
                })),
                &mut token,
            );
        }
    }
}
pub fn set_muted(view: &WebView, muted: bool) -> bool {
    unsafe {
        view.webview()
            .cast::<ICoreWebView2_8>()
            .is_ok_and(|core| core.SetIsMuted(muted).is_ok())
    }
}
#[cfg(test)]
pub fn is_muted(view: &WebView) -> bool {
    unsafe {
        view.webview().cast::<ICoreWebView2_8>().is_ok_and(|core| {
            let mut m = Default::default();
            core.IsMuted(&mut m).is_ok() && m.as_bool()
        })
    }
}
pub fn request_icon(tab: &Tab, h: HWND) {
    let Some(web) = &tab.web else { return };
    let Ok(v) = web.webview().cast::<ICoreWebView2_15>() else {
        return;
    };
    let id = tab.id;
    let url = tab.url.clone();
    unsafe {
        let _ = v.GetFavicon(
            COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
            &GetFaviconCompletedHandler::create(Box::new(move |status, stream| {
                if status.is_err() {
                    return Ok(());
                }
                if let Some(stream) = stream {
                    let mut png = vec![0u8; 262144];
                    let mut n = 0;
                    if stream
                        .Read(png.as_mut_ptr().cast(), png.len() as u32, Some(&mut n))
                        .is_ok()
                        && n >= 24
                        && n < 262144
                        && png.starts_with(b"\x89PNG\r\n\x1a\n")
                    {
                        let icon = CreateIconFromResourceEx(png.as_ptr(), n, 1, 0x30000, 20, 20, 0);
                        if !icon.is_null() {
                            png.truncate(n as usize);
                            send(h, Event::Icon(id, url, Icon::favicon(icon), png));
                        }
                    }
                }
                Ok(())
            })),
        );
    }
}
fn size(bytes: i64) -> String {
    match bytes {
        ..=1023 => format!("{} Б", bytes.max(0)),
        1024..=1048575 => format!("{} КБ", bytes / 1024),
        _ => format!("{:.1} МБ", bytes as f64 / 1048576.),
    }
}
#[test]
fn display_sizes() {
    assert_eq!(size(512), "512 Б");
    assert_eq!(size(65536), "64 КБ");
    assert_eq!(size(1048576), "1.0 МБ");
}
pub enum DownloadKind {
    WebView(ICoreWebView2DownloadOperation),
    Multi(Arc<downloads::Job>),
    Stream(Arc<ytdlp::Task>),
    Past,
}

static TRANSFER_SEQ: AtomicUsize = AtomicUsize::new(1);

pub struct Download {
    pub id: usize,
    pub queued: Option<u64>,
    pub got: u64,
    pub total: u64,
    sample: (Instant, u64, f64),
    pub kind: DownloadKind,
    pub name: String,
    pub status: String,
    pub running: bool,
    pub resumable: bool,
    pub completed: bool,
    pub progress: f32,
    pub path: PathBuf,
}
impl Download {
    pub fn past(path: PathBuf, status: String, completed: bool) -> Self {
        Self {
            id: TRANSFER_SEQ.fetch_add(1, Ordering::Relaxed),
            queued: None,
            got: 0,
            total: 0,
            sample: (Instant::now(), 0, 0.0),
            name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            path,
            status,
            completed,
            kind: DownloadKind::Past,
            running: false,
            resumable: false,
            progress: if completed { 1.0 } else { 0.0 },
        }
    }
    pub fn new(op: ICoreWebView2DownloadOperation) -> Self {
        let mut d = Self {
            kind: DownloadKind::WebView(op),
            name: "Загрузка".into(),
            ..Self::past(PathBuf::new(),String::new(),false)
        };
        d.refresh();
        d
    }
    pub fn multi(job: Arc<downloads::Job>) -> Self {
        let snap = job.snapshot();
        Self {
            kind: DownloadKind::Multi(job),
            sample: (Instant::now(),snap.got,0.0),
            got: snap.got,
            total: snap.total,
            id: TRANSFER_SEQ.fetch_add(1, Ordering::Relaxed),
            queued: None,
            name: snap.name,
            status: snap.status,
            running: snap.running,
            resumable: snap.resumable,
            completed: snap.completed,
            progress: snap.progress,
            path: snap.path,
        }
    }
    pub fn stream(task: Arc<ytdlp::Task>) -> Self {
        let snap = task.snapshot();
        Self {
            kind: DownloadKind::Stream(task),
            sample: (Instant::now(), snap.got, 0.0),
            got: snap.got,
            total: snap.total,
            id: TRANSFER_SEQ.fetch_add(1, Ordering::Relaxed),
            queued: None,
            name: snap.name,
            status: snap.status,
            running: snap.running,
            resumable: snap.resumable,
            completed: snap.completed,
            progress: snap.progress,
            path: snap.path,
        }
    }
    pub fn speed(&self)->u64 { if self.running { self.sample.2 as u64 } else { 0 } }

    pub fn refresh(&mut self) {
        match &self.kind {
            DownloadKind::Past => return,
            DownloadKind::Multi(job) => {
                let snap = job.snapshot();
                self.got = snap.got;
                self.total = snap.total;
                self.name = snap.name;
                self.status = snap.status;
                self.running = snap.running;
                self.resumable = snap.resumable;
                self.completed = snap.completed;
                self.progress = snap.progress;
                self.path = snap.path;
            }
            DownloadKind::Stream(task) => {
                let snap = task.snapshot();
                self.got = snap.got;
                self.total = snap.total;
                self.name = snap.name;
                self.status = snap.status;
                self.running = snap.running;
                self.resumable = snap.resumable;
                self.completed = snap.completed;
                self.progress = snap.progress;
                self.path = snap.path;
            }
            DownloadKind::WebView(op) => unsafe {
                let mut file = PWSTR::null();
                if op.ResultFilePath(&mut file).is_ok() {
                    let path = PathBuf::from(take_pwstr(file));
                    if let Some(name) = path.file_name() {
                        self.name = name.to_string_lossy().into_owned()
                    }
                    self.path = path;
                }
                let mut state = COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED;
                let mut got = 0;
                let mut total = 0;
                let mut can_resume = Default::default();
                let _ = op.State(&mut state);
                let _ = op.BytesReceived(&mut got);
                let _ = op.TotalBytesToReceive(&mut total);
                let _ = op.CanResume(&mut can_resume);
                self.running = state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                self.completed = state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
                self.resumable = can_resume.as_bool() && !self.running;
                self.got = got.max(0) as u64;
                self.total = total.max(0) as u64;
                self.progress = if !self.completed && total > 0 {
                    (got as f64 / total as f64).clamp(0.0, 1.0) as f32
                } else if self.completed {
                    1.0
                } else {
                    0.0
                };
                self.status = if self.running && total > 0 {
                    format!("{}%  ·  {}", got.saturating_mul(100) / total, size(got))
                } else if self.running {
                    size(got)
                } else if self.completed {
                    format!("Готово  ·  {}", size(got))
                } else if self.resumable {
                    "Пауза".into()
                } else {
                    "Прервано".into()
                };
            },
        }
        if self.completed || (!self.running && !self.resumable) {
            self.queued = None;
            self.kind = DownloadKind::Past;
        }
        if self.queued.is_some() && !self.running {
            self.status = format!("В очереди · {}", downloads::format_size(self.total));
        }
        let now = Instant::now();
        let elapsed = now.duration_since(self.sample.0).as_secs_f64();
        if !self.running {
            self.sample = (now,self.got,0.0);
        } else {
            if elapsed >= 0.5 {
                let speed = self.got.saturating_sub(self.sample.1) as f64 / elapsed;
                let smooth = if self.sample.2 == 0.0 || speed == 0.0 { speed } else { speed * 0.45 + self.sample.2 * 0.55 };
                self.sample = (now, self.got, smooth);
            }
            let speed = self.sample.2 as u64;
            if speed > 0 {
                self.status.push_str(&format!(" · {}/с", downloads::format_size(speed)));
                if let Some(eta) = downloads::eta(self.total,self.got,speed) {
                    self.status.push_str(&format!(" · осталось {eta}"));
                }
            }
        }
    }
}

pub fn explorer_select_arg(path: &std::path::Path) -> String {
    let clean: String = path
        .to_string_lossy()
        .chars()
        .filter(|&c| c != '"' && c != '\r' && c != '\n')
        .collect();
    format!("/select,\"{clean}\"")
}

pub fn open_download_file(h: HWND, path: &std::path::Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let path_str = path.to_string_lossy();
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            h,
            wide("open").as_ptr(),
            wide(&path_str).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize
            > 32
    }
}

pub fn reveal_in_folder(h: HWND, path: &std::path::Path) -> bool {
    unsafe {
        if path.exists() {
            let arg = explorer_select_arg(path);
            return windows_sys::Win32::UI::Shell::ShellExecuteW(
                h,
                wide("open").as_ptr(),
                wide("explorer.exe").as_ptr(),
                wide(&arg).as_ptr(),
                null(),
                SW_SHOWNORMAL,
            ) as isize
                > 32;
        }
        if let Some(parent) = path.parent() {
            if parent.is_dir() {
                let p = parent.to_string_lossy();
                return windows_sys::Win32::UI::Shell::ShellExecuteW(
                    h,
                    wide("open").as_ptr(),
                    wide(&p).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                ) as isize
                    > 32;
            }
        }
    }
    false
}

#[test]
fn explorer_select_formatting() {
    assert_eq!(
        explorer_select_arg(std::path::Path::new(r"C:\Users\Test\Downloads\app.zip")),
        r#"/select,"C:\Users\Test\Downloads\app.zip""#
    );
    assert_eq!(
        explorer_select_arg(std::path::Path::new("bad\"name\n.zip")),
        r#"/select,"badname.zip""#
    );
}

pub struct Thumb(pub Icon, pub i32, pub i32);
pub unsafe fn thumbnail(tab: &Tab, h: HWND) {
    use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
    let Some(v) = tab.web.as_ref() else { return };
    let raw = windows_sys::Win32::UI::Shell::SHCreateMemStream(null(), 0);
    if raw.is_null() {
        return;
    }
    let stream = IStream::from_raw(raw);
    let src = stream.clone();
    let id = tab.id;
    let url = tab.url.clone();
    let _ = v.webview().CapturePreview(
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
        &stream,
        &webview2_com::CapturePreviewCompletedHandler::create(Box::new(move |status| {
            if status.is_err() {
                return Ok(());
            }
            let mut n = 0;
            src.Seek(
                0,
                windows::Win32::System::Com::STREAM_SEEK_END,
                Some(&mut n),
            )?;
            if !(24..=12_000_000).contains(&n) {
                return Ok(());
            }
            src.Seek(0, STREAM_SEEK_SET, None)?;
            use windows_sys::Win32::Graphics::GdiPlus::{
                GdipCreateHICONFromBitmap, GdipDisposeImage, GdipGetImageHeight,
                GdipGetImageThumbnail, GdipGetImageWidth, GdipLoadImageFromStream, GdiplusShutdown,
                GdiplusStartup, GdiplusStartupInput,
            };
            let mut token = 0;
            let settings = GdiplusStartupInput {
                GdiplusVersion: 1,
                DebugEventCallback: 0,
                SuppressBackgroundThread: 0,
                SuppressExternalCodecs: 1,
            };
            if GdiplusStartup(&mut token, &settings, null_mut()) != 0 {
                return Ok(());
            }
            let mut image = null_mut();
            if GdipLoadImageFromStream(src.as_raw(), &mut image) == 0 {
                let mut thumb = null_mut();
                let (mut w, mut height) = (0, 0);
                GdipGetImageWidth(image, &mut w);
                GdipGetImageHeight(image, &mut height);
                let f = (396.0 / w.max(1) as f32).min(168.0 / height.max(1) as f32);
                if GdipGetImageThumbnail(
                    image,
                    (w as f32 * f) as u32,
                    (height as f32 * f) as u32,
                    &mut thumb,
                    0,
                    null_mut(),
                ) == 0
                {
                    let mut ico = null_mut();
                    if GdipCreateHICONFromBitmap(thumb.cast(), &mut ico) == 0 && !ico.is_null() {
                        send(
                            h,
                            Event::Thumbnail(
                                id,
                                url.clone(),
                                Thumb(
                                    Icon(ico, false),
                                    (w as f32 * f / 1.5).round() as i32,
                                    (height as f32 * f / 1.5).round() as i32,
                                ),
                            ),
                        );
                    }
                    GdipDisposeImage(thumb);
                }
                GdipDisposeImage(image);
            }
            GdiplusShutdown(token);
            Ok(())
        })),
    );
}
