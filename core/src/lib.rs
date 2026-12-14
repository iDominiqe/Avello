//! Browser Core - Next-generation browser engine with privacy-first architecture
//!
//! This crate provides the core backend functionality for the browser including:
//! - Engine abstraction layer for WebView/CEF backends
//! - Configuration management with live reload
//! - Privacy guard and telemetry blocking
//! - Profile isolation and sandboxed command execution

#![warn(missing_docs, missing_debug_implementations, rust_2018_idioms)]
#![deny(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod adblock;
pub mod chromium_fallback;
pub mod config;
pub mod engine;
pub mod privacy;
pub mod profile;
pub mod commands;
pub mod sandbox;
pub mod updater;

/// Type alias for crate-level Result
pub type Result<T> = anyhow::Result<T>;

use std::sync::Arc;

use tauri::{Emitter, Manager, Runtime};
use tracing::{debug, error, info};

use chromium_fallback::EngineRuntimeStatus;
use config::{Config, PerformanceMode};
use engine::{BrowserEngine, wry::WryEngine};
use privacy::TelemetryGuard;
use profile::ProfileManager;

/// Cached child webview geometry and visibility to avoid redundant Win32 compositor updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabViewCache {
    /// Cached horizontal position in logical pixels.
    pub x: i32,
    /// Cached vertical position in logical pixels.
    pub y: i32,
    /// Cached width in logical pixels.
    pub width: i32,
    /// Cached height in logical pixels.
    pub height: i32,
    /// Whether the child webview is currently shown.
    pub visible: bool,
    /// Cached zoom factor in thousandths (e.g., 1000 = 1.0x).
    pub zoom_milli: i32,
}

/// Main application state shared across all components
pub struct AppState<R: Runtime> {
    /// Configuration manager with live reload
    pub config: Arc<parking_lot::RwLock<Config>>,
    /// Browser engine abstraction
    pub engine: Arc<dyn BrowserEngine<R>>,
    /// Privacy/telemetry guard
    pub telemetry: Arc<TelemetryGuard>,
    /// Profile manager for isolated storage
    pub profiles: Arc<ProfileManager>,
    /// Built-in AdBlocker engine
    pub adblock: Arc<adblock::AdBlocker>,
    /// GitHub Releases auto-updater
    pub updater: Arc<updater::UpdateManager<R>>,
    /// Native child webviews keyed by tab ID
    pub tab_webviews: Arc<dashmap::DashMap<String, tauri::Webview<R>>>,
    /// Last applied child webview geometry keyed by tab ID
    pub tab_view_cache: Arc<dashmap::DashMap<String, TabViewCache>>,
    /// Muted state keyed by tab ID
    pub muted_tabs: Arc<dashmap::DashMap<String, bool>>,
    /// Detected Chromium / WebView2 runtime status
    pub engine_status: EngineRuntimeStatus,
    /// Tauri app handle for emitting events
    pub app_handle: tauri::AppHandle<R>,
}

impl<R: Runtime> Clone for AppState<R> {
    fn clone(&self) -> Self {
        Self {
            config: Arc::clone(&self.config),
            engine: Arc::clone(&self.engine),
            telemetry: Arc::clone(&self.telemetry),
            profiles: Arc::clone(&self.profiles),
            adblock: Arc::clone(&self.adblock),
            updater: Arc::clone(&self.updater),
            tab_webviews: Arc::clone(&self.tab_webviews),
            tab_view_cache: Arc::clone(&self.tab_view_cache),
            muted_tabs: Arc::clone(&self.muted_tabs),
            engine_status: self.engine_status.clone(),
            app_handle: self.app_handle.clone(),
        }
    }
}

