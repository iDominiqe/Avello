use super::*;
use webview2_com::{
    take_pwstr, DownloadStartingEventHandler, FaviconChangedEventHandler,
    GetFaviconCompletedHandler,
};
use windows::core::{Interface, PWSTR};
pub struct Icon(pub HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            DestroyIcon(self.0);
        }
    }
}
pub fn attach(view: &WebView, h: HWND, id: u64) {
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
                    if kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA
                        || kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE
                    {
                        send(h, Event::Capture(id))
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
                    }
                }
                Ok(())
            })),
            &mut token,
        );
        if let Ok(v) = view.webview().cast::<ICoreWebView2_4>() {
            let _ = v.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, a| {
                    if let Some(args) = a {
                        send(h, Event::Download(args.DownloadOperation()?));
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
                            send(h, Event::Icon(id, url, Icon(icon)));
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
pub struct Download {
    pub op: ICoreWebView2DownloadOperation,
    pub name: String,
    pub status: String,
    pub running: bool,
    pub resumable: bool,
}
impl Download {
    pub fn new(op: ICoreWebView2DownloadOperation) -> Self {
        let mut d = Self {
            op,
            name: "Загрузка".into(),
            status: String::new(),
            running: true,
            resumable: false,
        };
        d.refresh();
        d
    }
    pub fn refresh(&mut self) {
        unsafe {
            let mut file = PWSTR::null();
            if self.op.ResultFilePath(&mut file).is_ok() {
                let path = PathBuf::from(take_pwstr(file));
                if let Some(name) = path.file_name() {
                    self.name = name.to_string_lossy().into_owned()
                }
            }
            let mut state = COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED;
            let mut got = 0;
            let mut total = 0;
            let mut can_resume = Default::default();
            let _ = self.op.State(&mut state);
            let _ = self.op.BytesReceived(&mut got);
            let _ = self.op.TotalBytesToReceive(&mut total);
            let _ = self.op.CanResume(&mut can_resume);
            self.running = state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            self.resumable = can_resume.as_bool() && !self.running;
            self.status = if self.running && total > 0 {
                format!("{}%  ·  {}", got.saturating_mul(100) / total, size(got))
            } else if self.running {
                size(got)
            } else if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                format!("Готово  ·  {}", size(got))
            } else if self.resumable {
                "Пауза".into()
            } else {
                "Прервано".into()
            };
        }
    }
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
                                    Icon(ico),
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
