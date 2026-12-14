//! Native WebView2 COM integration for subresource filtering and runtime settings.
//!
//! Scopes Windows COM / `unsafe` FFI strictly to this module so the rest of
//! `browser-core` remains `#![deny(unsafe_code)]`.

use std::sync::Arc;
use tauri::Runtime;

use crate::adblock::AdBlocker;

/// Configure native engine settings and attach OS-level subresource filtering
/// to a newly created child tab webview.
pub fn attach_native_tab_protections<R: Runtime>(
    webview: &tauri::Webview<R>,
    tab_id: String,
    adblock: Arc<AdBlocker>,
    app_handle: tauri::AppHandle<R>,
    js_enabled: bool,
) {
    #[cfg(target_os = "windows")]
    imp::attach(webview, tab_id, adblock, app_handle, js_enabled);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, tab_id, adblock, app_handle, js_enabled);
    }
}

#[cfg(target_os = "windows")]
mod imp {
    #![allow(unsafe_code)]

    use std::sync::Arc;
    use tauri::{Emitter, Runtime};
    use tracing::debug;
    use webview2_com::{
        take_pwstr,
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        },
        WebResourceRequestedEventHandler,
    };
    use windows_core::{HSTRING, PWSTR};

    use crate::adblock::AdBlocker;

    pub fn attach<R: Runtime>(
        webview: &tauri::Webview<R>,
        tab_id: String,
        adblock: Arc<AdBlocker>,
        app_handle: tauri::AppHandle<R>,
        js_enabled: bool,
    ) {
        let _ = webview.with_webview(move |platform_wv| {
            let controller = platform_wv.controller();
            let env = platform_wv.environment();
            unsafe {
                let Ok(core) = controller.CoreWebView2() else {
                    return;
                };

                if let Ok(settings) = core.Settings() {
                    let _ = settings.SetIsScriptEnabled(js_enabled);
                    let _ = settings.SetIsStatusBarEnabled(false);
                }

                // Filter HTTP/HTTPS requests at WebView2 network layer before subresources are fetched.
                let _ = core.AddWebResourceRequestedFilter(
                    &HSTRING::from("http://*"),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                );
                let _ = core.AddWebResourceRequestedFilter(
                    &HSTRING::from("https://*"),
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                );

                let mut token: i64 = 0;
                let _ = core.add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        if !adblock.is_enabled() && !adblock.trackers_enabled() {
                            return Ok(());
                        }
                        let req = args.Request()?;
                        let mut uri_pwstr = PWSTR::null();
                        req.Uri(&mut uri_pwstr)?;
                        let uri = take_pwstr(uri_pwstr);
                        if uri.is_empty() {
                            return Ok(());
                        }

                        let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                        let _ = args.ResourceContext(&mut ctx);
                        let is_document = ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;

                        let page_url = sender
                            .and_then(|s| {
                                let mut src = PWSTR::null();
                                s.Source(&mut src).ok()?;
                                Some(take_pwstr(src))
                            })
                            .unwrap_or_default();
                        let page_host = url::Url::parse(&page_url)
                            .ok()
                            .and_then(|u| u.host_str().map(str::to_string));

                        if adblock.should_block_subresource(
                            &uri,
                            page_host.as_deref(),
                            is_document,
                        ) {
                            if let Ok(resp) = env.CreateWebResourceResponse(
                                None,
                                403,
                                &HSTRING::from("Blocked by Avello Shields"),
                                &HSTRING::from("Content-Type: text/plain\r\nX-Avello-Blocked: 1"),
                            ) {
                                let _ = args.SetResponse(&resp);
                                let blocked_tab = adblock.increment_tab_blocked(&tab_id, 1);
                                debug!(
                                    "WebView2 native shield blocked ({}, tab={}): {}",
                                    blocked_tab, tab_id, uri
                                );
                                if adblock.should_emit_stats(blocked_tab) {
                                    let _ = app_handle.emit("adblock-stats", adblock.stats());
                                }
                            }
                        }
                        Ok(())
                    })),
                    &mut token,
                );
            }
        });
    }
}