impl<R: Runtime> AppState<R> {
    /// Create new application state with all subsystems initialized
    pub async fn new(
        app_handle: tauri::AppHandle<R>,
        mut engine_status: EngineRuntimeStatus,
    ) -> anyhow::Result<Self> {
        let config = Config::load(&app_handle).await?;
        let telemetry = Arc::new(TelemetryGuard::new(config.telemetry_enabled()));
        let profiles = ProfileManager::new(&config).await?;
        let adblock = Arc::new(adblock::AdBlocker::new(
            config.privacy.adblock_enabled,
            &config.privacy.adblock_whitelist,
        ));
        let updater = Arc::new(updater::UpdateManager::new(
            app_handle.clone(),
            updater::GITHUB_REPO,
        )?);

        engine_status.performance_mode = config.advanced.performance_mode;
        engine_status.browser_args = config
            .advanced
            .performance_mode
            .browser_args_tuned(
                config.advanced.hardware_acceleration,
                config.advanced.memory_limit_mb,
                config.advanced.raster_threads,
                config.advanced.smooth_scrolling,
            );

        // Initialize engine based on config
        let engine: Arc<dyn BrowserEngine<R>> = if cfg!(feature = "cef") {
            #[cfg(feature = "cef")]
            {
                Arc::new(engine::cef::CefEngine::new(&app_handle).await?)
            }
            #[cfg(not(feature = "cef"))]
            {
                unreachable!("CEF feature not enabled")
            }
        } else {
            Arc::new(WryEngine::new(&app_handle).await?)
        };

        info!("Browser core initialized with engine: {}", engine.name());

        Ok(Self {
            config: Arc::new(parking_lot::RwLock::new((*config).clone())),
            engine,
            telemetry,
            profiles,
            adblock,
            updater,
            tab_webviews: Arc::new(dashmap::DashMap::new()),
            tab_view_cache: Arc::new(dashmap::DashMap::new()),
            muted_tabs: Arc::new(dashmap::DashMap::new()),
            engine_status,
            app_handle,
        })
    }

    /// Get the active profile
    pub fn active_profile(&self) -> anyhow::Result<Arc<profile::Profile>> {
        self.profiles.get_active()
    }

    /// Shutdown all subsystems gracefully
    pub async fn shutdown(&self) -> anyhow::Result<()> {
        info!("Shutting down browser core...");
        for entry in self.tab_webviews.iter() {
            let _ = entry.value().close();
        }
        self.tab_webviews.clear();
        self.tab_view_cache.clear();
        self.engine.shutdown().await?;
        let cfg = self.config.read().clone();
        cfg.save().await?;
        self.profiles.save_all().await?;
        Ok(())
    }
}

/// Initialize tracing subscriber with appropriate formatting
pub fn init_tracing() {
    use tracing_subscriber::{fmt, EnvFilter};

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,browser_core=debug,tauri=warn"));

    let _ = fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .try_init();
}

