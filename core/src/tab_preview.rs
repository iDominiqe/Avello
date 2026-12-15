//! The shell sits below native page views. Reuse one non-focusing sibling
//! for hover cards so opening a preview never hides or resizes the page.
use std::time::Duration;
use tauri::{Manager, Webview, Wry};
use tokio::sync::oneshot;

fn shell(view: &Webview<Wry>) -> Result<(), String> {
    if view.label() != "ui" {
        return Err("Only the browser UI can request previews".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn capture_tab_thumbnail(
    webview: Webview<Wry>,
    state: tauri::State<'_, crate::AppState<Wry>>,
    tab_id: String,
) -> Result<tauri::ipc::Response, String> {
    shell(&webview)?;
    let tab = state
        .tab_webviews
        .get(&tab_id)
        .ok_or("No page")?
        .value()
        .clone();
    if !state.tab_view_cache.get(&tab_id).is_some_and(|v| v.visible)
        || !matches!(
            tab.url().map_err(|e| e.to_string())?.scheme(),
            "http" | "https"
        )
    {
        return Err("No visible page".into());
    }
    #[cfg(windows)]
    {
        use webview2_com::{
            CapturePreviewCompletedHandler,
            Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_13, COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
            },
        };
        use windows::Win32::{
            System::Com::{STREAM_SEEK_END, STREAM_SEEK_SET},
            UI::Shell::SHCreateMemStream,
        };
        use windows_core::{Interface, BOOL};
        let (tx, rx) = oneshot::channel();
        // SAFETY: the controller stays on its UI thread. The callback owns its
        // stream reference and Read is bounded by the allocated buffer length.
        #[allow(unsafe_code)]
        tab.with_webview(move |native| unsafe {
            let Ok(core) = native.controller().CoreWebView2() else {
                return;
            };
            let Ok(profile) = core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()) else {
                return;
            };
            let mut private = BOOL::default();
            if profile.IsInPrivateModeEnabled(&mut private).is_err() || private.as_bool() {
                return;
            }
            let Some(stream) = SHCreateMemStream(None) else {
                return;
            };
            let reader = stream.clone();
            let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
                hr?;
                let mut size = 0;
                reader.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
                if size == 0 || size > 8 * 1024 * 1024 {
                    return Ok(());
                }
                reader.Seek(0, STREAM_SEEK_SET, None)?;
                let mut bytes = vec![0u8; size as usize];
                let mut read = 0;
                reader
                    .Read(bytes.as_mut_ptr().cast(), size as u32, Some(&mut read))
                    .ok()?;
                if read as u64 == size {
                    let _ = tx.send(bytes);
                }
                Ok(())
            }));
            let _ = core.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
                &stream,
                &handler,
            );
        })
        .map_err(|e| e.to_string())?;
        let bytes = tokio::time::timeout(Duration::from_secs(3), rx)
            .await
            .map_err(|_| "Capture timeout")?
            .map_err(|_| "Capture unavailable")?;
        Ok(tauri::ipc::Response::new(bytes))
    }
    #[cfg(not(windows))]
    Err("Capture unavailable".into())
}

const CARD: &str = "tab-preview";

#[tauri::command]
pub async fn prepare_tab_preview(
    webview: Webview<Wry>,
    state: tauri::State<'_, crate::AppState<Wry>>,
) -> Result<(), String> {
    shell(&webview)?;
    if webview.get_webview(CARD).is_some() {
        return Ok(());
    }
    let (tx, rx) = oneshot::channel();
    let ready = std::sync::Mutex::new(Some(tx));
    let builder =
        tauri::webview::WebviewBuilder::new(CARD, tauri::WebviewUrl::App("preview.html".into()))
            .focused(false)
            .additional_browser_args(&state.engine_status.browser_args)
            .disable_drag_drop_handler()
            .background_color(tauri::window::Color(23, 25, 37, 255))
            .on_page_load(move |_, event| {
                if matches!(event.event(), tauri::webview::PageLoadEvent::Finished) {
                    if let Some(tx) = ready.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                }
            });
    let card = webview
        .window()
        .add_child(
            builder,
            tauri::LogicalPosition::new(-400., -400.),
            tauri::LogicalSize::new(288., 216.),
        )
        .map_err(|e| e.to_string())?;
    if !matches!(
        tokio::time::timeout(Duration::from_secs(5), rx).await,
        Ok(Ok(()))
    ) {
        let _ = card.close();
        return Err("Preview unavailable".into());
    }
    card.hide().map_err(|e| e.to_string())
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct Card {
    x: i32,
    y: i32,
    title: String,
    site: String,
    image: Option<String>,
}

#[tauri::command]
pub async fn display_tab_preview(webview: Webview<Wry>, card: Option<Card>) -> Result<(), String> {
    shell(&webview)?;
    let view = webview.get_webview(CARD).ok_or("Missing preview")?;
    let Some(card) = card else {
        view.hide().map_err(|e| e.to_string())?;
        return view.eval("document.querySelector('img').removeAttribute('src');document.querySelectorAll('strong,small,b').forEach(n=>n.textContent='')").map_err(|e|e.to_string());
    };
    let data = serde_json::to_string(&card).map_err(|e| e.to_string())?;
    view.eval(format!(
        r#"((c)=>{{
        document.querySelector('strong').textContent=c.title;
        document.querySelector('small').textContent=c.site;
        document.querySelector('b').textContent=c.site.slice(0,1).toUpperCase();
        const img=document.querySelector('img');
        if(c.image?.startsWith('data:image/jpeg;base64,')) img.src=c.image;
        else img.removeAttribute('src');
    }})({data})"#
    ))
    .map_err(|e| e.to_string())?;
    view.set_position(tauri::LogicalPosition::new(card.x, card.y))
        .map_err(|e| e.to_string())?;
    #[cfg(windows)]
    // SAFETY: use only the live controller's child HWND on its owning thread.
    #[allow(unsafe_code)]
    view.with_webview(|native| unsafe {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let mut hwnd = Default::default();
        if native.controller().ParentWindow(&mut hwnd).is_ok() && !hwnd.is_invalid() {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    })
    .map_err(|e| e.to_string())?;
    view.show().map_err(|e| e.to_string())
}
