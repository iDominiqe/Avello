//! Native WebView2 COM integration for subresource filtering and runtime settings.
//!
//! Scopes Windows COM / `unsafe` FFI strictly to this module so the rest of
//! `browser-core` remains `#![deny(unsafe_code)]`.

use std::sync::Arc;
use tauri::Runtime;

use crate::adblock::AdBlocker;
use crate::extensions::ExtensionManager;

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

/// Synchronize all enabled Chromium extensions onto a child tab's WebView2 profile.
pub fn sync_webview_extensions<R: Runtime>(
    webview: &tauri::Webview<R>,
    extensions: Arc<ExtensionManager>,
) {
    #[cfg(target_os = "windows")]
    imp::sync_extensions(webview, extensions);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, extensions);
    }
}

/// Enable, disable, or install a single Chromium extension on an active child webview.
pub fn toggle_webview_extension<R: Runtime>(
    webview: &tauri::Webview<R>,
    avello_id: String,
    webview2_id: Option<String>,
    name: String,
    install_path: String,
    enabled: bool,
    extensions: Arc<ExtensionManager>,
) {
    #[cfg(target_os = "windows")]
    imp::toggle_extension(
        webview,
        avello_id,
        webview2_id,
        name,
        install_path,
        enabled,
        extensions,
    );

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (
            webview,
            avello_id,
            webview2_id,
            name,
            install_path,
            enabled,
            extensions,
        );
    }
}

/// Remove a Chromium extension from an active child webview's WebView2 profile.
pub fn remove_webview_extension<R: Runtime>(
    webview: &tauri::Webview<R>,
    webview2_id: Option<String>,
    name: String,
) {
    #[cfg(target_os = "windows")]
    imp::remove_extension(webview, webview2_id, name);

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (webview, webview2_id, name);
    }
}

#[cfg(target_os = "windows")]
mod imp {
    #![allow(unsafe_code)]