/// Read saved performance tuning flags before Tauri boots WebView2
fn read_preboot_perf_flags() -> (PerformanceMode, bool, u32, u32, bool) {
    if let Some(dirs) = directories::ProjectDirs::from("dev", "browser", "browser") {
        let config_path = dirs.config_dir().join("config.toml");
        if let Ok(raw) = std::fs::read_to_string(config_path) {
            if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                let adv = val.get("advanced");
                let perf = adv
                    .and_then(|a| a.get("performance_mode"))
                    .and_then(|v| v.as_str())
                    .and_then(|s| match s {
                        "eco" => Some(PerformanceMode::Eco),
                        "maximum" => Some(PerformanceMode::Maximum),
                        "optimal" => Some(PerformanceMode::Optimal),
                        _ => None,
                    })
                    .unwrap_or_default();
                let hw = adv
                    .and_then(|a| a.get("hardware_acceleration"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let mem_mb = adv
                    .and_then(|a| a.get("memory_limit_mb"))
                    .and_then(|v| v.as_integer())
                    .map(|n| n.clamp(0, 16384) as u32)
                    .unwrap_or(4096);
                let raster_threads = adv
                    .and_then(|a| a.get("raster_threads"))
                    .and_then(|v| v.as_integer())
                    .map(|n| n.clamp(1, 16) as u32)
                    .unwrap_or(4);
                let smooth = adv
                    .and_then(|a| a.get("smooth_scrolling"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                return (perf, hw, mem_mb, raster_threads, smooth);
            }
        }
    }
    (PerformanceMode::Optimal, true, 4096, 4, true)
}

/// Run the Tauri browser application with the given context
pub fn run(context: tauri::Context<tauri::Wry>) -> tauri::Result<()> {
    init_tracing();
    info!("Starting Avello Browser v{}", env!("CARGO_PKG_VERSION"));

    let (perf_mode, hw_accel, mem_mb, raster_threads, smooth_scrolling) = read_preboot_perf_flags();
    let engine_status = chromium_fallback::detect_and_prepare_chromium_tuned(
        perf_mode,
        hw_accel,
        mem_mb,
        raster_threads,
        smooth_scrolling,
    );
    if !engine_status.webview2_installed && !engine_status.using_bundled_runtime {
        if chromium_fallback::launch_fallback_if_no_webview(&engine_status) {
            return Ok(());
        }
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_window("main") {
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED
                        | tauri_plugin_window_state::StateFlags::FULLSCREEN,
                )
                .build(),
        );

    commands::register_commands(builder)
        .setup(move |app| {
            let app_handle = app.handle().clone();

            let browser_args_for_ui = match tauri::async_runtime::block_on(initialize_core(
                app_handle.clone(),
                engine_status,
            )) {
                Ok(state) => {
                    let args = state.engine_status.browser_args.clone();
                    app.manage(state);
                    info!("Browser core initialized successfully");
                    args
                }
                Err(e) => {
                    error!("Failed to initialize browser core: {}", e);
                    return Err(e.into());
                }
            };

            let mut win_builder = tauri::window::WindowBuilder::new(&app_handle, "main")
                .title("Avello")
                .inner_size(1200.0, 800.0)
                .min_inner_size(800.0, 600.0)
                .background_color(tauri::window::Color(9, 13, 22, 255))
                .decorations(false)
                .visible(true)
                .resizable(true);
            if let Some(icon) = app_handle.default_window_icon().cloned() {
                win_builder = win_builder.icon(icon)?;
            }
            let main_window = win_builder.build()?;

            // Guarantee no native OS titlebar duplicates custom window controls
            let _ = main_window.set_decorations(false);

            let actual_size = main_window
                .inner_size()
                .unwrap_or(tauri::PhysicalSize::new(1200, 800));

            let _ui_webview = main_window.add_child(
                tauri::webview::WebviewBuilder::new("ui", tauri::WebviewUrl::App("index.html".into()))
                    .disable_drag_drop_handler()
                    .additional_browser_args(&browser_args_for_ui)
                    .background_color(tauri::window::Color(9, 13, 22, 255)),
                tauri::PhysicalPosition::new(0, 0),
                actual_size,
            )?;

            setup_window_handlers(&main_window, app_handle.clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            handle_window_event(window, event);
        })
        .run(context)
}

/// Initialize all core subsystems
async fn initialize_core<R: Runtime>(
    app_handle: tauri::AppHandle<R>,
    engine_status: EngineRuntimeStatus,
) -> Result<AppState<R>> {
    let state = AppState::new(app_handle, engine_status).await?;
    start_background_tasks(state.clone()).await;
    Ok(state)
}

/// Start background tasks
async fn start_background_tasks<R: Runtime>(state: AppState<R>) {
    let state_clone = state.clone();

    let mut config_rx = state.config.read().subscribe();
    tokio::spawn(async move {
        while let Ok(change) = config_rx.recv().await {
            debug!("Config changed: {} = {:?}", change.key, change.new_value);
            let _ = state_clone.app_handle.emit("config-changed", serde_json::json!({
                "key": change.key,
                "value": change.new_value,
            }));
        }
    });

    // Start automatic GitHub Releases update checker
    Arc::clone(&state.updater).start_auto_check(Arc::clone(&state.config));

    let state_clone = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            interval.tick().await;
            let profiles = state_clone.profiles.list_profiles();
            for profile in profiles {
                if profile.incognito {
                    let in_use = state_clone.engine.windows()
                        .iter()
                        .any(|w| w.profile_id() == profile.id);
                    if !in_use {
                        let _ = state_clone.profiles.delete_profile(&profile.id).await;
                    }
                }
            }
        }
    });
}

/// Set up window event handlers
fn setup_window_handlers<R: Runtime>(window: &tauri::Window<R>, app_handle: tauri::AppHandle<R>) {
    let window_clone = window.clone();
    window.on_window_event(move |event| {
        match event {
            tauri::WindowEvent::Focused(focused) => {
                let _ = window_clone.emit("window-focus-changed", focused);
            }
            tauri::WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    if let Some(ui_wv) = app_handle.get_webview("ui") {
                        let _ = ui_wv.set_size(*new_size);
                    }
                }
                let _ = window_clone.emit(
                    "window-resized",
                    serde_json::json!({
                        "width": new_size.width,
                        "height": new_size.height,
                    }),
                );
                let _ = window_clone.emit(
                    "window-maximized-changed",
                    window_clone.is_maximized().unwrap_or(false),
                );
            }
            tauri::WindowEvent::ScaleFactorChanged { new_inner_size, .. } => {
                if new_inner_size.width > 0 && new_inner_size.height > 0 {
                    if let Some(ui_wv) = app_handle.get_webview("ui") {
                        let _ = ui_wv.set_position(tauri::PhysicalPosition::new(0, 0));
                        let _ = ui_wv.set_size(*new_inner_size);
                    }
                }
                let _ = window_clone.emit(
                    "window-resized",
                    serde_json::json!({
                        "width": new_inner_size.width,
                        "height": new_inner_size.height,
                    }),
                );
            }
            _ => {}
        }
    });
}

/// Handle window events
fn handle_window_event<R: Runtime>(_window: &tauri::Window<R>, _event: &tauri::WindowEvent) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_state_creation() {
        // Basic compile test
        assert!(true);
    }
}