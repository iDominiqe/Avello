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
    clear_session_at, load_session_from, save_session_to, profile_session_path, SessionData,
};
use crate::AppState;

// Use std::result::Result for Tauri commands (anyhow::Result only takes one type parameter)
type CommandResult<T> = std::result::Result<T, String>;

/// Configuration commands
#[tauri::command]
pub async fn get_config(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Config> {
    let mut cfg = state.config.read().clone();
    cfg.profile.active_profile = state.active_profile().map_err(|e|e.to_string())?.id.clone();
    Ok(cfg)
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
    } else if key == "startup.launch_on_login" {
        let _ = crate::sync_windows_autostart(config.startup.launch_on_login);
    }
    config.save().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Apply one batch of settings changes without reloading the UI for each slider step.
#[tauri::command]
pub async fn update_config_batch(
    state: State<'_, AppState<tauri::Wry>>,
    changes: std::collections::BTreeMap<String, serde_json::Value>,
) -> CommandResult<()> {
    let next = {
        let mut cfg = state.config.write();
        let mut candidate = cfg.clone();
        for (key, value) in &changes {
            candidate.set_json(key, value.clone()).map_err(|e|e.to_string())?;
        }
        cfg.replace_settings(candidate.clone());
        candidate
    };
    state.adblock.set_enabled(next.privacy.adblock_enabled);
    state.adblock.set_trackers_enabled(next.privacy.block_trackers);
    if changes.contains_key("privacy.adblock_custom_rules") {
        state.adblock.set_custom_rules(&next.privacy.adblock_custom_rules);
    }
    if changes.contains_key("startup.launch_on_login") {
        let _ = crate::sync_windows_autostart(next.startup.launch_on_login);
    }
    next.save().await.map_err(|e|e.to_string())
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
    let profile = state.profiles.get_profile(&id).map_err(|e|e.to_string())?;
    if profile.incognito { return Err("Временный профиль недоступен".into()); }
    let downloads = crate::downloads::DownloadManager::open(&profile).await.map_err(|e|e.to_string())?;
    let mut cfg = state.config.read().clone();
    cfg.profile.active_profile = id.clone();
    cfg.save().await.map_err(|e|e.to_string())?;
    state.profiles.set_active(&id).await.map_err(|e| e.to_string())?;
    state.config.write().profile.active_profile = id.clone();
    *state.downloads.write() = Arc::new(downloads);
    state.muted_tabs.clear();
    state.telemetry.inspector().clear();
    let _ = state.profiles.touch_profile(&id).await;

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
    ) = {
        let cfg = state.config.read();
        (
            cfg.effective_browser_args(),
            cfg.privacy.adblock_enabled && state.adblock.is_enabled(),
            cfg.theme.page_transition_zoom && cfg.theme.animations && !cfg.theme.reduced_motion,
            cfg.privacy.block_fingerprinting,
            cfg.advanced.javascript_enabled,
            cfg.advanced.custom_user_agent.trim().to_string(),
            cfg.resolved_proxy_url(),
            state.adblock.whitelist_list(),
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
    let profile = state.active_profile().map_err(|e|e.to_string())?;
    let profile_data_dir = if is_incognito { None } else {
        let data_dir = state.profiles.profile_data_dir(&profile.id).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&data_dir).map_err(|e|e.to_string())?;
        Some(data_dir)
    };
    let downloads_mgr = state.downloads.read().clone();
    let profiles_for_dl = Arc::clone(&state.profiles);
    let app_for_dl = state.app_handle.clone();
    let userscripts_for_load = Arc::clone(&state.userscripts);
    let extensions_for_load = Arc::clone(&state.extensions);
    let vault_for_load = Arc::clone(&state.vault);
    let cfg_for_load = Arc::clone(&state.config);
    let app_for_autofill = state.app_handle.clone();

    let mut builder = tauri::webview::WebviewBuilder::new(
        format!("tab-{}", tab_id),
        tauri::WebviewUrl::External(parsed_url),
    )
    .incognito(is_incognito)
    .browser_extensions_enabled(!is_incognito)
    // Transparent site backgrounds need the normal browser canvas, independent of the shell.
    .background_color(tauri::window::Color(255, 255, 255, 255))
    .additional_browser_args(&browser_args)
    .user_agent(&ua_string);
    if let Some(ref data_dir) = profile_data_dir {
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
            if is_incognito { return true; }
            let entry = downloads_mgr.record_started(url.as_str(), &dest_path);
            if profiles_for_dl.get_active().is_ok_and(|p| p.id == profile.id) {
                let _ = app_for_dl.emit("download-updated", &entry);
            }
            let dl_save = Arc::clone(&downloads_mgr);
            tauri::async_runtime::spawn(async move {
                let _ = dl_save.save().await;
            });
            true
        }
        tauri::webview::DownloadEvent::Finished { url, path, success } => {
            if is_incognito { return true; }
            if let Some(entry) = downloads_mgr.record_finished(url.as_str(), path.as_deref(), success) {
                if profiles_for_dl.get_active().is_ok_and(|p| p.id == profile.id) {
                    let _ = app_for_dl.emit("download-updated", &entry);
                }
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
                serde_json::json!({ "url": url_str, "incognito": is_incognito, "opener": tab_id_win }),
            );
        }
        tauri::webview::NewWindowResponse::Deny
    })
    .on_page_load(move |wv, payload| {
        let loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
        let page_url = payload.url().to_string();
        let phase = if loading { "document-start" } else { "document-end" };
        if !is_incognito {
            if let Some(js) = userscripts_for_load.matching_js_for_url(&page_url, phase) {
                let _ = wv.eval(&js);
            }
        }
        if !loading {
            if let Some(plugin_js) = (!is_incognito).then(|| extensions_for_load.matching_plugin_js_for_url(&page_url)).flatten() {
                let _ = wv.eval(&plugin_js);
            }
            if !is_incognito && cfg_for_load.read().privacy.autofill_passwords {
                let creds = vault_for_load.credentials_for_url(&page_url);
                let _ = app_for_autofill.emit(
                    "site-credentials-available",
                    serde_json::json!({
                        "tab_id": tab_id_load,
                        "count": creds.len(),
                        "url": page_url,
                    }),
                );
                if let Some(autofill_js) = crate::vault::build_autofill_script(&creds, None) {
                    let _ = wv.eval(&autofill_js);
                }
            }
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
    if !is_incognito {
        crate::webview2_native::sync_webview_extensions(&wv, Arc::clone(&state.extensions));
    }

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
                    crate::webview2_native::resume_tab(wv);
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
pub async fn load_session(state: State<'_, AppState<tauri::Wry>>) -> CommandResult<Option<SessionData>> {
    let profile = state.active_profile().map_err(|e| e.to_string())?;
    let path = profile_session_path(&profile);
    Ok(load_session_from(&path).await)
}

/// Save open non-incognito tabs, workspaces, and split state atomically
#[tauri::command]
pub async fn save_session(state: State<'_, AppState<tauri::Wry>>, profile_id:String, session: SessionData) -> CommandResult<()> {
    let profile = state.active_profile().map_err(|e|e.to_string())?;
    if profile.id != profile_id || state.config.read().privacy.clear_on_exit { return Ok(()); }
    let path = profile_session_path(&profile);
    save_session_to(&path, &session)
        .await
        .map_err(|e| e.to_string())
}

/// Delete persisted session file (`session.json`)
#[tauri::command]
pub async fn clear_session(state: State<'_, AppState<tauri::Wry>>) -> CommandResult<()> {
    let profile = state.active_profile().map_err(|e|e.to_string())?;
    let path = profile_session_path(&profile);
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
    let profile = state.active_profile().map_err(|e|e.to_string())?;
    crate::library::write(&profile.path.join("avello.sqlite"), "history", &[], &[]).map_err(|e|e.to_string())?;
    state.favicons.clear().await;
    state.telemetry.inspector().clear();
    clear_session_at(&profile_session_path(&profile)).await.map_err(|e|e.to_string())?;
    Ok(())
}

/// Export user configuration, passwords, extensions, consent status, and outgoing request audit log as JSON
#[tauri::command]
pub async fn export_privacy_bundle(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<String> {
    let config = state.config.read().clone();
    let audit = state.telemetry.export_audit_log();
    let bundle = serde_json::json!({
        "format": "avello-backup-v1",
        "browser": "Avello",
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": audit.exported_at,
        "config": config,
        "passwords": state.vault.list(),
        "userscripts": state.userscripts.list(),
        "extensions": state.extensions.list(),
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

/// Synchronize the host Win32 window and UI webview background color with the active UI theme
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

/// Restore the scroll offset when a discarded tab is reloaded.
#[tauri::command]
pub async fn restore_scroll(state:State<'_,AppState<tauri::Wry>>,tab_id:String,point:[f64;2])->CommandResult<()> {
    let Some(wv) = state.tab_webviews.get(&tab_id).map(|w|w.value().clone()) else { return Ok(()) };
    if point.iter().all(|v|v.is_finite()) {
        wv.eval(format!("requestAnimationFrame(()=>window.scrollTo({},{}))",point[0],point[1])).map_err(|e|e.to_string())?;
    }
    Ok(())
}

/// Return only scroll coordinates. An inaccessible or busy page cannot be unloaded.
#[tauri::command]
pub async fn prepare_tab_sleep(state: State<'_, AppState<tauri::Wry>>, tab_id: String) -> CommandResult<Option<[f64;2]>> {
    let Some(wv) = state.tab_webviews.get(&tab_id).map(|w| w.value().clone()) else { return Ok(None) };
    let result = eval_webview_json(&wv, "window.__avelloSleepPoint?.() ?? null").await?;
    Ok(serde_json::from_value(result).ok())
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
    Ok(state.downloads.read().list())
}

/// Remove completed/interrupted downloads from history
#[tauri::command]
pub async fn clear_completed_downloads(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    let downloads = state.downloads.read().clone();
    downloads.clear_completed();
    downloads.save().await.map_err(|e| e.to_string())
}

/// Remove a single download entry by ID
#[tauri::command]
pub async fn remove_download(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<()> {
    let downloads = state.downloads.read().clone();
    downloads.remove(&id);
    downloads.save().await.map_err(|e| e.to_string())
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

// ============================================================================
// Extensions & Plugins Commands
// ============================================================================

/// List all installed Chromium extensions and built-in Avello plugins
#[tauri::command]
pub async fn list_extensions(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<crate::extensions::BrowserExtensionRecord>> {
    Ok(state.extensions.list())
}

/// List curated built-in Avello plugins with install/enabled status
#[tauri::command]
pub async fn list_builtin_plugins(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<crate::extensions::BuiltinPluginCatalogEntry>> {
    Ok(state.extensions.builtin_catalog())
}

/// Scan Chrome, Edge, Opera, Opera GX, Brave, Vivaldi, and Yandex for extensions
#[tauri::command]
pub async fn discover_external_extensions(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<crate::extensions::DiscoveredBrowserExtension>> {
    let mgr = Arc::clone(&state.extensions);
    tokio::task::spawn_blocking(move || mgr.discover_external_browser_extensions())
        .await
        .map_err(|e| e.to_string())
}

/// Install or enable a built-in Avello plugin
#[tauri::command]
pub async fn install_builtin_plugin(
    state: State<'_, AppState<tauri::Wry>>,
    plugin_id: String,
) -> CommandResult<crate::extensions::BrowserExtensionRecord> {
    state
        .extensions
        .install_builtin(&plugin_id)
        .await
        .map_err(|e| e.to_string())
}

/// Open native folder picker and install an unpacked Chrome/Edge extension
#[tauri::command]
pub async fn pick_and_install_extension_folder(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Option<crate::extensions::BrowserExtensionRecord>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = state.app_handle.dialog().file().blocking_pick_folder();
    let Some(fp) = picked else {
        return Ok(None);
    };
    let path = fp.into_path().map_err(|e| e.to_string())?;
    let rec = state
        .extensions
        .install_from_folder(&path, "unpacked")
        .await
        .map_err(|e| e.to_string())?;
    sync_extension_to_open_tabs(&state, &rec);
    Ok(Some(rec))
}

/// Install an unpacked Chromium/Edge extension from a known folder path
#[tauri::command]
pub async fn install_extension_folder(
    state: State<'_, AppState<tauri::Wry>>,
    path: String,
    source: Option<String>,
) -> CommandResult<crate::extensions::BrowserExtensionRecord> {
    let src = source.unwrap_or_else(|| "unpacked".to_string());
    let rec = state
        .extensions
        .install_from_folder(std::path::Path::new(&path), &src)
        .await
        .map_err(|e| e.to_string())?;
    sync_extension_to_open_tabs(&state, &rec);
    Ok(rec)
}

/// Install a Chromium extension from `.zip` or `.crx` archive bytes uploaded from UI
#[tauri::command]
pub async fn install_extension_archive_bytes(
    state: State<'_, AppState<tauri::Wry>>,
    filename: String,
    bytes: Vec<u8>,
) -> CommandResult<crate::extensions::BrowserExtensionRecord> {
    let ext_suffix = if filename.to_ascii_lowercase().ends_with(".crx") {
        "crx"
    } else {
        "zip"
    };
    let tmp = std::env::temp_dir().join(format!("avello-upload-{}.{}", uuid::Uuid::new_v4(), ext_suffix));
    tokio::fs::write(&tmp, &bytes).await.map_err(|e| e.to_string())?;
    let res = state.extensions.install_from_archive(&tmp).await;
    let _ = tokio::fs::remove_file(&tmp).await;
    let rec = res.map_err(|e| e.to_string())?;
    sync_extension_to_open_tabs(&state, &rec);
    Ok(rec)
}

/// Enable or disable an extension or plugin by ID
#[tauri::command]
pub async fn toggle_extension(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
    enabled: bool,
) -> CommandResult<Option<crate::extensions::BrowserExtensionRecord>> {
    let updated = state
        .extensions
        .toggle(&id, enabled)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(ref rec) = updated {
        if rec.kind == "chromium_extension" {
            for entry in state.tab_webviews.iter() {
                crate::webview2_native::toggle_webview_extension(
                    entry.value(),
                    rec.id.clone(),
                    rec.webview2_id.clone(),
                    rec.name.clone(),
                    rec.install_path.clone(),
                    enabled,
                    Arc::clone(&state.extensions),
                );
            }
        }
    }
    Ok(updated)
}

/// Uninstall an extension or plugin by ID
#[tauri::command]
pub async fn remove_extension(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<()> {
    let removed = state
        .extensions
        .remove(&id)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(rec) = removed {
        if rec.kind == "chromium_extension" {
            for entry in state.tab_webviews.iter() {
                crate::webview2_native::remove_webview_extension(
                    entry.value(),
                    rec.webview2_id.clone(),
                    rec.name.clone(),
                );
            }
        }
    }
    Ok(())
}

fn sync_extension_to_open_tabs(
    state: &AppState<tauri::Wry>,
    rec: &crate::extensions::BrowserExtensionRecord,
) {
    if rec.kind != "chromium_extension" {
        return;
    }
    for entry in state.tab_webviews.iter() {
        crate::webview2_native::toggle_webview_extension(
            entry.value(),
            rec.id.clone(),
            rec.webview2_id.clone(),
            rec.name.clone(),
            rec.install_path.clone(),
            rec.enabled,
            Arc::clone(&state.extensions),
        );
    }
}

// ============================================================================
// Cross-Browser Import, Export & Password Vault Commands
// ============================================================================

/// Auto-detect Chrome, Edge, Opera, Opera GX, Brave, Vivaldi, Yandex, and Firefox profiles on this PC
#[tauri::command]
pub async fn detect_installed_browsers(
) -> CommandResult<Vec<crate::browser_import::DetectedBrowserProfile>> {
    tokio::task::spawn_blocking(crate::browser_import::detect_installed_browsers)
        .await
        .map_err(|e| e.to_string())
}

/// Import bookmarks, history, passwords, and/or extensions from a detected browser profile
#[tauri::command]
pub async fn import_browser_data(
    state: State<'_, AppState<tauri::Wry>>,
    options: crate::browser_import::BrowserImportOptions,
) -> CommandResult<crate::browser_import::BrowserImportResult> {
    let vault = Arc::clone(&state.vault);
    let extensions = Arc::clone(&state.extensions);
    let res = crate::browser_import::import_from_browser_profile(options, vault, extensions)
        .await
        .map_err(|e| e.to_string())?;
    if res.extensions_imported > 0 {
        for entry in state.tab_webviews.iter() {
            crate::webview2_native::sync_webview_extensions(
                entry.value(),
                Arc::clone(&state.extensions),
            );
        }
    }
    Ok(res)
}

/// List all passwords stored in Avello's DPAPI-encrypted vault
#[tauri::command]
pub async fn list_saved_passwords(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<Vec<crate::vault::SavedPasswordEntry>> {
    Ok(state.vault.list())
}

/// Create or update a password entry in Avello's vault
#[tauri::command]
pub async fn save_password_entry(
    state: State<'_, AppState<tauri::Wry>>,
    entry: crate::vault::SavedPasswordEntry,
) -> CommandResult<crate::vault::SavedPasswordEntry> {
    state.vault.upsert(entry).await.map_err(|e| e.to_string())
}

/// Delete a password entry by ID
#[tauri::command]
pub async fn delete_password_entry(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
) -> CommandResult<bool> {
    state.vault.remove(&id).await.map_err(|e| e.to_string())
}

/// Clear all passwords in Avello's vault
#[tauri::command]
pub async fn clear_password_vault(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    state.vault.clear().await.map_err(|e| e.to_string())
}

/// Export all Avello passwords as standard Chrome/Edge/Opera/Firefox CSV text
#[tauri::command]
pub async fn export_passwords_csv(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<String> {
    Ok(state.vault.export_csv())
}

/// Import passwords from Chrome/Edge/Opera/Firefox CSV text
#[tauri::command]
pub async fn import_passwords_csv(
    state: State<'_, AppState<tauri::Wry>>,
    csv_text: String,
    source_browser: Option<String>,
) -> CommandResult<serde_json::Value> {
    let src = source_browser.unwrap_or_else(|| "csv".to_string());
    let (added, skipped) = state
        .vault
        .import_csv(&csv_text, &src)
        .await
        .map_err(|e| e.to_string())?;
    Ok(serde_json::json!({ "added": added, "skipped": skipped }))
}

/// Export bookmarks as a standard Netscape HTML bookmarks file
#[tauri::command]
pub async fn export_bookmarks_html_text(
    bookmarks: Vec<crate::browser_import::ImportedBookmark>,
) -> CommandResult<String> {
    Ok(crate::browser_import::export_bookmarks_html(&bookmarks))
}

/// Import bookmarks from a Netscape HTML bookmarks file
#[tauri::command]
pub async fn import_bookmarks_html_text(
    html: String,
) -> CommandResult<Vec<crate::browser_import::ImportedBookmark>> {
    Ok(crate::browser_import::parse_bookmarks_html(&html))
}

/// Export full Avello backup JSON (config, passwords, bookmarks, history, speed dial, workspaces, userscripts, extensions)
#[tauri::command]
pub async fn export_full_avello_backup(
    state: State<'_, AppState<tauri::Wry>>,
    bookmarks: serde_json::Value,
    history: serde_json::Value,
    speed_dial: serde_json::Value,
    workspaces: serde_json::Value,
) -> CommandResult<String> {
    let bundle = serde_json::json!({
        "format": "avello-backup-v1",
        "version": env!("CARGO_PKG_VERSION"),
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "config": state.config.read().clone(),
        "passwords": state.vault.list(),
        "bookmarks": bookmarks,
        "history": history,
        "speed_dial": speed_dial,
        "workspaces": workspaces,
        "userscripts": state.userscripts.list(),
        "extensions": state.extensions.list(),
    });
    serde_json::to_string_pretty(&bundle).map_err(|e| e.to_string())
}

/// Import full Avello backup JSON (restores config, passwords, userscripts, and returns UI state collections)
#[tauri::command]
pub async fn import_full_avello_backup(
    state: State<'_, AppState<tauri::Wry>>,
    json_text: String,
) -> CommandResult<serde_json::Value> {
    let val: serde_json::Value =
        serde_json::from_str(&json_text).map_err(|e| format!("Invalid backup JSON: {}", e))?;

    if let Some(cfg_val) = val.get("config") {
        if let Ok(cfg_str) = serde_json::to_string(cfg_val) {
            let new_cfg = {
                let mut cfg = state.config.write();
                let _ = cfg.import_json(&cfg_str);
                cfg.clone()
            };
            let _ = new_cfg.save().await;
        }
    }

    let mut passwords_added = 0usize;
    if let Some(pw_val) = val.get("passwords") {
        if let Ok(entries) = serde_json::from_value::<Vec<crate::vault::SavedPasswordEntry>>(pw_val.clone()) {
            let (added, _) = state.vault.merge_bulk(entries).await.map_err(|e| e.to_string())?;
            passwords_added = added;
        }
    }

    let mut userscripts_added = 0usize;
    if let Some(us_val) = val.get("userscripts") {
        if let Ok(scripts) = serde_json::from_value::<Vec<crate::userscripts::Userscript>>(us_val.clone()) {
            for sc in scripts {
                if state.userscripts.upsert(sc).await.is_ok() {
                    userscripts_added += 1;
                }
            }
        }
    }

    let mut extensions_added = 0usize;
    if let Some(ext_val) = val.get("extensions") {
        if let Ok(exts) = serde_json::from_value::<Vec<crate::extensions::BrowserExtensionRecord>>(ext_val.clone()) {
            for ext in exts {
                if ext.kind == "avello_plugin" {
                    if let Ok(rec) = state.extensions.install_builtin(&ext.id).await {
                        if !ext.enabled {
                            let _ = state.extensions.toggle(&rec.id, false).await;
                        }
                        extensions_added += 1;
                    }
                } else if let Some(cws_id) = ext.source.strip_prefix("cws:") {
                    if state.extensions.get(&ext.id).is_none() {
                        if let Ok(rec) = state.extensions.install_from_chrome_web_store(cws_id).await {
                            if !ext.enabled {
                                let _ = state.extensions.toggle(&rec.id, false).await;
                            }
                            extensions_added += 1;
                        }
                    }
                } else if !ext.install_path.is_empty() && std::path::Path::new(&ext.install_path).is_dir() && state.extensions.get(&ext.id).is_none() {
                    if let Ok(rec) = state.extensions.install_from_folder(std::path::Path::new(&ext.install_path), &ext.source).await {
                        sync_extension_to_open_tabs(&state, &rec);
                        extensions_added += 1;
                    }
                }
            }
        }
    }

    Ok(serde_json::json!({
        "passwords_added": passwords_added,
        "userscripts_added": userscripts_added,
        "extensions_added": extensions_added,
        "bookmarks": val.get("bookmarks").cloned().unwrap_or(serde_json::Value::Null),
        "history": val.get("history").cloned().unwrap_or(serde_json::Value::Null),
        "speed_dial": val.get("speed_dial").cloned().unwrap_or(serde_json::Value::Null),
        "workspaces": val.get("workspaces").cloned().unwrap_or(serde_json::Value::Null),
    }))
}

/// Return non-secret saved login summaries for a website URL so toolbar autofill picker can display accounts.
#[tauri::command]
pub async fn get_credentials_summary_for_url(
    state: State<'_, AppState<tauri::Wry>>,
    url: String,
) -> CommandResult<Vec<serde_json::Value>> {
    let entries = state.vault.credentials_for_url(&url);
    Ok(entries
        .into_iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "name": e.name,
                "username": e.username,
                "origin_url": e.origin_url,
            })
        })
        .collect())
}

/// Immediately autofill a saved vault credential onto the target tab page.
#[tauri::command]
pub async fn trigger_tab_autofill(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
    url: String,
    index: Option<usize>,
) -> CommandResult<usize> {
    let creds = state.vault.credentials_for_url(&url);
    if creds.is_empty() {
        return Ok(0);
    }
    let idx = index.unwrap_or(0).min(creds.len() - 1);
    let script = crate::vault::build_autofill_script(&creds, Some(idx))
        .ok_or_else(|| "Failed to build autofill script".to_string())?;
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.eval(&script).map_err(|e| e.to_string())?;
        return Ok(1);
    }
    Ok(0)
}

/// Search or browse Chrome Web Store directly using Avello's built-in SSR parser.
#[tauri::command]
pub async fn browse_chrome_web_store(
    state: State<'_, AppState<tauri::Wry>>,
    query: Option<String>,
    category: Option<String>,
) -> CommandResult<Vec<crate::extensions::ChromeStoreItem>> {
    state
        .extensions
        .browse_chrome_web_store(query.as_deref(), category.as_deref())
        .await
        .map_err(|e| e.to_string())
}

/// Download a `.crx` extension directly from Google Chrome Web Store and activate it in WebView2.
#[tauri::command]
pub async fn install_chrome_web_store_extension(
    state: State<'_, AppState<tauri::Wry>>,
    id_or_url: String,
) -> CommandResult<crate::extensions::BrowserExtensionRecord> {
    let rec = state
        .extensions
        .install_from_chrome_web_store(&id_or_url)
        .await
        .map_err(|e| e.to_string())?;
    sync_extension_to_open_tabs(&state, &rec);
    Ok(rec)
}

/// Resolve an installed Chromium extension's `chrome-extension://<id>/<page>` URL (popup or options).
#[tauri::command]
pub async fn get_extension_page_url(
    state: State<'_, AppState<tauri::Wry>>,
    id: String,
    kind: String,
) -> CommandResult<Option<String>> {
    let Some(ext) = state.extensions.get(&id) else {
        return Ok(None);
    };
    let page = if kind == "popup" {
        ext.popup_page.clone().or(ext.options_page.clone())
    } else {
        ext.options_page.clone().or(ext.popup_page.clone())
    };
    let Some(rel_page) = page else {
        return Ok(None);
    };
    let Some(wv2_id) = ext.webview2_id else {
        return Ok(None);
    };
    let clean = rel_page.trim_start_matches('/');
    Ok(Some(format!("chrome-extension://{}/{}", wv2_id, clean)))
}

/// Execute an installed `avello_plugin` immediately inside the active tab webview.
#[tauri::command]
pub async fn run_avello_plugin_on_tab(
    state: State<'_, AppState<tauri::Wry>>,
    extension_id: String,
    tab_id: String,
) -> CommandResult<bool> {
    let Some(script) = state.extensions.build_plugin_script_by_id(&extension_id) else {
        return Ok(false);
    };
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        wv.eval(&script).map_err(|e| e.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

/// Hide the main browser window cleanly into the Windows System Tray for instant reopen.
#[tauri::command]
pub async fn hide_to_background(
    state: State<'_, AppState<tauri::Wry>>,
) -> CommandResult<()> {
    if let Some(win) = state.app_handle.get_window("main") {
        let _ = win.hide();
        for entry in state.tab_webviews.iter() {
            let _ = entry.value().hide();
        }
        state.tab_view_cache.iter_mut().for_each(|mut c| {
            c.value_mut().visible = false;
        });
        let _ = crate::performance::trim_working_sets_silent(&state.app_handle);
    }
    Ok(())
}

/// Toggle launching Avello minimized in background tray at Windows startup.
#[tauri::command]
pub async fn set_windows_background_autostart(
    state: State<'_, AppState<tauri::Wry>>,
    enabled: bool,
) -> CommandResult<()> {
    crate::sync_windows_autostart(enabled).map_err(|e| e.to_string())?;
    let cfg = {
        let mut c = state.config.write();
        c.startup.launch_on_login = enabled;
        c.clone()
    };
    cfg.save().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Exit Avello completely (terminating background tray process too).
#[tauri::command]
pub async fn exit_avello_completely(
    app_handle: tauri::AppHandle<tauri::Wry>,
) -> CommandResult<()> {
    crate::request_full_exit(&app_handle);
    Ok(())
}

/// Register all commands with Tauri
pub fn register_commands(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.invoke_handler(tauri::generate_handler![
            crate::library::read_library,
            crate::library::write_library,
            crate::performance::resource_usage,
            crate::performance::memory_pressure,
            crate::performance::get_power_status,
            crate::performance::task_manager_snapshot,
            crate::performance::trim_browser_memory,
            crate::performance::kill_tab_process,
            crate::performance::suspend_tab_webview,
            crate::performance::resume_tab_webview,
            crate::performance::fetch_weather,
            prepare_tab_sleep,
            restore_scroll,
            get_config,
            update_config,
            update_config_batch,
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
            crate::webview2_native::tab_preview::capture_tab_thumbnail,
            crate::webview2_native::tab_preview::prepare_tab_preview,
            crate::webview2_native::tab_preview::display_tab_preview,
            crate::webview2_native::native_overlay::sync_overlay_surface,
            crate::webview2_native::native_overlay::send_overlay_event,
            crate::webview2_native::native_overlay::open_avello_peek,
            crate::webview2_native::native_overlay::control_avello_peek,
            crate::webview2_native::native_overlay::close_avello_peek,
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
            list_extensions,
            list_builtin_plugins,
            discover_external_extensions,
            install_builtin_plugin,
            pick_and_install_extension_folder,
            install_extension_folder,
            install_extension_archive_bytes,
            toggle_extension,
            remove_extension,
            detect_installed_browsers,
            import_browser_data,
            list_saved_passwords,
            save_password_entry,
            delete_password_entry,
            clear_password_vault,
            export_passwords_csv,
            import_passwords_csv,
            export_bookmarks_html_text,
            import_bookmarks_html_text,
            export_full_avello_backup,
            import_full_avello_backup,
            get_credentials_summary_for_url,
            trigger_tab_autofill,
            browse_chrome_web_store,
            install_chrome_web_store_extension,
            get_extension_page_url,
            run_avello_plugin_on_tab,
            hide_to_background,
            set_windows_background_autostart,
            exit_avello_completely,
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