    use std::sync::Arc;
    use tauri::{Emitter, Runtime};
    use tracing::{debug, warn};
    use webview2_com::{
        take_pwstr,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2, ICoreWebView2Profile7, ICoreWebView2_13,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        },
        BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
        ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
        WebResourceRequestedEventHandler,
    };
    use windows_core::{BOOL, HSTRING, Interface, PWSTR};

    use crate::adblock::AdBlocker;
    use crate::extensions::ExtensionManager;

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

    unsafe fn get_profile7(core: &ICoreWebView2) -> Option<ICoreWebView2Profile7> {
        let core13 = core.cast::<ICoreWebView2_13>().ok()?;
        let profile = core13.Profile().ok()?;
        profile.cast::<ICoreWebView2Profile7>().ok()
    }

    pub fn sync_extensions<R: Runtime>(
        webview: &tauri::Webview<R>,
        extensions: Arc<ExtensionManager>,
    ) {
        let desired = extensions.enabled_chromium_extensions();
        if desired.is_empty() {
            return;
        }
        let _ = webview.with_webview(move |platform_wv| {
            let controller = platform_wv.controller();
            unsafe {
                let Ok(core) = controller.CoreWebView2() else {
                    return;
                };
                let Some(profile7) = get_profile7(&core) else {
                    return;
                };
                let profile_for_cb = profile7.clone();
                let mgr_for_cb = Arc::clone(&extensions);
                let _ = profile7.GetBrowserExtensions(
                    &ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |hr, list| {
                        if hr.is_err() {
                            return Ok(());
                        }
                        let mut existing: Vec<(String, String, bool)> = Vec::new();
                        if let Some(ext_list) = list {
                            let mut count: u32 = 0;
                            let _ = ext_list.Count(&mut count);
                            for idx in 0..count {
                                if let Ok(ext) = ext_list.GetValueAtIndex(idx) {
                                    let mut id_pw = PWSTR::null();
                                    let mut name_pw = PWSTR::null();
                                    let mut en = BOOL(0);
                                    let _ = ext.Id(&mut id_pw);
                                    let _ = ext.Name(&mut name_pw);
                                    let _ = ext.IsEnabled(&mut en);
                                    let id_s = take_pwstr(id_pw);
                                    let name_s = take_pwstr(name_pw);
                                    existing.push((id_s.clone(), name_s.clone(), en.as_bool()));

                                    // Ensure matching desired extensions are enabled
                                    if desired.iter().any(|d| {
                                        d.webview2_id.as_deref() == Some(id_s.as_str())
                                            || d.name.eq_ignore_ascii_case(&name_s)
                                    }) && !en.as_bool()
                                    {
                                        let _ = ext.Enable(
                                            true,
                                            &BrowserExtensionEnableCompletedHandler::create(
                                                Box::new(|_| Ok(())),
                                            ),
                                        );
                                    }
                                }
                            }
                        }

                        for item in &desired {
                            let already_present = existing.iter().any(|(eid, ename, _)| {
                                item.webview2_id.as_deref() == Some(eid.as_str())
                                    || item.name.eq_ignore_ascii_case(ename)
                            });
                            if !already_present && std::path::Path::new(&item.install_path).is_dir() {
                                let avello_id = item.id.clone();
                                let mgr_inner = Arc::clone(&mgr_for_cb);
                                let path_hs = HSTRING::from(item.install_path.as_str());
                                let _ = profile_for_cb.AddBrowserExtension(
                                    &path_hs,
                                    &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                                        move |add_hr, installed_ext| {
                                            if add_hr.is_err() {
                                                warn!(
                                                    "WebView2 AddBrowserExtension failed ({}): {:?}",
                                                    avello_id, add_hr
                                                );
                                                return Ok(());
                                            }
                                            if let Some(ext_com) = installed_ext {
                                                let mut id_pw = PWSTR::null();
                                                let _ = ext_com.Id(&mut id_pw);
                                                let wv2_id = take_pwstr(id_pw);
                                                if !wv2_id.is_empty() {
                                                    let mgr_save = Arc::clone(&mgr_inner);
                                                    let aid = avello_id.clone();
                                                    tauri::async_runtime::spawn(async move {
                                                        mgr_save.set_webview2_id(&aid, wv2_id).await;
                                                    });
                                                }
                                            }
                                            Ok(())
                                        },
                                    )),
                                );
                            }
                        }
                        Ok(())
                    })),
                );
            }
        });
    }

    pub fn toggle_extension<R: Runtime>(
        webview: &tauri::Webview<R>,
        avello_id: String,
        webview2_id: Option<String>,
        name: String,
        install_path: String,
        enabled: bool,
        extensions: Arc<ExtensionManager>,
    ) {
        let _ = webview.with_webview(move |platform_wv| {
            let controller = platform_wv.controller();
            unsafe {
                let Ok(core) = controller.CoreWebView2() else {
                    return;
                };
                let Some(profile7) = get_profile7(&core) else {
                    return;
                };
                let profile_for_cb = profile7.clone();
                let _ = profile7.GetBrowserExtensions(
                    &ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |hr, list| {
                        if hr.is_err() {
                            return Ok(());
                        }
                        let mut matched = false;
                        if let Some(ext_list) = list {
                            let mut count: u32 = 0;
                            let _ = ext_list.Count(&mut count);
                            for idx in 0..count {
                                if let Ok(ext) = ext_list.GetValueAtIndex(idx) {
                                    let mut id_pw = PWSTR::null();
                                    let mut name_pw = PWSTR::null();
                                    let _ = ext.Id(&mut id_pw);
                                    let _ = ext.Name(&mut name_pw);
                                    let eid = take_pwstr(id_pw);
                                    let ename = take_pwstr(name_pw);
                                    if webview2_id.as_deref() == Some(eid.as_str())
                                        || ename.eq_ignore_ascii_case(&name)
                                    {
                                        matched = true;
                                        let _ = ext.Enable(
                                            enabled,
                                            &BrowserExtensionEnableCompletedHandler::create(
                                                Box::new(|_| Ok(())),
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                        if !matched
                            && enabled
                            && !install_path.is_empty()
                            && std::path::Path::new(&install_path).is_dir()
                        {
                            let mgr_inner = Arc::clone(&extensions);
                            let aid = avello_id.clone();
                            let path_hs = HSTRING::from(install_path.as_str());
                            let _ = profile_for_cb.AddBrowserExtension(
                                &path_hs,
                                &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                                    move |add_hr, installed_ext| {
                                        if add_hr.is_ok() {
                                            if let Some(ext_com) = installed_ext {
                                                let mut id_pw = PWSTR::null();
                                                let _ = ext_com.Id(&mut id_pw);
                                                let wv2_id = take_pwstr(id_pw);
                                                if !wv2_id.is_empty() {
                                                    let mgr_save = Arc::clone(&mgr_inner);
                                                    let aid_inner = aid.clone();
                                                    tauri::async_runtime::spawn(async move {
                                                        mgr_save
                                                            .set_webview2_id(&aid_inner, wv2_id)
                                                            .await;
                                                    });
                                                }
                                            }
                                        }
                                        Ok(())
                                    },
                                )),
                            );
                        }
                        Ok(())
                    })),
                );
            }
        });
    }

    pub fn remove_extension<R: Runtime>(
        webview: &tauri::Webview<R>,
        webview2_id: Option<String>,
        name: String,
    ) {
        let _ = webview.with_webview(move |platform_wv| {
            let controller = platform_wv.controller();
            unsafe {
                let Ok(core) = controller.CoreWebView2() else {
                    return;
                };
                let Some(profile7) = get_profile7(&core) else {
                    return;
                };
                let _ = profile7.GetBrowserExtensions(
                    &ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |hr, list| {
                        if hr.is_err() {
                            return Ok(());
                        }
                        if let Some(ext_list) = list {
                            let mut count: u32 = 0;
                            let _ = ext_list.Count(&mut count);
                            for idx in 0..count {
                                if let Ok(ext) = ext_list.GetValueAtIndex(idx) {
                                    let mut id_pw = PWSTR::null();
                                    let mut name_pw = PWSTR::null();
                                    let _ = ext.Id(&mut id_pw);
                                    let _ = ext.Name(&mut name_pw);
                                    let eid = take_pwstr(id_pw);
                                    let ename = take_pwstr(name_pw);
                                    if webview2_id.as_deref() == Some(eid.as_str())
                                        || ename.eq_ignore_ascii_case(&name)
                                    {
                                        let _ = ext.Remove(
                                            &BrowserExtensionRemoveCompletedHandler::create(
                                                Box::new(|_| Ok(())),
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                        Ok(())
                    })),
                );
            }
        });
    }
}
