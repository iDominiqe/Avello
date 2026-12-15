//! Native sibling child-WebView overlay manager for Avello Browser.
//!
//! Keeps the UI shell below active web pages while allowing floating popups
//! (`+` quick menu, Avello Island drawer), floating Sidebars, and Avello Peek
//! windows to render ABOVE live WebView2 pages without hiding or resizing them.

use tauri::{Emitter, Manager, Runtime, WebviewBuilder, WebviewUrl};
use url::Url;

#[cfg(windows)]
mod win_z {
    #![allow(unsafe_code)]

    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    };

    pub fn bring_to_front(hwnd: HWND) {
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

fn require_ui<R: Runtime>(wv: &tauri::Webview<R>) -> Result<(), String> {
    if wv.label() != "ui" {
        return Err("Only main browser UI can manage overlays".to_string());
    }
    Ok(())
}

fn raise_webview<R: Runtime>(wv: &tauri::Webview<R>) {
    #[cfg(windows)]
    let _ = wv.with_webview(|native| {
        let mut container = windows::Win32::Foundation::HWND::default();
        // SAFETY: `ICoreWebView2Controller::ParentWindow` returns wry's dedicated container HWND for this child webview.
        #[allow(unsafe_code)]
        unsafe {
            if native.controller().ParentWindow(&mut container).is_ok() && !container.0.is_null() {
                win_z::bring_to_front(container);
            }
        }
    });
    #[cfg(not(windows))]
    let _ = wv;
}

fn overlay_label(surface: &str) -> Result<&'static str, String> {
    match surface {
        "popup" => Ok("overlay-popup"),
        "sidebar" => Ok("overlay-sidebar"),
        "peek-chrome" => Ok("avello-peek-chrome"),
        _ => Err(format!("Unsupported overlay surface: {surface}")),
    }
}

/// Show, hide, or reposition a pooled sibling UI overlay (`popup`, `sidebar`, `peek-chrome`).
#[tauri::command]
pub async fn sync_overlay_surface(
    webview: tauri::Webview<tauri::Wry>,
    surface: String,
    visible: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    payload: Option<serde_json::Value>,
) -> Result<(), String> {
    require_ui(&webview)?;
    let label = overlay_label(&surface)?;
    let app = webview.app_handle();

    if !visible {
        if let Some(existing) = app.get_webview(label) {
            let _ = existing.hide();
        }
        return Ok(());
    }

    let safe_w = width.max(60.0);
    let safe_h = height.max(40.0);
    let url_surface = match surface.as_str() {
        "popup" => "popup",
        "sidebar" => "sidebar",
        _ => "peek",
    };

    let overlay_wv = if let Some(existing) = app.get_webview(label) {
        let _ = existing.set_bounds(tauri::Rect {
            position: tauri::LogicalPosition::new(x, y).into(),
            size: tauri::LogicalSize::new(safe_w, safe_h).into(),
        });
        let _ = existing.show();
        raise_webview(&existing);
        existing
    } else {
        let main_window = app
            .get_window("main")
            .ok_or_else(|| "Main window not found".to_string())?;
        let builder = WebviewBuilder::new(
            label,
            WebviewUrl::App(format!("index.html?surface={url_surface}").into()),
        )
        .transparent(true)
        .background_color(tauri::window::Color(14, 16, 26, 238));
        let created = main_window
            .add_child(
                builder,
                tauri::LogicalPosition::new(x, y),
                tauri::LogicalSize::new(safe_w, safe_h),
            )
            .map_err(|e| e.to_string())?;
        raise_webview(&created);
        created
    };

    if let Some(data) = payload {
        let _ = app.emit_to(label, "avello-overlay-sync", data);
    }
    let _ = overlay_wv.set_focus();
    Ok(())
}

/// Forward an action or state message cleanly between overlays and the main shell UI.
#[tauri::command]
pub async fn send_overlay_event(
    webview: tauri::Webview<tauri::Wry>,
    target: String,
    event_name: String,
    payload: serde_json::Value,
) -> Result<(), String> {
    let app = webview.app_handle();
    app.emit_to(&target, &event_name, payload)
        .map_err(|e| e.to_string())
}

