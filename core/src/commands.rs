//! Tauri IPC Commands
//!
//! Exposes browser core functionality to the frontend via Tauri's invoke system.

use std::sync::Arc;

use tauri::{Emitter, Manager, State};
use tracing::{debug, info};

use crate::config::Config;
use crate::engine::{BrowserEngine, NavigationRequest, WindowConfig, WindowBounds};
use crate::privacy::{TelemetryGuard, ConsentStatus, AuditLog};
use crate::profile::{ProfileManager, Profile, ProfileSettings, StorageQuota};
use crate::session::{
    clear_session_at, load_session_from, save_session_to, session_file_path, SessionData,
};
use crate::AppState;

// Use std::result::Result for Tauri commands (anyhow::Result only takes one type parameter)
type CommandResult<T> = std::result::Result<T, String>;

/// Configuration commands
#[tauri::command]
pub async fn get_config(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Config> {
    Ok(state.config.read().clone())
}

#[tauri::command]
pub async fn update_config(
    state: State<'_, AppState<tauri::Wry>>,
    key: String,
    value: serde_json::Value,
) -> CommandResult<()> {
    let config = {
        let mut cfg = state.config.write();
        cfg.set(&key, value).map_err(|e| e.to_string())?;
        cfg.clone()
    };
    if key == "privacy.adblock_enabled" {
        state.adblock.set_enabled(config.privacy.adblock_enabled);
    } else if key == "privacy.block_trackers" {
        state.adblock.set_trackers_enabled(config.privacy.block_trackers);
    } else if key == "privacy.adblock_custom_rules" {
        state.adblock.set_custom_rules(&config.privacy.adblock_custom_rules);
    }
    config.save().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn reset_config(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    let config = {
        let mut cfg = state.config.write();
        cfg.reset().map_err(|e| e.to_string())?;
        cfg.clone()
    };
    config.save().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn export_config(
    state: State<'_, AppState<tauri::Wry>>,
    format: String, // "json" or "toml"
) -> CommandResult<String> {
    let config = state.config.read();
    match format.as_str() {
        "json" => config.export_json().map_err(|e| e.to_string()),
        "toml" => config.export_toml().map_err(|e| e.to_string()),
        _ => Err(format!("Invalid format: {}", format)),
    }
}

#[tauri::command]
pub async fn import_config(
    state: State<'_, AppState<tauri::Wry>>,
    data: String,
    format: String,
) -> CommandResult<()> {
    let config = {
        let mut cfg = state.config.write();
        match format.as_str() {
            "json" => cfg.import_json(&data).map_err(|e| e.to_string())?,
            "toml" => cfg.import_toml(&data).map_err(|e| e.to_string())?,
            _ => return Err(format!("Invalid format: {}", format)),
        }
        cfg.clone()
    };
    config.save().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_css_variables(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<String> {
    Ok(state.config.read().css_variables())
}

/// Window/tab management commands
#[tauri::command]
pub async fn create_window(
    state: State<'_, AppState<tauri::Wry>>,
    url: String,
    incognito: bool,
    profile_id: Option<String>,
) -> CommandResult<String> {
    let profile_id = profile_id.unwrap_or_else(|| state.config.read().profile.active_profile.clone());
    let profile = state.profiles.get_profile(&profile_id).map_err(|e| e.to_string())?;

    let window_id = uuid::Uuid::new_v4().to_string();
    let config = WindowConfig {
        id: window_id.clone(),
        profile_id,
        url,
        title: "New Tab".to_string(),
        bounds: None,
        incognito,
        user_agent: None,
        attributes: serde_json::json!({}),
    };

    let _window = state.engine.create_window(&state.app_handle, config, &profile).await.map_err(|e| e.to_string())?;
    Ok(window_id)
}

#[tauri::command]
pub async fn close_window(
    state: State<'_, AppState<tauri::Wry>>,
    window_id: String,
) -> CommandResult<()> {
    if let Some(window) = state.engine.get_window(&window_id) {
        window.close().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn list_windows(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<serde_json::Value>> {
    let windows = state.engine.windows();
    let mut result = Vec::new();
    for window in windows {
        result.push(serde_json::json!({
            "id": window.id(),
            "profile_id": window.profile_id(),
            "url": window.url(),
            "title": window.title(),
            "bounds": window.bounds(),
            "incognito": window.is_incognito(),
            "loading": window.is_loading(),
        }));
    }
    Ok(result)
}

#[tauri::command]
pub async fn navigate(
    state: State<'_, AppState<tauri::Wry>>,
    window_id: String,
    url: String,
) -> CommandResult<()> {
    let request = NavigationRequest {
        url,
        method: "GET".to_string(),
        headers: vec![],
        body: None,
        referrer: None,
        user_initiated: true,
        target_id: Some(window_id.clone()),
    };
    state.engine.navigate(&window_id, request).await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn go_back(
    state: State<'_, AppState<tauri::Wry>>,
    window_id: String,
) -> CommandResult<()> {
    if let Some(window) = state.engine.get_window(&window_id) {
        window.go_back().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn go_forward(
    state: State<'_, AppState<tauri::Wry>>,
    window_id: String,
) -> CommandResult<()> {
    if let Some(window) = state.engine.get_window(&window_id) {
        window.go_forward().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn reload(
    state: State<'_, AppState<tauri::Wry>>,
    window_id: String,
) -> CommandResult<()> {
    if let Some(window) = state.engine.get_window(&window_id) {
        window.reload().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Profile commands
#[tauri::command]
pub async fn list_profiles(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<Profile>> {
    Ok(state.profiles.list_profiles().into_iter().map(|p| (*p).clone()).collect())
}

#[tauri::command]
pub async fn create_profile(
    state: State<'_, AppState<tauri::Wry>>,
    name: String,
) -> CommandResult<Profile> {
    let profile = state.profiles.create_profile(&name).await.map_err(|e| e.to_string())?;
    Ok((*profile).clone())
}

#[tauri::command]
pub async fn delete_profile(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<()> {
    state.profiles.delete_profile(&id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_active_profile(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<()> {
    state.profiles.set_active(&id).await.map_err(|e| e.to_string())?;
    let _ = state.profiles.touch_profile(&id).await;
    let cfg_clone = {
        let mut cfg = state.config.write();
        cfg.profile.active_profile = id.clone();
        cfg.clone()
    };
    let _ = cfg_clone.save().await;

    // Close existing child tab webviews so next activation mounts under the selected profile's storage directory.
    for entry in state.tab_webviews.iter() {
        let _ = entry.value().close();
    }
    state.tab_webviews.clear();
    state.tab_view_cache.clear();
    let _ = state.app_handle.emit("active-profile-changed", id);
    Ok(())
}

#[tauri::command]
pub async fn get_profile_settings(
    state: State<'_, AppState<tauri::Wry>>,
    profile_id: String,
) -> CommandResult<ProfileSettings> {
    let profile = state.profiles.get_profile(&profile_id).map_err(|e| e.to_string())?;
    Ok(profile.settings.clone())
}

#[tauri::command]
pub async fn update_profile_settings(
    state: State<'_, AppState<tauri::Wry>>,
    profile_id: String,
    settings: ProfileSettings,
) -> CommandResult<()> {
    state
        .profiles
        .update_profile_settings(&profile_id, settings)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn get_storage_quota(
    state: State<'_, AppState<tauri::Wry>>,
    profile_id: String,
) -> CommandResult<StorageQuota> {
    state.profiles.storage_quota(&profile_id).await.map_err(|e| e.to_string())
}

/// Privacy/Telemetry commands
#[tauri::command]
pub async fn get_consent_status(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<ConsentStatus> {
    Ok(state.telemetry.consent_status())
}

#[tauri::command]
pub async fn enable_telemetry(
    state: State<'_, AppState<tauri::Wry>>,
    consent: bool,
) -> CommandResult<bool> {
    Ok(state.telemetry.enable_telemetry(consent))
}

#[tauri::command]
pub async fn disable_telemetry(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    state.telemetry.disable_telemetry();
    Ok(())
}

#[tauri::command]
pub async fn enable_crash_reports(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<bool> {
    state.telemetry.enable_crash_reports().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn disable_crash_reports(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    state.telemetry.disable_crash_reports();
    Ok(())
}

#[tauri::command]
pub async fn get_inspector_logs(
    state: State<'_, AppState<tauri::Wry>>,
    filter_status: Option<String>,
    filter_purpose: Option<String>,
    limit: Option<usize>,
) -> CommandResult<Vec<crate::privacy::InspectorEntry>> {
    let inspector = state.telemetry.inspector();
    let mut entries = if let Some(status) = filter_status {
        match status.as_str() {
            "blocked" => inspector.entries_by_status(crate::privacy::InspectorStatus::Blocked),
            "allowed" => inspector.entries_by_status(crate::privacy::InspectorStatus::Allowed),
            _ => inspector.entries(),
        }
    } else {
        inspector.entries()
    };

    if let Some(purpose) = filter_purpose {
        if let Ok(purpose_enum) = serde_json::from_str::<crate::privacy::InspectorPurpose>(&format!("\"{}\"", purpose)) {
            entries = entries.into_iter().filter(|e| e.purpose == purpose_enum).collect();
        }
    }

    if let Some(limit) = limit {
        entries.truncate(limit);
    }

    Ok(entries)
}

#[tauri::command]
pub async fn clear_inspector_logs(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    state.telemetry.inspector().clear();
    Ok(())
}

#[tauri::command]
pub async fn export_audit_log(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<AuditLog> {
    Ok(state.telemetry.export_audit_log())
}

#[tauri::command]
pub async fn get_telemetry_stats(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<serde_json::Value> {
    Ok(serde_json::json!({
        "blocked": state.telemetry.blocked_count(),
        "allowed": state.telemetry.allowed_count(),
        "total": state.telemetry.blocked_count() + state.telemetry.allowed_count(),
    }))
}

/// Check GitHub Releases (`iDominiqe/Avello`) for a newer Avello version
#[tauri::command]
pub async fn check_updates(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<crate::updater::UpdateCheckResult> {
    state
        .updater
        .check_updates()
        .await
        .map_err(|e| e.to_string())
}

/// Download the latest Avello installer from GitHub Releases and launch it
#[tauri::command]
pub async fn download_and_install_update(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<String> {
    let path = state
        .updater
        .download_and_install()
        .await
        .map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Return current auto-updater status and last cached check result
#[tauri::command]
pub async fn get_update_status(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<serde_json::Value> {
    Ok(serde_json::json!({
        "status": state.updater.status(),
        "last_result": state.updater.last_result(),
        "current_version": env!("CARGO_PKG_VERSION"),
        "repo": crate::updater::GITHUB_REPO,
    }))
}

#[tauri::command]
pub async fn get_system_info(
    _state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<serde_json::Value> {
    Ok(serde_json::json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "version": env!("CARGO_PKG_VERSION"),
        "engine": "wry",
    }))
}

/// Navigate a tab's native child webview (creating it if needed)
#[tauri::command]
pub async fn navigate_tab(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
    zoom: f64,
    incognito: Option<bool>,
    keep_visible_tab_ids: Option<Vec<String>>,
) -> CommandResult<()> {
    let keep_ids: std::collections::HashSet<&str> = keep_visible_tab_ids
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(String::as_str)
        .collect();
    for entry in state.tab_webviews.iter() {
        if entry.key() != &tab_id && !keep_ids.contains(entry.key().as_str()) {
            let _ = entry.value().hide();
            state
                .tab_view_cache
                .entry(entry.key().clone())
                .and_modify(|c| c.visible = false);
        }
    }

    if url.starts_with("about:") || url.starts_with("browser:") {
        if let Some(wv) = state.tab_webviews.get(&tab_id) {
            let _ = wv.hide();
        }
        state
            .tab_view_cache
            .entry(tab_id)
            .and_modify(|c| c.visible = false);
        return Ok(());
    }

    let mut effective_url = url.clone();
    let https_only = state.config.read().privacy.https_only;
    if https_only && effective_url.starts_with("http://") {
        if let Ok(mut u) = url::Url::parse(&effective_url) {
            let is_local = matches!(u.host_str(), Some("localhost") | Some("127.0.0.1") | Some("::1") | Some("[::1]"));
            if !is_local {
                let _ = u.set_scheme("https");
                effective_url = u.to_string();
            }
        }
    }

    let parsed_url: url::Url = effective_url.parse().map_err(|e: url::ParseError| e.to_string())?;
    let safe_w = width.max(10.0);
    let safe_h = height.max(10.0);
    let ix = x.round() as i32;
    let iy = y.round() as i32;
    let iw = safe_w.round() as i32;
    let ih = safe_h.round() as i32;
    let zoom_milli = (zoom * 1000.0).round() as i32;

    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.navigate(parsed_url).map_err(|e| e.to_string())?;
        let _ = wv.set_bounds(tauri::Rect {
            position: tauri::LogicalPosition::new(x, y).into(),
            size: tauri::LogicalSize::new(safe_w, safe_h).into(),
        });
        let _ = wv.set_zoom(zoom);
        if visible {
            let _ = wv.show();
        } else {
            let _ = wv.hide();
        }
        state.tab_view_cache.insert(
            tab_id,
            crate::TabViewCache {
                x: ix,
                y: iy,
                width: iw,
                height: ih,
                visible,
                zoom_milli,
            },
        );
        return Ok(());
    }

    let main_window = state
        .app_handle
        .get_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let app_for_load = state.app_handle.clone();
    let tab_id_load = tab_id.clone();
    let muted_for_load = Arc::clone(&state.muted_tabs);
    let app_for_title = state.app_handle.clone();
    let tab_id_title = tab_id.clone();
    let adblock_for_nav = Arc::clone(&state.adblock);
    let app_for_adblock = state.app_handle.clone();
    let tab_id_nav = tab_id.clone();
    let adblock_for_win = Arc::clone(&state.adblock);
    let app_for_win = state.app_handle.clone();
    let tab_id_win = tab_id.clone();

    let (
        browser_args,
        adblock_enabled,
        page_zoom_enabled,
        block_fingerprinting,
        js_enabled,
        custom_ua,
        proxy_url,
        whitelist,
        bg_color,
    ) = {
        let cfg = state.config.read();
        let (r, g, b) = match cfg.theme.mode {
            crate::config::ThemeMode::Light => (255, 255, 255),
            crate::config::ThemeMode::Amoled => (0, 0, 0),
            crate::config::ThemeMode::Custom => {
                if let Some(ref ct) = cfg.theme.custom_theme {
                    let h = ct.bg_primary.trim_start_matches('#');
                    if h.len() == 6 {
                        (
                            u8::from_str_radix(&h[0..2], 16).unwrap_or(9),
                            u8::from_str_radix(&h[2..4], 16).unwrap_or(13),
                            u8::from_str_radix(&h[4..6], 16).unwrap_or(22),
                        )
                    } else {
                        (9, 13, 22)
                    }
                } else {
                    (9, 13, 22)
                }
            }
            _ => (17, 24, 39),
        };
        (
            cfg.effective_browser_args(),
            cfg.privacy.adblock_enabled && state.adblock.is_enabled(),
            cfg.theme.page_transition_zoom && cfg.theme.animations && !cfg.theme.reduced_motion,
            cfg.privacy.block_fingerprinting,
            cfg.advanced.javascript_enabled,
            cfg.advanced.custom_user_agent.trim().to_string(),
            cfg.resolved_proxy_url(),
            state.adblock.whitelist_list(),
            tauri::window::Color(r, g, b, 255),
        )
    };
    let initially_muted = state
        .muted_tabs
        .get(&tab_id)
        .map(|entry| *entry.value())
        .unwrap_or(false);
    let init_script = crate::adblock::AdBlocker::tab_init_script_with_privacy(
        adblock_enabled,
        page_zoom_enabled,
        initially_muted,
        block_fingerprinting,
        &whitelist,
    );
    let ua_string = if custom_ua.is_empty() {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".to_string()
    } else {
        custom_ua
    };
    let is_incognito = incognito.unwrap_or(false);
    let profile_data_dir = if !is_incognito && state.config.read().profile.isolated_storage {
        state
            .profiles
            .get_active()
            .ok()
            .filter(|p| !p.is_default && !p.incognito)
            .and_then(|p| state.profiles.profile_data_dir(&p.id).ok())
    } else {
        None
    };

    let downloads_mgr = Arc::clone(&state.downloads);
    let app_for_dl = state.app_handle.clone();
    let userscripts_for_load = Arc::clone(&state.userscripts);

    let mut builder = tauri::webview::WebviewBuilder::new(
        format!("tab-{}", tab_id),
        tauri::WebviewUrl::External(parsed_url),
    )
    .incognito(is_incognito)
    .background_color(bg_color)
    .additional_browser_args(&browser_args)
    .user_agent(&ua_string);
    if let Some(ref data_dir) = profile_data_dir {
        let _ = std::fs::create_dir_all(data_dir);
        builder = builder.data_directory(data_dir.clone());
    }
    if let Some(p_url) = proxy_url {
        builder = builder.proxy_url(p_url);
    }
    let builder = builder
        .initialization_script_for_all_frames(&init_script)
    .on_download(move |_wv, event| match event {
        tauri::webview::DownloadEvent::Requested { url, destination } => {
            let file_name = destination
                .file_name()
                .map(|s| s.to_os_string())
                .unwrap_or_else(|| std::ffi::OsString::from("download"));
            let dest_path = crate::downloads::default_download_dir().join(file_name);
            *destination = dest_path.clone();
            let entry = downloads_mgr.record_started(url.as_str(), &dest_path);
            let _ = app_for_dl.emit("download-updated", &entry);
            let dl_save = Arc::clone(&downloads_mgr);
            tauri::async_runtime::spawn(async move {
                let _ = dl_save.save().await;
            });
            true
        }
        tauri::webview::DownloadEvent::Finished { url, path, success } => {
            if let Some(entry) = downloads_mgr.record_finished(url.as_str(), path.as_deref(), success) {
                let _ = app_for_dl.emit("download-updated", &entry);
                let dl_save = Arc::clone(&downloads_mgr);
                tauri::async_runtime::spawn(async move {
                    let _ = dl_save.save().await;
                });
            }
            true
        }
        _ => true,
    })
    .on_navigation(move |nav_url| {
        let url_str = nav_url.as_str();
        if adblock_for_nav.is_ad_navigation(url_str) {
            adblock_for_nav.increment_tab_blocked(&tab_id_nav, 1);
            let _ = app_for_adblock.emit("adblock-stats", adblock_for_nav.stats());
            debug!("AdBlocker blocked navigation: {}", url_str);
            return false;
        }
        true
    })
    .on_new_window(move |popup_url, _features| {
        let url_str = popup_url.as_str().to_string();
        if adblock_for_win.is_ad_navigation(&url_str) {
            adblock_for_win.increment_tab_blocked(&tab_id_win, 1);
            let _ = app_for_win.emit("adblock-stats", adblock_for_win.stats());
            debug!("AdBlocker blocked popup window: {}", url_str);
        } else if url_str.starts_with("http://") || url_str.starts_with("https://") {
            let _ = app_for_win.emit(
                "tab-open-url",
                serde_json::json!({ "url": url_str }),
            );
        }
        tauri::webview::NewWindowResponse::Deny
    })
    .on_page_load(move |wv, payload| {
        let loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
        let page_url = payload.url().to_string();
        let phase = if loading { "document-start" } else { "document-end" };
        if let Some(js) = userscripts_for_load.matching_js_for_url(&page_url, phase) {
            let _ = wv.eval(&js);
        }
        if !loading {
            if let Some(m) = muted_for_load.get(&tab_id_load) {
                if *m.value() {
                    let _ = wv.eval("if (window.__BROWSER_SET_MUTED__) window.__BROWSER_SET_MUTED__(true);");
                }
            }
        }
        let _ = app_for_load.emit(
            "tab-page-load",
            serde_json::json!({
                "tab_id": tab_id_load,
                "url": page_url,
                "loading": loading,
            }),
        );
    })
    .on_document_title_changed(move |_wv, title| {
        let _ = app_for_title.emit(
            "tab-title-changed",
            serde_json::json!({
                "tab_id": tab_id_title,
                "title": title,
            }),
        );
    });

    let wv = main_window
        .add_child(
            builder,
            tauri::LogicalPosition::new(x, y),
            tauri::LogicalSize::new(safe_w, safe_h),
        )
        .map_err(|e| e.to_string())?;

    crate::webview2_native::attach_native_tab_protections(
        &wv,
        tab_id.clone(),
        Arc::clone(&state.adblock),
        state.app_handle.clone(),
        js_enabled,
    );

    let _ = wv.set_zoom(zoom);
    if !visible {
        let _ = wv.hide();
    }

    state.tab_view_cache.insert(
        tab_id.clone(),
        crate::TabViewCache {
            x: ix,
            y: iy,
            width: iw,
            height: ih,
            visible,
            zoom_milli,
        },
    );
    state.tab_webviews.insert(tab_id, wv);
    Ok(())
}

/// Desired geometry and visibility for a single child tab webview.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct TabViewSpec {
    /// Tab identifier matching a child webview key (`tab-{id}`).
    pub tab_id: String,
    /// Logical X offset inside the main window.
    pub x: f64,
    /// Logical Y offset inside the main window.
    pub y: f64,
    /// Logical viewport width.
    pub width: f64,
    /// Logical viewport height.
    pub height: f64,
    /// Whether this tab webview should be visible.
    pub visible: bool,
    /// Page zoom scale (e.g. `1.0`).
    pub zoom: f64,
}

fn apply_tab_view_specs(state: &AppState<tauri::Wry>, specs: &[TabViewSpec]) {
    let spec_map: std::collections::HashMap<&str, &TabViewSpec> = specs
        .iter()
        .map(|s| (s.tab_id.as_str(), s))
        .collect();

    for entry in state.tab_webviews.iter() {
        let key = entry.key();
        let wv = entry.value();
        let prev = state.tab_view_cache.get(key).map(|c| *c.value());

        if let Some(spec) = spec_map.get(key.as_str()) {
            let can_show = spec.visible && spec.width >= 10.0 && spec.height >= 10.0;
            let ix = spec.x.round() as i32;
            let iy = spec.y.round() as i32;
            let iw = spec.width.round() as i32;
            let ih = spec.height.round() as i32;
            let zoom_milli = (spec.zoom * 1000.0).round() as i32;

            if can_show {
                let need_bounds = prev
                    .map_or(true, |p| p.x != ix || p.y != iy || p.width != iw || p.height != ih);
                let need_zoom = prev.map_or(true, |p| p.zoom_milli != zoom_milli);
                let need_show = prev.map_or(true, |p| !p.visible);

                if need_bounds {
                    let _ = wv.set_bounds(tauri::Rect {
                        position: tauri::LogicalPosition::new(spec.x, spec.y).into(),
                        size: tauri::LogicalSize::new(spec.width, spec.height).into(),
                    });
                }
                if need_zoom {
                    let _ = wv.set_zoom(spec.zoom);
                }
                if need_show {
                    let _ = wv.show();
                }

                if need_bounds || need_zoom || need_show {
                    state.tab_view_cache.insert(
                        key.clone(),
                        crate::TabViewCache {
                            x: ix,
                            y: iy,
                            width: iw,
                            height: ih,
                            visible: true,
                            zoom_milli,
                        },
                    );
                }
                continue;
            }
        }

        let was_visible = prev.map_or(true, |p| p.visible);
        if was_visible {
            let _ = wv.hide();
            state
                .tab_view_cache
                .entry(key.clone())
                .and_modify(|c| c.visible = false)
                .or_insert(crate::TabViewCache {
                    x: prev.map_or(0, |p| p.x),
                    y: prev.map_or(0, |p| p.y),
                    width: prev.map_or(0, |p| p.width),
                    height: prev.map_or(0, |p| p.height),
                    visible: false,
                    zoom_milli: prev.map_or(1000, |p| p.zoom_milli),
                });
        }
    }
}

/// Synchronize active tab child webview visibility, bounds, and zoom (diffed to prevent flicker)
#[tauri::command]
pub async fn sync_active_tab_view(
    state: State<'_, AppState<tauri::Wry>>,
    active_tab_id: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    visible: bool,
    zoom: f64,
) -> CommandResult<()> {
    let specs = active_tab_id
        .map(|tab_id| {
            vec![TabViewSpec {
                tab_id,
                x,
                y,
                width,
                height,
                visible,
                zoom,
            }]
        })
        .unwrap_or_default();
    apply_tab_view_specs(&state, &specs);
    Ok(())
}

/// Synchronize one or more visible child tab webviews (supports Split View panes)
#[tauri::command]
pub async fn sync_tab_views(
    state: State<'_, AppState<tauri::Wry>>,
    panes: Vec<TabViewSpec>,
) -> CommandResult<()> {
    apply_tab_view_specs(&state, &panes);
    Ok(())
}

/// Load persisted browser session (`session.json`) if available
#[tauri::command]
pub async fn load_session() -> CommandResult<Option<SessionData>> {
    let path = session_file_path().map_err(|e| e.to_string())?;
    Ok(load_session_from(&path).await)
}

/// Save open non-incognito tabs, workspaces, and split state atomically
#[tauri::command]
pub async fn save_session(session: SessionData) -> CommandResult<()> {
    let path = session_file_path().map_err(|e| e.to_string())?;
    save_session_to(&path, &session)
        .await
        .map_err(|e| e.to_string())
}

/// Delete persisted session file (`session.json`)
#[tauri::command]
pub async fn clear_session() -> CommandResult<()> {
    let path = session_file_path().map_err(|e| e.to_string())?;
    clear_session_at(&path).await.map_err(|e| e.to_string())
}

/// Close and remove a tab's native child webview
#[tauri::command]
pub async fn close_tab_webview(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> CommandResult<()> {
    state.muted_tabs.remove(&tab_id);
    state.tab_view_cache.remove(&tab_id);
    state.adblock.clear_tab(&tab_id);
    if let Some((_, wv)) = state.tab_webviews.remove(&tab_id) {
        let _ = wv.close();
    }
    Ok(())
}

/// Mute or unmute audio playback inside a tab's native child webview
#[tauri::command]
pub async fn set_tab_muted(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
    muted: bool,
) -> CommandResult<()> {
    state.muted_tabs.insert(tab_id.clone(), muted);
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        let flag = if muted { "true" } else { "false" };
        let _ = wv.eval(&format!(
            "if (window.__BROWSER_SET_MUTED__) {{ window.__BROWSER_SET_MUTED__({flag}); }} else {{ document.querySelectorAll('audio,video').forEach(el => el.muted = {flag}); }}"
        ));
    }
    Ok(())
}

/// Return built-in AdBlocker stats and whitelist
#[tauri::command]
pub async fn get_adblock_stats(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<crate::adblock::AdBlockStats> {
    Ok(state.adblock.stats())
}

/// Enable or disable the built-in AdBlocker and persist to config
#[tauri::command]
pub async fn set_adblock_enabled(
    state: State<'_, AppState<tauri::Wry>>,
    enabled: bool,
) -> CommandResult<crate::adblock::AdBlockStats> {
    state.adblock.set_enabled(enabled);
    let cfg_clone = {
        let mut cfg = state.config.write();
        cfg.privacy.adblock_enabled = enabled;
        let _ = cfg.set("privacy.adblock_enabled", serde_json::json!(enabled));
        cfg.clone()
    };
    cfg_clone.save().await.map_err(|e| e.to_string())?;
    let stats = state.adblock.stats();
    let _ = state.app_handle.emit("adblock-stats", &stats);
    Ok(stats)
}

/// Toggle a hostname in the AdBlocker whitelist and persist to config
#[tauri::command]
pub async fn toggle_adblock_whitelist(
    state: State<'_, AppState<tauri::Wry>>,
    host: String,
) -> CommandResult<crate::adblock::AdBlockStats> {
    state.adblock.toggle_whitelist(&host);
    let list = state.adblock.whitelist_list();
    let cfg_clone = {
        let mut cfg = state.config.write();
        cfg.privacy.adblock_whitelist = list.clone();
        let _ = cfg.set("privacy.adblock_whitelist", serde_json::json!(list));
        cfg.clone()
    };
    cfg_clone.save().await.map_err(|e| e.to_string())?;
    let stats = state.adblock.stats();
    let _ = state.app_handle.emit("adblock-stats", &stats);
    Ok(stats)
}

/// Fetch a site's favicon directly from its origin and cache locally (returns `None` for incognito tabs)
#[tauri::command]
pub async fn fetch_favicon(
    state: State<'_, AppState<tauri::Wry>>,
    url: String,
    incognito: bool,
) -> CommandResult<Option<String>> {
    Ok(state.favicons.get_or_fetch(&url, incognito).await)
}

/// Return per-tab shield counters and active privacy protection flags
#[tauri::command]
pub async fn get_site_shields(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
    url: String,
) -> CommandResult<serde_json::Value> {
    let host = url::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_default();
    let whitelisted = !host.is_empty() && state.adblock.is_whitelisted(&host);
    let cfg = state.config.read();
    Ok(serde_json::json!({
        "enabled": cfg.privacy.adblock_enabled && state.adblock.is_enabled(),
        "blocked_total": state.adblock.blocked_count(),
        "blocked_tab": state.adblock.tab_blocked_count(&tab_id),
        "whitelisted": whitelisted,
        "hostname": host,
        "https_only": cfg.privacy.https_only,
        "trackers_blocked": cfg.privacy.block_trackers,
        "fingerprinting_blocked": cfg.privacy.block_fingerprinting,
    }))
}

/// Return custom EasyList / ABP filter rules
#[tauri::command]
pub async fn get_adblock_rules(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<String>> {
    Ok(state.adblock.custom_rules())
}

/// Replace custom EasyList / ABP filter rules and persist to config
#[tauri::command]
pub async fn set_adblock_rules(
    state: State<'_, AppState<tauri::Wry>>,
    rules: Vec<String>,
) -> CommandResult<Vec<String>> {
    state.adblock.set_custom_rules(&rules);
    let saved_rules = state.adblock.custom_rules();
    let cfg_clone = {
        let mut cfg = state.config.write();
        cfg.privacy.adblock_custom_rules = saved_rules.clone();
        cfg.clone()
    };
    cfg_clone.save().await.map_err(|e| e.to_string())?;
    Ok(saved_rules)
}

/// Clear all WebView2 browsing data, favicon cache, and persisted session
#[tauri::command]
pub async fn clear_all_browsing_data(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    for entry in state.tab_webviews.iter() {
        let _ = entry.value().clear_all_browsing_data();
    }
    if let Some(ui_wv) = state.app_handle.get_webview("ui") {
        let _ = ui_wv.clear_all_browsing_data();
    }
    state.favicons.clear().await;
    state.telemetry.inspector().clear();
    if let Ok(path) = session_file_path() {
        let _ = clear_session_at(&path).await;
    }
    Ok(())
}

/// Export user configuration, consent status, and outgoing request audit log as JSON
#[tauri::command]
pub async fn export_privacy_bundle(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<String> {
    let config = state.config.read().clone();
    let audit = state.telemetry.export_audit_log();
    let bundle = serde_json::json!({
        "browser": "Avello",
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": audit.exported_at,
        "config": config,
        "audit_log": audit,
    });
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

/// Navigate back in a tab's native child webview
#[tauri::command]
pub async fn tab_go_back(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> CommandResult<()> {
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.eval("window.history.back()").map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Navigate forward in a tab's native child webview
#[tauri::command]
pub async fn tab_go_forward(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> CommandResult<()> {
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.eval("window.history.forward()").map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Reload a tab's native child webview
#[tauri::command]
pub async fn tab_reload(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> CommandResult<()> {
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.eval("window.location.reload()").map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Return active Chromium / WebView2 runtime status and performance profile
#[tauri::command]
pub async fn get_engine_status(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<crate::chromium_fallback::EngineRuntimeStatus> {
    let mut status = state.engine_status.clone();
    let cfg = state.config.read();
    status.performance_mode = cfg.advanced.performance_mode;
    status.browser_args = cfg.advanced.performance_mode.browser_args_tuned(
        cfg.advanced.hardware_acceleration,
        cfg.advanced.memory_limit_mb,
        cfg.advanced.raster_threads,
        cfg.advanced.smooth_scrolling,
    );
    Ok(status)
}

/// Synchronize the host Win32 window and child webviews background color with the active UI theme
#[tauri::command]
pub async fn set_window_bg_color(
    state: State<'_, AppState<tauri::Wry>>,
    r: u8,
    g: u8,
    b: u8,
) -> CommandResult<()> {
    let color = Some(tauri::window::Color(r, g, b, 255));
    if let Some(main_window) = state.app_handle.get_window("main") {
        let _ = main_window.set_background_color(color);
    }
    if let Some(ui_wv) = state.app_handle.get_webview("ui") {
        let _ = ui_wv.set_background_color(color);
    }
    for entry in state.tab_webviews.iter() {
        let _ = entry.value().set_background_color(color);
    }
    Ok(())
}

async fn eval_webview_json(
    wv: &tauri::Webview<tauri::Wry>,
    script: &str,
) -> CommandResult<serde_json::Value> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx_cell = std::sync::Arc::new(parking_lot::Mutex::new(Some(tx)));
    let tx_cb = std::sync::Arc::clone(&tx_cell);
    wv.eval_with_callback(script, move |res| {
        if let Some(sender) = tx_cb.lock().take() {
            let _ = sender.send(res);
        }
    })
    .map_err(|e| e.to_string())?;

    let raw = tokio::time::timeout(std::time::Duration::from_secs(3), rx)
        .await
        .map_err(|_| "WebView script evaluation timed out".to_string())?
        .map_err(|_| "WebView script evaluation cancelled".to_string())?;

    Ok(serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::Value::String(raw)))
}

/// Search text inside a tab's native child webview and return match counts
#[tauri::command]
pub async fn tab_find_in_page(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
    query: String,
    forward: bool,
    reset: Option<bool>,
) -> CommandResult<serde_json::Value> {
    let Some(wv) = state.tab_webviews.get(&tab_id) else {
        return Ok(serde_json::json!({ "totalMatches": 0, "activeMatch": 0 }));
    };
    let q_json = serde_json::to_string(&query).unwrap_or_else(|_| "\"\"".to_string());
    let fwd = if forward { "true" } else { "false" };
    let rst = if reset.unwrap_or(false) { "true" } else { "false" };

    let script = format!(
        r#"(() => {{
  const query = {q_json};
  const forward = {fwd};
  const reset = {rst};
  try {{
    const sel = window.getSelection();
    if (!query || !query.trim()) {{
      if (sel) sel.removeAllRanges();
      window.__AVELLO_FIND_STATE__ = {{ query: '', idx: 0 }};
      return JSON.stringify({{ totalMatches: 0, activeMatch: 0 }});
    }}
    const hay = document.body ? (document.body.innerText || '') : '';
    const qLower = query.toLowerCase();
    const hLower = hay.toLowerCase();
    let total = 0;
    let pos = 0;
    while (true) {{
      const foundAt = hLower.indexOf(qLower, pos);
      if (foundAt === -1) break;
      total++;
      pos = foundAt + Math.max(1, qLower.length);
      if (total > 2000) break;
    }}
    if (reset && sel) {{
      sel.removeAllRanges();
      window.__AVELLO_FIND_STATE__ = {{ query: qLower, idx: 0 }};
    }}
    const found = total > 0 && window.find(query, false, !forward, true, false, false, false);
    const st = window.__AVELLO_FIND_STATE__ || {{ query: qLower, idx: 0 }};
    let idx = st.query === qLower ? st.idx : 0;
    if (total === 0) {{
      idx = 0;
    }} else if (found) {{
      idx = forward ? ((idx % total) + 1) : (idx <= 1 ? total : idx - 1);
    }} else {{
      idx = 1;
    }}
    window.__AVELLO_FIND_STATE__ = {{ query: qLower, idx }};
    return JSON.stringify({{ totalMatches: total, activeMatch: total > 0 ? idx : 0 }});
  }} catch (_) {{
    return JSON.stringify({{ totalMatches: 0, activeMatch: 0 }});
  }}
}})()"#
    );
    eval_webview_json(&wv, &script).await
}

/// Extract clean readable article content from a tab for Reader Mode
#[tauri::command]
pub async fn extract_tab_reader_content(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> CommandResult<serde_json::Value> {
    let wv = state
        .tab_webviews
        .get(&tab_id)
        .ok_or_else(|| "Tab webview is not active".to_string())?;

    let script = r#"(() => {
  try {
    const cleanRoot = (el) => {
      const clone = el.cloneNode(true);
      clone.querySelectorAll('script,style,noscript,iframe,svg,nav,aside,footer,form,button,input,ad,.ads,.advertisement,[aria-hidden="true"]').forEach(n => n.remove());
      const allowedTags = new Set(['P','H1','H2','H3','H4','H5','H6','UL','OL','LI','BLOCKQUOTE','PRE','CODE','A','STRONG','EM','B','I','BR','HR','FIGURE','FIGCAPTION','IMG']);
      const walk = (node) => {
        for (const child of Array.from(node.children || [])) {
          walk(child);
          if (!allowedTags.has(child.tagName)) {
            if (child.tagName === 'DIV' || child.tagName === 'SECTION' || child.tagName === 'SPAN' || child.tagName === 'ARTICLE' || child.tagName === 'MAIN') {
              continue;
            }
            child.remove();
            continue;
          }
          for (const attr of Array.from(child.attributes)) {
            const name = attr.name.toLowerCase();
            const keep = (child.tagName === 'A' && name === 'href') || (child.tagName === 'IMG' && (name === 'src' || name === 'alt'));
            if (!keep || (attr.value && attr.value.trim().toLowerCase().startsWith('javascript:'))) {
              child.removeAttribute(attr.name);
            }
          }
        }
      };
      walk(clone);
      return clone;
    };

    const candidates = Array.from(document.querySelectorAll('article, main, [role="main"], .post-content, .article-body, .entry-content, .markdown-body'));
    let bestEl = candidates[0] || null;
    let bestScore = -1;
    for (const c of candidates) {
      const len = (c.innerText || '').trim().length;
      if (len > bestScore) {
        bestScore = len;
        bestEl = c;
      }
    }
    if (!bestEl || bestScore < 200) {
      const blocks = Array.from(document.querySelectorAll('section, div')).filter(d => d.querySelectorAll(':scope > p').length >= 2);
      for (const b of blocks) {
        const len = Array.from(b.querySelectorAll(':scope > p')).reduce((s, p) => s + (p.innerText || '').trim().length, 0);
        if (len > bestScore) {
          bestScore = len;
          bestEl = b;
        }
      }
    }
    const target = bestEl || document.body;
    const cleaned = cleanRoot(target);
    const title = (document.querySelector('h1')?.innerText || document.title || location.hostname).trim();
    const byline = document.querySelector('[rel="author"], .author, .byline, meta[name="author"]')?.getAttribute('content')
      || document.querySelector('[rel="author"], .author, .byline')?.textContent?.trim()
      || '';
    const siteName = document.querySelector('meta[property="og:site_name"]')?.getAttribute('content') || location.hostname;
    const textLength = (cleaned.innerText || '').trim().length;
    return JSON.stringify({
      title,
      byline: byline || undefined,
      siteName: siteName || undefined,
      contentHtml: cleaned.innerHTML,
      textLength,
      url: location.href,
    });
  } catch (e) {
    return JSON.stringify({ error: String(e) });
  }
})()"#;

    eval_webview_json(&wv, script).await
}

/// Open built-in DevTools inspector for the active tab child webview
#[tauri::command]
pub async fn tab_open_devtools(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> CommandResult<()> {
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.open_devtools();
    }
    Ok(())
}

/// List all tracked downloads (newest first)
#[tauri::command]
pub async fn list_downloads(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<crate::downloads::DownloadEntry>> {
    Ok(state.downloads.list())
}

/// Remove completed/interrupted downloads from history
#[tauri::command]
pub async fn clear_completed_downloads(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    state.downloads.clear_completed();
    state.downloads.save().await.map_err(|e| e.to_string())
}

/// Remove a single download entry by ID
#[tauri::command]
pub async fn remove_download(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<()> {
    state.downloads.remove(&id);
    state.downloads.save().await.map_err(|e| e.to_string())
}

/// Reveal downloaded file in OS file explorer
#[tauri::command]
pub async fn reveal_download(path: String) -> CommandResult<()> {
    crate::downloads::open_in_folder(&path).map_err(|e| e.to_string())
}

/// List all local JavaScript userscripts
#[tauri::command]
pub async fn list_userscripts(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<crate::userscripts::Userscript>> {
    Ok(state.userscripts.list())
}

/// Create or update a local JavaScript userscript
#[tauri::command]
pub async fn save_userscript(
    state: State<'_, AppState<tauri::Wry>>,
    script: crate::userscripts::Userscript,
) -> CommandResult<crate::userscripts::Userscript> {
    state
        .userscripts
        .upsert(script)
        .await
        .map_err(|e| e.to_string())
}

/// Enable or disable a userscript by ID
#[tauri::command]
pub async fn toggle_userscript(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
    enabled: bool,
) -> CommandResult<Option<crate::userscripts::Userscript>> {
    state
        .userscripts
        .toggle(&id, enabled)
        .await
        .map_err(|e| e.to_string())
}

/// Delete a userscript by ID
#[tauri::command]
pub async fn delete_userscript(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<()> {
    state
        .userscripts
        .remove(&id)
        .await
        .map_err(|e| e.to_string())
}

/// Register all commands with Tauri
pub fn register_commands(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            reset_config,
            export_config,
            import_config,
            get_css_variables,
            get_engine_status,
            set_window_bg_color,
            create_window,
            close_window,
            list_windows,
            navigate,
            go_back,
            go_forward,
            reload,
            navigate_tab,
            sync_active_tab_view,
            sync_tab_views,
            load_session,
            save_session,
            clear_session,
            close_tab_webview,
            tab_go_back,
            tab_go_forward,
            tab_reload,
            tab_find_in_page,
            extract_tab_reader_content,
            tab_open_devtools,
            set_tab_muted,
            get_adblock_stats,
            set_adblock_enabled,
            toggle_adblock_whitelist,
            fetch_favicon,
            get_site_shields,
            get_adblock_rules,
            set_adblock_rules,
            clear_all_browsing_data,
            export_privacy_bundle,
            list_downloads,
            clear_completed_downloads,
            remove_download,
            reveal_download,
            list_userscripts,
            save_userscript,
            toggle_userscript,
            delete_userscript,
            list_profiles,
            create_profile,
            delete_profile,
            set_active_profile,
            get_profile_settings,
            update_profile_settings,
            get_storage_quota,
            get_consent_status,
            enable_telemetry,
            disable_telemetry,
            enable_crash_reports,
            disable_crash_reports,
            get_inspector_logs,
            clear_inspector_logs,
            export_audit_log,
            get_telemetry_stats,
            check_updates,
            download_and_install_update,
            get_update_status,
            get_system_info,
        ])
}