/// Open or update the floating Avello Peek quick-preview browser card over active content.
#[tauri::command]
pub async fn open_avello_peek(
    webview: tauri::Webview<tauri::Wry>,
    state: tauri::State<'_, crate::AppState<tauri::Wry>>,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    incognito: Option<bool>,
) -> Result<(), String> {
    require_ui(&webview)?;
    let parsed: Url = url.parse().map_err(|e: url::ParseError| e.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Avello Peek supports http/https URLs".to_string());
    }

    let app = webview.app_handle();
    let main_window = app
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let chrome_w = width.max(360.0);
    let chrome_h = height.max(260.0);
    let header_h = 52.0;

    // 1. Chrome frame behind & header above the Peek page
    let chrome_wv = if let Some(existing) = app.get_webview("avello-peek-chrome") {
        let _ = existing.set_bounds(tauri::Rect {
            position: tauri::LogicalPosition::new(x, y).into(),
            size: tauri::LogicalSize::new(chrome_w, header_h).into(),
        });
        let _ = existing.show();
        raise_webview(&existing);
        existing
    } else {
        let builder = WebviewBuilder::new(
            "avello-peek-chrome",
            WebviewUrl::App("index.html?surface=peek".into()),
        )
        .background_color(tauri::window::Color(18, 22, 34, 255));
        let created = main_window
            .add_child(
                builder,
                tauri::LogicalPosition::new(x, y),
                tauri::LogicalSize::new(chrome_w, header_h),
            )
            .map_err(|e| e.to_string())?;
        raise_webview(&created);
        created
    };
    let _ = chrome_wv.emit_to(
        "avello-peek-chrome",
        "avello-overlay-sync",
        serde_json::json!({ "url": url, "loading": true }),
    );

    // 2. Live WebView2 page inside Peek card below chrome header
    let page_y = y + header_h;
    let page_h = (chrome_h - header_h).max(160.0);
    let is_incog = incognito.unwrap_or(false);

    if let Some(existing_page) = app.get_webview("avello-peek-page") {
        let _ = existing_page.navigate(parsed);
        let _ = existing_page.set_bounds(tauri::Rect {
            position: tauri::LogicalPosition::new(x, page_y).into(),
            size: tauri::LogicalSize::new(chrome_w, page_h).into(),
        });
        let _ = existing_page.show();
        raise_webview(&existing_page);
    } else {
        let profile = state.active_profile().map_err(|e| e.to_string())?;
        let data_dir = if is_incog {
            None
        } else {
            let dir = state
                .profiles
                .profile_data_dir(&profile.id)
                .map_err(|e| e.to_string())?;
            let _ = std::fs::create_dir_all(&dir);
            Some(dir)
        };
        let app_load = app.clone();
        let app_title = app.clone();
        let adblock_peek = std::sync::Arc::clone(&state.adblock);
        let mut builder = WebviewBuilder::new("avello-peek-page", WebviewUrl::External(parsed))
            .incognito(is_incog)
            .background_color(tauri::window::Color(255, 255, 255, 255))
            .additional_browser_args(&state.config.read().effective_browser_args())
            .on_navigation(move |nav| !adblock_peek.is_ad_navigation(nav.as_str()))
            .on_page_load(move |_wv, payload| {
                let loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
                let _ = app_load.emit_to(
                    "avello-peek-chrome",
                    "avello-overlay-sync",
                    serde_json::json!({
                        "url": payload.url().to_string(),
                        "loading": loading,
                    }),
                );
            })
            .on_document_title_changed(move |_wv, title| {
                let _ = app_title.emit_to(
                    "avello-peek-chrome",
                    "avello-overlay-sync",
                    serde_json::json!({ "title": title }),
                );
            });
        if let Some(dir) = data_dir {
            builder = builder.data_directory(dir);
        }
        let created = main_window
            .add_child(
                builder,
                tauri::LogicalPosition::new(x, page_y),
                tauri::LogicalSize::new(chrome_w, page_h),
            )
            .map_err(|e| e.to_string())?;
        crate::webview2_native::attach_native_tab_protections(
            &created,
            "peek".to_string(),
            std::sync::Arc::clone(&state.adblock),
            app.clone(),
            state.config.read().advanced.javascript_enabled,
        );
        raise_webview(&created);
    }
    Ok(())
}

/// Navigate back/forward or reload inside the active Avello Peek page.
#[tauri::command]
pub async fn control_avello_peek(
    webview: tauri::Webview<tauri::Wry>,
    action: String,
) -> Result<(), String> {
    let app = webview.app_handle();
    if let Some(page) = app.get_webview("avello-peek-page") {
        match action.as_str() {
            "back" => {
                let _ = page.eval("history.back()");
            }
            "reload" => {
                let _ = page.eval("location.reload()");
            }
            "close" => {
                let _ = page.hide();
                if let Some(chrome) = app.get_webview("avello-peek-chrome") {
                    let _ = chrome.hide();
                }
            }
            _ => {}
        }
    } else if action == "close" {
        if let Some(chrome) = app.get_webview("avello-peek-chrome") {
            let _ = chrome.hide();
        }
    }
    Ok(())
}

/// Close/hide the Avello Peek popup webviews cleanly.
#[tauri::command]
pub async fn close_avello_peek(webview: tauri::Webview<tauri::Wry>) -> Result<(), String> {
    let app = webview.app_handle();
    if let Some(page) = app.get_webview("avello-peek-page") {
        let _ = page.hide();
    }
    if let Some(chrome) = app.get_webview("avello-peek-chrome") {
        let _ = chrome.hide();
    }
    let _ = app.emit_to("ui", "avello-peek-closed", true);
    Ok(())
}
