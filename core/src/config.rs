//! Configuration Management
//!
//! Handles loading, saving, watching, and validation of browser configuration
//! from `config.toml` with support for live updates and schema migration.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{Context, Result};
use config::{Config as ConfigBuilder, ConfigError, Environment, File, FileFormat};
use directories::ProjectDirs;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::RwLock as ParkingRwLock;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime};
use tokio::sync::broadcast;
use tracing::{debug, error, info, warn};

use crate::Result as CrateResult;

pub(crate) static TEST_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Canonical `ProjectDirs` for Avello Browser (`config`, `data`, `cache`).
pub fn avello_project_dirs() -> CrateResult<ProjectDirs> {
    if let Some(dir) = TEST_ROOT.get() {
        return ProjectDirs::from_path(dir.clone()).context("Cannot create isolated test profile");
    }
    ProjectDirs::from("dev", "avello", "Avello")
        .context("Failed to resolve Avello project directories")
}

/// Resolve the canonical Avello configuration directory (migrating legacy config if present).
pub fn resolve_config_dir_sync() -> CrateResult<PathBuf> {
    let dirs = avello_project_dirs()?;
    let config_dir = dirs.config_dir().to_path_buf();
    std::fs::create_dir_all(&config_dir)?;

    let target_file = config_dir.join("config.toml");
    if TEST_ROOT.get().is_none() && !target_file.exists() {
        // Migrate from legacy `dev.browser.browser` directories if they exist.
        if let Some(legacy_dirs) = ProjectDirs::from("dev", "browser", "browser") {
            let legacy_file = legacy_dirs.config_dir().join("config.toml");
            if legacy_file.is_file() {
                let _ = std::fs::copy(&legacy_file, &target_file);
            }
        }
        if !target_file.exists() {
            if let Some(base_dirs) = directories::BaseDirs::new() {
                let tauri_legacy = base_dirs.config_dir().join("dev.browser.browser").join("config.toml");
                if tauri_legacy.is_file() {
                    let _ = std::fs::copy(&tauri_legacy, &target_file);
                }
            }
        }
    }

    Ok(config_dir)
}

/// Main configuration structure
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Config {
    /// Layout configuration
    #[serde(default)]
    pub layout: LayoutConfig,

    /// Theme configuration
    #[serde(default)]
    pub theme: ThemeConfig,

    /// Profile configuration
    #[serde(default)]
    pub profile: ProfileConfig,

    /// Privacy/telemetry configuration
    #[serde(default)]
    pub privacy: PrivacyConfig,

    /// Startup configuration
    #[serde(default)]
    pub startup: StartupConfig,

    /// Advanced configuration
    #[serde(default)]
    pub advanced: AdvancedConfig,

    /// Internal: config file path
    #[serde(skip)]
    config_path: Option<PathBuf>,

    /// Internal: change sender for live reload
    #[serde(skip)]
    change_tx: Option<broadcast::Sender<ConfigChange>>,

    /// Internal: file watcher
    #[serde(skip)]
    watcher: Option<RecommendedWatcher>,
}

impl Clone for Config {
    fn clone(&self) -> Self {
        Self {
            layout: self.layout.clone(),
            theme: self.theme.clone(),
            profile: self.profile.clone(),
            privacy: self.privacy.clone(),
            startup: self.startup.clone(),
            advanced: self.advanced.clone(),
            config_path: self.config_path.clone(),
            change_tx: self.change_tx.clone(),
            watcher: None,
        }
    }
}

/// Configuration change event
#[derive(Debug, Clone)]
pub struct ConfigChange {
    pub key: String,
    pub old_value: serde_json::Value,
    pub new_value: serde_json::Value,
}

/// Placement of the navigation dock.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DockPosition {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
    Hidden,
}

/// Layout configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct LayoutConfig {
    /// Tab position: "top", "left", "compact"
    #[serde(default = "default_tab_position")]
    pub tab_position: TabPosition,

    /// Show bookmarks bar
    #[serde(default = "default_true")]
    pub show_bookmarks_bar: bool,

    /// Zen mode (minimal UI)
    #[serde(default)]
    pub zen_mode: bool,

    /// Toolbar items order and visibility
    #[serde(default = "default_toolbar_items")]
    pub toolbar_items: Vec<String>,

    /// Visible Vision navigation actions in display order.
    #[serde(default = "default_dock_items")]
    pub dock_items: Vec<String>,

    /// Navigation dock location in Vision mode
    #[serde(default)]
    pub dock_position: DockPosition,

    /// Sidebar width (for vertical tabs)
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u32,

    /// Tab bar height
    #[serde(default = "default_tab_bar_height")]
    pub tab_bar_height: u32,

    /// Window control position
    #[serde(default = "default_window_controls")]
    pub window_controls: WindowControlsPosition,

    /// Render the sidebar as a floating overlay without resizing active web pages
    #[serde(default = "default_true")]
    pub sidebar_overlay: bool,
}

fn default_tab_position() -> TabPosition {
    TabPosition::Vision
}

fn default_true() -> bool {
    true
}

fn default_dock_items() -> Vec<String> {
    ["home", "tabs", "bookmarks", "history", "adblock", "style", "extensions", "split", "search"]
        .into_iter().map(String::from).collect()
}

fn default_toolbar_items() -> Vec<String> {
    vec![
        "back".to_string(),
        "forward".to_string(),
        "reload".to_string(),
        "home".to_string(),
        "url".to_string(),
        "extensions".to_string(),
        "menu".to_string(),
    ]
}

fn default_sidebar_width() -> u32 {
    280
}

fn default_tab_bar_height() -> u32 {
    36
}

fn default_window_controls() -> WindowControlsPosition {
    WindowControlsPosition::Right
}

/// Tab position enum
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabPosition {
    /// Traditional top tab strip
    Top,
    /// Vertical sidebar tab strip
    Left,
    /// Compact top tab strip
    Compact,
    /// Minimalist Vision Pro floating pill dock & top capsule
    Vision,
}

impl Default for TabPosition {
    fn default() -> Self {
        TabPosition::Vision
    }
}

/// Window controls position
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowControlsPosition {
    Left,
    Right,
}

impl Default for WindowControlsPosition {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        return WindowControlsPosition::Left;
        #[cfg(not(target_os = "macos"))]
        return WindowControlsPosition::Right;
    }
}

/// Theme configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ThemeConfig {
    /// Theme mode: "light", "dark", "amoled", "translucent", "system"
    #[serde(default = "default_theme_mode")]
    pub mode: ThemeMode,

    /// Accent color (hex)
    #[serde(default = "default_accent")]
    pub accent_hex: String,

    /// Border radius in pixels
    #[serde(default = "default_border_radius")]
    pub border_radius_px: u32,

    /// UI scale factor
    #[serde(default = "default_ui_scale")]
    pub ui_scale: f32,

    /// Font family
    #[serde(default = "default_font_family")]
    pub font_family: String,

    /// Font size base
    #[serde(default = "default_font_size")]
    pub font_size_base: u32,

    /// Custom CSS variables
    #[serde(default)]
    pub custom_css: HashMap<String, String>,

    /// Enable animations
    #[serde(default = "default_true")]
    pub animations: bool,

    /// Reduced motion
    #[serde(default)]
    pub reduced_motion: bool,

    /// Optional custom theme palette
    #[serde(default)]
    pub custom_theme: Option<CustomTheme>,

    /// Background wallpaper image URL or data URI
    #[serde(default)]
    pub background_image: Option<String>,

    /// Background image opacity (0.0 - 1.0)
    #[serde(default = "default_bg_opacity")]
    pub background_opacity: f64,

    /// Background blur radius in pixels
    #[serde(default)]
    pub background_blur: u32,

    /// Enable frosted glassmorphism transparency
    #[serde(default = "default_true")]
    pub glass_enabled: bool,

    /// Glass material preset: "frosted" | "clear" | "blur"
    #[serde(default = "default_glass_style")]
    pub glass_style: String,

    /// Frosted glass opacity (0.4 - 0.96)
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f64,

    /// Frosted glass backdrop blur in pixels (0 - 32)
    #[serde(default = "default_glass_blur")]
    pub glass_blur: u32,

    /// Enable ambient accent glow effects
    #[serde(default = "default_true")]
    pub glow_enabled: bool,

    /// Accent glow intensity (0.0 - 1.0)
    #[serde(default = "default_glow_intensity")]
    pub glow_intensity: f64,

    /// Page loading animation style ("progress" | "zoom" | "shimmer" | "orbit" | "bars" | "minimal")
    #[serde(default = "default_loading_style")]
    pub loading_style: String,

    /// Enable smooth page entrance transition when web pages load
    #[serde(default)]
    pub page_transition_zoom: bool,

    /// UI spacing density ("relaxed" | "standard" | "tight")
    #[serde(default = "default_density")]
    pub density: String,

    /// Stronger accessible accent focus rings across layers and controls
    #[serde(default)]
    pub bold_focus_rings: bool,

    /// Compact icon-only sidebar layout where applicable
    #[serde(default)]
    pub compact_sidebar_icons: bool,

    /// Subtle architectural grid lines on spatial surfaces
    #[serde(default = "default_true")]
    pub show_grid_lines: bool,
}

/// Custom user theme palette
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub accent_hex: String,
    pub bg_primary: String,
    pub bg_secondary: String,
    pub bg_tertiary: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub border_color: String,
    #[serde(default)]
    pub background_image: Option<String>,
    #[serde(default = "default_bg_opacity")]
    pub background_opacity: f64,
    #[serde(default)]
    pub background_blur: u32,
}

fn default_bg_opacity() -> f64 {
    0.68
}

fn default_glass_opacity() -> f64 {
    0.62
}

fn default_glass_style() -> String {
    "frosted".to_string()
}

fn default_glass_blur() -> u32 {
    24
}

fn default_glow_intensity() -> f64 {
    0.78
}

fn default_loading_style() -> String {
    "progress".to_string()
}

fn default_density() -> String {
    "standard".to_string()
}

fn default_theme_mode() -> ThemeMode {
    ThemeMode::Custom
}

fn default_accent() -> String {
    "#a855f7".to_string()
}

fn default_vision_wallpaper() -> String {
    "data:image/svg+xml;utf8,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20viewBox%3D%220%200%201440%20900%22%3E%3Cdefs%3E%3CradialGradient%20id%3D%22s1%22%20cx%3D%2222%25%22%20cy%3D%2224%25%22%20r%3D%2252%25%22%3E%3Cstop%20offset%3D%220%25%22%20stop-color%3D%22%238b5cf6%22%20stop-opacity%3D%220.72%22%2F%3E%3Cstop%20offset%3D%2255%25%22%20stop-color%3D%22%233b82f6%22%20stop-opacity%3D%220.22%22%2F%3E%3Cstop%20offset%3D%22100%25%22%20stop-color%3D%22%2307090f%22%20stop-opacity%3D%220%22%2F%3E%3C%2FradialGradient%3E%3CradialGradient%20id%3D%22s2%22%20cx%3D%2278%25%22%20cy%3D%2274%25%22%20r%3D%2254%25%22%3E%3Cstop%20offset%3D%220%25%22%20stop-color%3D%22%23ec4899%22%20stop-opacity%3D%220.58%22%2F%3E%3Cstop%20offset%3D%2252%25%22%20stop-color%3D%22%236366f1%22%20stop-opacity%3D%220.24%22%2F%3E%3Cstop%20offset%3D%22100%25%22%20stop-color%3D%22%2307090f%22%20stop-opacity%3D%220%22%2F%3E%3C%2FradialGradient%3E%3CradialGradient%20id%3D%22s3%22%20cx%3D%2256%25%22%20cy%3D%2232%25%22%20r%3D%2245%25%22%3E%3Cstop%20offset%3D%220%25%22%20stop-color%3D%22%2338bdf8%22%20stop-opacity%3D%220.34%22%2F%3E%3Cstop%20offset%3D%22100%25%22%20stop-color%3D%22%2307090f%22%20stop-opacity%3D%220%22%2F%3E%3C%2FradialGradient%3E%3C%2Fdefs%3E%3Crect%20width%3D%221440%22%20height%3D%22900%22%20fill%3D%22%2307090f%22%2F%3E%3Crect%20width%3D%221440%22%20height%3D%22900%22%20fill%3D%22url(%23s1)%22%2F%3E%3Crect%20width%3D%221440%22%20height%3D%22900%22%20fill%3D%22url(%23s2)%22%2F%3E%3Crect%20width%3D%221440%22%20height%3D%22900%22%20fill%3D%22url(%23s3)%22%2F%3E%3C%2Fsvg%3E".to_string()
}

fn default_vision_custom_theme() -> CustomTheme {
    CustomTheme {
        id: "vision-pro-spatial".to_string(),
        name: "Vision Pro Spatial".to_string(),
        accent_hex: "#a855f7".to_string(),
        bg_primary: "#090b12".to_string(),
        bg_secondary: "#121521".to_string(),
        bg_tertiary: "#1c2033".to_string(),
        text_primary: "#f8fafc".to_string(),
        text_secondary: "#e2e8f0".to_string(),
        text_muted: "#94a3b8".to_string(),
        border_color: "#313752".to_string(),
        background_image: None,
        background_opacity: 0.68,
        background_blur: 10,
    }
}

fn default_border_radius() -> u32 {
    12
}

fn default_ui_scale() -> f32 {
    1.0
}

fn default_font_family() -> String {
    "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif".to_string()
}

fn default_font_size() -> u32 {
    14
}

/// Theme mode enum
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
    Amoled,
    Translucent,
    System,
    Custom,
}

impl Default for ThemeMode {
    fn default() -> Self {
        ThemeMode::Custom
    }
}

impl ThemeMode {
    /// Get effective theme mode (resolves "system")
    pub fn effective(&self) -> ThemeMode {
        match self {
            ThemeMode::System => {
                // Would check system theme in practice
                ThemeMode::Dark
            }
            mode => *mode,
        }
    }

    /// Get data-theme attribute value
    pub fn data_attr(&self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
            ThemeMode::Amoled => "amoled",
            ThemeMode::Translucent => "translucent",
            ThemeMode::System => "system",
            ThemeMode::Custom => "custom",
        }
    }
}

/// Profile configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProfileConfig {
    /// Active profile ID
    #[serde(default = "default_profile_id")]
    pub active_profile: String,

    /// Isolate storage per profile
    #[serde(default = "default_true")]
    pub isolated_storage: bool,

    /// Profile directory name
    #[serde(default = "default_profile_dir")]
    pub profile_dir: String,

    /// Auto-create default profile
    #[serde(default = "default_true")]
    pub auto_create: bool,
}

fn default_profile_id() -> String {
    "default".to_string()
}

fn default_profile_dir() -> String {
    "profiles".to_string()
}

/// Privacy configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PrivacyConfig {
    /// Enable telemetry (opt-in only)
    #[serde(default)]
    pub telemetry_enabled: bool,

    /// Enable crash reporting
    #[serde(default)]
    pub crash_reports_enabled: bool,

    /// Send usage statistics
    #[serde(default)]
    pub usage_stats_enabled: bool,

    /// Block third-party cookies
    #[serde(default = "default_true")]
    pub block_third_party_cookies: bool,

    /// Block trackers
    #[serde(default = "default_true")]
    pub block_trackers: bool,

    /// Block fingerprinting
    #[serde(default = "default_true")]
    pub block_fingerprinting: bool,

    /// HTTPS only mode
    #[serde(default)]
    pub https_only: bool,

    /// DNS over HTTPS
    #[serde(default)]
    pub doh_enabled: bool,

    /// DOH provider
    #[serde(default = "default_doh_provider")]
    pub doh_provider: String,

    /// Clear data on exit
    #[serde(default)]
    pub clear_on_exit: bool,

    /// Data types to clear on exit
    #[serde(default)]
    pub clear_on_exit_types: Vec<String>,

    /// Built-in AdBlocker enabled
    #[serde(default = "default_true")]
    pub adblock_enabled: bool,

    /// Domains whitelisted from ad blocking
    #[serde(default)]
    pub adblock_whitelist: Vec<String>,

    /// Custom EasyList / Adblock Plus rules
    #[serde(default)]
    pub adblock_custom_rules: Vec<String>,

    /// Website password autofill from DPAPI vault
    #[serde(default = "default_true")]
    pub autofill_passwords: bool,
}

fn default_doh_provider() -> String {
    "https://cloudflare-dns.com/dns-query".to_string()
}

/// Startup configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct StartupConfig {
    /// Startup behavior: "homepage", "restore", "tabs", "blank"
    #[serde(default = "default_startup_behavior")]
    pub behavior: StartupBehavior,

    /// Homepage URL
    #[serde(default = "default_homepage")]
    pub homepage: String,

    /// URLs to open on startup (when behavior is "tabs")
    #[serde(default)]
    pub startup_tabs: Vec<String>,

    /// Open devtools on startup
    #[serde(default)]
    pub devtools: bool,

    /// Start maximized
    #[serde(default)]
    pub maximized: bool,

    /// Start fullscreen
    #[serde(default)]
    pub fullscreen: bool,

    /// Keep lightweight background tray process alive for instant startup
    #[serde(default = "default_true")]
    pub background_mode: bool,

    /// Auto-start minimized in background tray at Windows login
    #[serde(default)]
    pub launch_on_login: bool,
}

fn default_startup_behavior() -> StartupBehavior {
    StartupBehavior::Restore
}

fn default_homepage() -> String {
    "https://start.duckduckgo.com".to_string()
}

/// Startup behavior enum
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartupBehavior {
    Homepage,
    Restore,
    Tabs,
    Blank,
}

impl Default for StartupBehavior {
    fn default() -> Self {
        StartupBehavior::Restore
    }
}

/// Advanced configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct AdvancedConfig {
    /// Hardware acceleration
    #[serde(default = "default_true")]
    pub hardware_acceleration: bool,

    /// Enable WebRTC
    #[serde(default = "default_true")]
    pub webrtc_enabled: bool,

    /// WebRTC IP handling policy
    #[serde(default = "default_webrtc_policy")]
    pub webrtc_ip_policy: WebRtcIpPolicy,

    /// Enable JavaScript
    #[serde(default = "default_true")]
    pub javascript_enabled: bool,

    /// Enable WebAssembly
    #[serde(default = "default_true")]
    pub wasm_enabled: bool,

    /// Default zoom level
    #[serde(default = "default_zoom")]
    pub default_zoom: f32,

    /// Minimum font size
    #[serde(default = "default_min_font_size")]
    pub min_font_size: u32,

    /// Custom user agent
    #[serde(default)]
    pub custom_user_agent: String,

    /// Proxy configuration
    #[serde(default)]
    pub proxy: ProxyConfig,

    /// Experimental features
    #[serde(default)]
    pub experimental: HashMap<String, bool>,

    /// Default search engine
    #[serde(default = "default_search_engine")]
    pub search_engine: String,

    /// Performance profile: "eco", "optimal", "maximum"
    #[serde(default)]
    pub performance_mode: PerformanceMode,

    /// Automatically sleep inactive background tabs to save RAM
    #[serde(default = "default_true")]
    pub tab_sleeping_enabled: bool,

    /// Minutes of inactivity before sleeping a background tab
    #[serde(default = "default_sleep_timeout")]
    pub tab_sleep_timeout_mins: u32,

    /// Maximum number of active tab webviews kept in memory
    #[serde(default = "default_max_active_webviews")]
    pub max_active_webviews: u32,

    /// V8 JS heap ceiling per renderer in MB (0 = Chromium Auto)
    #[serde(default = "default_memory_limit_mb")]
    pub memory_limit_mb: u32,

    /// GPU/CPU rasterizer thread count (2, 4, or 8)
    #[serde(default = "default_raster_threads")]
    pub raster_threads: u32,

    /// Enable Chromium hardware smooth scrolling
    #[serde(default = "default_true")]
    pub smooth_scrolling: bool,

    /// Automatically check GitHub Releases for Avello updates
    #[serde(default = "default_true")]
    pub auto_update: bool,

    /// Optimize hardware video decoding (Zero-Copy / DirectComposition overlays)
    #[serde(default = "default_true")]
    pub hardware_video_decode: bool,

    /// Dynamically disable non-essential UI animations under high CPU/RAM pressure
    #[serde(default = "default_true")]
    pub adaptive_animations: bool,

    /// Automatically engage low-power mode when laptop battery drops below threshold
    #[serde(default = "default_true")]
    pub battery_saver_auto: bool,

    /// Battery percentage threshold to enable auto battery saver (5..=90)
    #[serde(default = "default_battery_threshold")]
    pub battery_saver_threshold: u32,

    /// Automatically boost resources (suspend idle tabs, pause FX) when fullscreen games launch
    #[serde(default = "default_true")]
    pub game_boost_auto: bool,

    /// Active UI language ("ru" or "en")
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_battery_threshold() -> u32 {
    25
}

fn default_language() -> String {
    "ru".to_string()
}

/// Performance profile mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PerformanceMode {
    /// Reduced visual effects and aggressive background tab sleeping
    Eco,
    /// Balanced GPU acceleration and tab sleeping (recommended)
    Optimal,
    /// Maximum Chromium GPU/zero-copy flags, no tab sleeping
    Maximum,
}

impl Default for PerformanceMode {
    fn default() -> Self {
        PerformanceMode::Optimal
    }
}

impl PerformanceMode {
    /// Return Chromium / WebView2 browser CLI flags for this performance profile
    pub fn browser_args(&self, hardware_accel: bool) -> String {
        self.browser_args_tuned_with_video(hardware_accel, 4096, 4, true, true)
    }

    /// Return tuned Chromium / WebView2 browser CLI flags with custom RAM limit, raster threads, and smooth scroll
    pub fn browser_args_tuned(
        &self,
        hardware_accel: bool,
        memory_limit_mb: u32,
        raster_threads: u32,
        smooth_scrolling: bool,
    ) -> String {
        self.browser_args_tuned_with_video(
            hardware_accel,
            memory_limit_mb,
            raster_threads,
            smooth_scrolling,
            true,
        )
    }

    /// Return tuned Chromium / WebView2 browser CLI flags including hardware video optimization.
    pub fn browser_args_tuned_with_video(
        &self,
        hardware_accel: bool,
        memory_limit_mb: u32,
        raster_threads: u32,
        smooth_scrolling: bool,
        hardware_video_decode: bool,
    ) -> String {
        if !hardware_accel {
            return "--disable-gpu --disable-gpu-compositing --disable-accelerated-video-decode"
                .to_string();
        }
        let threads = raster_threads.clamp(1, 16);
        let smooth_flag = if smooth_scrolling {
            " --enable-smooth-scrolling"
        } else {
            ""
        };
        let video_flag = if hardware_video_decode {
            " --enable-zero-copy --enable-hardware-overlays=single-fullscreen,single-on-top,underlay"
        } else {
            " --disable-accelerated-video-decode"
        };
        match self {
            PerformanceMode::Maximum => {
                let js_mem = if memory_limit_mb > 0 {
                    format!(r#" --js-flags="--max-old-space-size={}""#, memory_limit_mb)
                } else {
                    String::new()
                };
                format!(
                    "--enable-gpu-rasterization --enable-accelerated-2d-canvas --enable-quic --num-raster-threads={threads} --enable-features=FluentOverlayScrollbar,ParallelDownloading,BackForwardCache{smooth_flag}{video_flag}{js_mem}"
                )
            }
            PerformanceMode::Optimal => {
                let js_mem = if memory_limit_mb > 0 {
                    format!(r#" --js-flags="--max-old-space-size={}""#, memory_limit_mb)
                } else {
                    String::new()
                };
                format!(
                    "--enable-gpu-rasterization --enable-accelerated-2d-canvas --num-raster-threads={threads} --enable-features=FluentOverlayScrollbar,ParallelDownloading,msAggressiveCacheTrimming{smooth_flag}{video_flag}{js_mem}"
                )
            }
            PerformanceMode::Eco => {
                format!(
                    r#"--force-low-power-gpu --enable-low-end-device-mode --process-per-site --num-raster-threads=2 --enable-features=FluentOverlayScrollbar,msAggressiveCacheTrimming --disable-features=BackForwardCache --js-flags="--max-old-space-size=1024"{smooth_flag}{video_flag}"#
                )
            }
        }
    }
}

fn default_memory_limit_mb() -> u32 {
    4096
}

fn default_raster_threads() -> u32 {
    4
}

fn default_search_engine() -> String {
    "google".to_string()
}

fn default_sleep_timeout() -> u32 {
    10
}

fn default_max_active_webviews() -> u32 {
    8
}

fn default_webrtc_policy() -> WebRtcIpPolicy {
    WebRtcIpPolicy::Default
}

fn default_zoom() -> f32 {
    1.0
}

fn default_min_font_size() -> u32 {
    10
}

/// WebRTC IP handling policy
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebRtcIpPolicy {
    Default,
    DefaultPublicInterfaceOnly,
    DefaultPublicAndPrivateInterfaces,
    DisableNonProxiedUdp,
}

impl Default for WebRtcIpPolicy {
    fn default() -> Self {
        WebRtcIpPolicy::Default
    }
}

/// Proxy configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ProxyConfig {
    /// Proxy mode: "system", "direct", "auto_detect", "pac", "fixed_servers"
    #[serde(default = "default_proxy_mode")]
    pub mode: ProxyMode,

    /// Proxy server (for fixed_servers mode)
    #[serde(default)]
    pub server: String,

    /// PAC script URL
    #[serde(default)]
    pub pac_url: String,

    /// Bypass list
    #[serde(default)]
    pub bypass_list: Vec<String>,
}

fn default_proxy_mode() -> ProxyMode {
    ProxyMode::System
}

/// Proxy mode enum
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProxyMode {
    System,
    Direct,
    AutoDetect,
    Pac,
    FixedServers,
}

impl Default for ProxyMode {
    fn default() -> Self {
        ProxyMode::System
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            layout: LayoutConfig::default(),
            theme: ThemeConfig::default(),
            profile: ProfileConfig::default(),
            privacy: PrivacyConfig::default(),
            startup: StartupConfig::default(),
            advanced: AdvancedConfig::default(),
            config_path: None,
            change_tx: None,
            watcher: None,
        }
    }
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            tab_position: TabPosition::default(),
            show_bookmarks_bar: true,
            zen_mode: false,
            toolbar_items: default_toolbar_items(),
            dock_items: default_dock_items(),
            dock_position: DockPosition::Left,
            sidebar_width: default_sidebar_width(),
            tab_bar_height: default_tab_bar_height(),
            window_controls: WindowControlsPosition::default(),
            sidebar_overlay: true,
        }
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            mode: ThemeMode::default(),
            accent_hex: default_accent(),
            border_radius_px: default_border_radius(),
            ui_scale: default_ui_scale(),
            font_family: default_font_family(),
            font_size_base: default_font_size(),
            custom_css: HashMap::new(),
            animations: true,
            reduced_motion: false,
            custom_theme: Some(default_vision_custom_theme()),
            background_image: Some(default_vision_wallpaper()),
            background_opacity: default_bg_opacity(),
            background_blur: 10,
            glass_enabled: true,
            glass_style: default_glass_style(),
            glass_opacity: default_glass_opacity(),
            glass_blur: default_glass_blur(),
            glow_enabled: true,
            glow_intensity: default_glow_intensity(),
            loading_style: default_loading_style(),
            page_transition_zoom: false,
            density: default_density(),
            bold_focus_rings: false,
            compact_sidebar_icons: false,
            show_grid_lines: true,
        }
    }
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            active_profile: default_profile_id(),
            isolated_storage: true,
            profile_dir: default_profile_dir(),
            auto_create: true,
        }
    }
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            telemetry_enabled: false,
            crash_reports_enabled: false,
            usage_stats_enabled: false,
            block_third_party_cookies: true,
            block_trackers: true,
            block_fingerprinting: true,
            https_only: false,
            doh_enabled: false,
            doh_provider: default_doh_provider(),
            clear_on_exit: false,
            clear_on_exit_types: vec![],
            adblock_enabled: true,
            adblock_whitelist: vec![],
            adblock_custom_rules: vec![],
            autofill_passwords: true,
        }
    }
}

impl Default for StartupConfig {
    fn default() -> Self {
        Self {
            behavior: StartupBehavior::default(),
            homepage: default_homepage(),
            startup_tabs: vec![],
            devtools: false,
            maximized: false,
            fullscreen: false,
            background_mode: true,
            launch_on_login: false,
        }
    }
}

impl Default for AdvancedConfig {
    fn default() -> Self {
        Self {
            hardware_acceleration: true,
            webrtc_enabled: true,
            webrtc_ip_policy: WebRtcIpPolicy::default(),
            javascript_enabled: true,
            wasm_enabled: true,
            default_zoom: 1.0,
            min_font_size: 10,
            custom_user_agent: String::new(),
            proxy: ProxyConfig::default(),
            experimental: HashMap::new(),
            search_engine: default_search_engine(),
            performance_mode: PerformanceMode::default(),
            tab_sleeping_enabled: true,
            tab_sleep_timeout_mins: default_sleep_timeout(),
            max_active_webviews: default_max_active_webviews(),
            memory_limit_mb: default_memory_limit_mb(),
            raster_threads: default_raster_threads(),
            smooth_scrolling: true,
            auto_update: true,
            hardware_video_decode: true,
            adaptive_animations: true,
            battery_saver_auto: true,
            battery_saver_threshold: default_battery_threshold(),
            game_boost_auto: true,
            language: default_language(),
        }
    }
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::default(),
            server: String::new(),
            pac_url: String::new(),
            bypass_list: vec![],
        }
    }
}

impl Config {
    /// Load configuration from file with environment variable overrides
    pub async fn load<R: Runtime>(app_handle: &AppHandle<R>) -> CrateResult<Arc<Self>> {
        let config_dir = Self::config_dir(app_handle)?;
        let config_path = config_dir.join("config.toml");

        info!("Loading configuration from: {}", config_path.display());

        let mut builder = ConfigBuilder::builder()
            .set_default("layout.tab_position", "vision")?
            .set_default("layout.show_bookmarks_bar", true)?
            .set_default("layout.zen_mode", false)?
            .set_default("layout.toolbar_items", default_toolbar_items())?
            .set_default("layout.dock_items", default_dock_items())?
            .set_default("layout.dock_position", "left")?
            .set_default("layout.sidebar_width", 280)?
            .set_default("layout.tab_bar_height", 36)?
            .set_default("layout.window_controls", "right")?
            .set_default("layout.sidebar_overlay", true)?
            .set_default("theme.mode", "custom")?
            .set_default("theme.accent_hex", "#a855f7")?
            .set_default("theme.border_radius_px", 12)?
            .set_default("theme.ui_scale", 1.0)?
            .set_default("theme.font_family", "system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif")?
            .set_default("theme.font_size_base", 14)?
            .set_default("theme.animations", true)?
            .set_default("theme.reduced_motion", false)?
            .set_default("theme.background_image", default_vision_wallpaper())?
            .set_default("theme.background_opacity", default_bg_opacity())?
            .set_default("theme.background_blur", 10)?
            .set_default("theme.glass_enabled", true)?
            .set_default("theme.glass_style", default_glass_style())?
            .set_default("theme.glass_opacity", default_glass_opacity())?
            .set_default("theme.glass_blur", default_glass_blur() as i64)?
            .set_default("theme.glow_enabled", true)?
            .set_default("theme.glow_intensity", default_glow_intensity())?
            .set_default("theme.loading_style", default_loading_style())?
            .set_default("theme.page_transition_zoom", false)?
            .set_default("theme.density", default_density())?
            .set_default("theme.bold_focus_rings", false)?
            .set_default("theme.compact_sidebar_icons", false)?
            .set_default("theme.show_grid_lines", true)?
            .set_default("profile.active_profile", "default")?
            .set_default("profile.isolated_storage", true)?
            .set_default("profile.profile_dir", "profiles")?
            .set_default("profile.auto_create", true)?
            .set_default("privacy.telemetry_enabled", false)?
            .set_default("privacy.crash_reports_enabled", false)?
            .set_default("privacy.usage_stats_enabled", false)?
            .set_default("privacy.block_third_party_cookies", true)?
            .set_default("privacy.block_trackers", true)?
            .set_default("privacy.block_fingerprinting", true)?
            .set_default("privacy.https_only", false)?
            .set_default("privacy.doh_enabled", false)?
            .set_default("privacy.doh_provider", "https://cloudflare-dns.com/dns-query")?
            .set_default("privacy.clear_on_exit", false)?
            .set_default("privacy.adblock_enabled", true)?
            .set_default("privacy.autofill_passwords", true)?
            .set_default("startup.behavior", "restore")?
            .set_default("startup.homepage", "https://start.duckduckgo.com")?
            .set_default("startup.devtools", false)?
            .set_default("startup.maximized", false)?
            .set_default("startup.fullscreen", false)?
            .set_default("startup.background_mode", true)?
            .set_default("startup.launch_on_login", false)?
            .set_default("advanced.hardware_acceleration", true)?
            .set_default("advanced.webrtc_enabled", true)?
            .set_default("advanced.webrtc_ip_policy", "default")?
            .set_default("advanced.javascript_enabled", true)?
            .set_default("advanced.wasm_enabled", true)?
            .set_default("advanced.default_zoom", 1.0)?
            .set_default("advanced.min_font_size", 10)?
            .set_default("advanced.proxy.mode", "system")?
            .set_default("advanced.search_engine", "google")?
            .set_default("advanced.performance_mode", "optimal")?
            .set_default("advanced.tab_sleeping_enabled", true)?
            .set_default("advanced.tab_sleep_timeout_mins", 10)?
            .set_default("advanced.max_active_webviews", 8)?
            .set_default("advanced.memory_limit_mb", 4096)?
            .set_default("advanced.raster_threads", 4)?
            .set_default("advanced.smooth_scrolling", true)?
            .set_default("advanced.auto_update", true)?
            .set_default("advanced.hardware_video_decode", true)?
            .set_default("advanced.adaptive_animations", true)?
            .set_default("advanced.battery_saver_auto", true)?
            .set_default("advanced.battery_saver_threshold", 25)?
            .set_default("advanced.game_boost_auto", true)?
            .set_default("advanced.language", "ru")?;

        // Load from file if exists
        if config_path.exists() {
            builder = builder.add_source(File::from(config_path.clone()).format(FileFormat::Toml));
            debug!("Loaded config from file");
        } else {
            info!("Config file not found, using defaults");
        }

        // Environment variable overrides (prefix: BROWSER_)
        builder = builder.add_source(
            Environment::with_prefix("BROWSER")
                .separator("__")
                .try_parsing(true)
                .list_separator(",")
        );

        let mut config: Config = builder.build()?.try_deserialize()?;
        config.config_path = Some(config_path.clone());

        if !config_path.exists() {
            config.save().await?;
        }

        // Set up file watcher for live reload
        config.setup_watcher().await?;

        Ok(Arc::new(config))
    }

    /// Get config directory
    fn config_dir<R: Runtime>(app_handle: &AppHandle<R>) -> CrateResult<PathBuf> {
        let config_dir = resolve_config_dir_sync()?;
        let target_file = config_dir.join("config.toml");

        if TEST_ROOT.get().is_none() && !target_file.exists() {
            if let Ok(tauri_dir) = app_handle.path().app_config_dir() {
                let legacy = tauri_dir.join("config.toml");
                if legacy.is_file() {
                    let _ = std::fs::copy(&legacy, &target_file);
                }
            }
        }

        Ok(config_dir)
    }

    /// Save configuration to file
    pub async fn save(&self) -> CrateResult<()> {
        static SAVING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _guard = SAVING.lock().await;
        if let Some(path) = &self.config_path {
            let toml = toml::to_string_pretty(self)
                .context("Failed to serialize config")?;

            let temp = path.with_extension("toml.tmp");
            tokio::fs::write(&temp, toml).await?;
            tokio::fs::rename(&temp, path).await
                .context("Failed to write config file")?;

            debug!("Configuration saved to: {}", path.display());
        }
        Ok(())
    }

    /// Update a configuration value
    pub fn set(&mut self, key: &str, value: serde_json::Value) -> CrateResult<()> {
        let old_value = self.get_json(key)?;
        self.set_json(key, value.clone())?;

        // Notify watchers
        if let Some(tx) = &self.change_tx {
            let _ = tx.send(ConfigChange {
                key: key.to_string(),
                old_value,
                new_value: value,
            });
        }

        Ok(())
    }

    /// Get configuration value as JSON
    pub fn get_json(&self, key: &str) -> CrateResult<serde_json::Value> {
        let value = match key {
            "layout.tab_position" => serde_json::to_value(self.layout.tab_position)?,
            "layout.show_bookmarks_bar" => serde_json::to_value(self.layout.show_bookmarks_bar)?,
            "layout.zen_mode" => serde_json::to_value(self.layout.zen_mode)?,
            "layout.toolbar_items" => serde_json::to_value(&self.layout.toolbar_items)?,
            "layout.dock_items" => serde_json::to_value(&self.layout.dock_items)?,
            "layout.dock_position" => serde_json::to_value(self.layout.dock_position)?,
            "layout.sidebar_width" => serde_json::to_value(self.layout.sidebar_width)?,
            "layout.tab_bar_height" => serde_json::to_value(self.layout.tab_bar_height)?,
            "layout.window_controls" => serde_json::to_value(self.layout.window_controls)?,
            "layout.sidebar_overlay" => serde_json::to_value(self.layout.sidebar_overlay)?,
            "theme.mode" => serde_json::to_value(self.theme.mode)?,
            "theme.accent_hex" => serde_json::to_value(&self.theme.accent_hex)?,
            "theme.border_radius_px" => serde_json::to_value(self.theme.border_radius_px)?,
            "theme.ui_scale" => serde_json::to_value(self.theme.ui_scale)?,
            "theme.font_family" => serde_json::to_value(&self.theme.font_family)?,
            "theme.font_size_base" => serde_json::to_value(self.theme.font_size_base)?,
            "theme.custom_css" => serde_json::to_value(&self.theme.custom_css)?,
            "theme.animations" => serde_json::to_value(self.theme.animations)?,
            "theme.reduced_motion" => serde_json::to_value(self.theme.reduced_motion)?,
            "theme.custom_theme" => serde_json::to_value(&self.theme.custom_theme)?,
            "theme.background_image" => serde_json::to_value(&self.theme.background_image)?,
            "theme.background_opacity" => serde_json::to_value(self.theme.background_opacity)?,
            "theme.background_blur" => serde_json::to_value(self.theme.background_blur)?,
            "theme.glass_enabled" => serde_json::to_value(self.theme.glass_enabled)?,
            "theme.glass_style" => serde_json::to_value(&self.theme.glass_style)?,
            "theme.glass_opacity" => serde_json::to_value(self.theme.glass_opacity)?,
            "theme.glass_blur" => serde_json::to_value(self.theme.glass_blur)?,
            "theme.glow_enabled" => serde_json::to_value(self.theme.glow_enabled)?,
            "theme.glow_intensity" => serde_json::to_value(self.theme.glow_intensity)?,
            "theme.loading_style" => serde_json::to_value(&self.theme.loading_style)?,
            "theme.page_transition_zoom" => serde_json::to_value(self.theme.page_transition_zoom)?,
            "theme.density" => serde_json::to_value(&self.theme.density)?,
            "theme.bold_focus_rings" => serde_json::to_value(self.theme.bold_focus_rings)?,
            "theme.compact_sidebar_icons" => serde_json::to_value(self.theme.compact_sidebar_icons)?,
            "theme.show_grid_lines" => serde_json::to_value(self.theme.show_grid_lines)?,
            "profile.active_profile" => serde_json::to_value(&self.profile.active_profile)?,
            "profile.isolated_storage" => serde_json::to_value(self.profile.isolated_storage)?,
            "privacy.telemetry_enabled" => serde_json::to_value(self.privacy.telemetry_enabled)?,
            "privacy.crash_reports_enabled" => serde_json::to_value(self.privacy.crash_reports_enabled)?,
            "privacy.usage_stats_enabled" => serde_json::to_value(self.privacy.usage_stats_enabled)?,
            "privacy.block_third_party_cookies" => serde_json::to_value(self.privacy.block_third_party_cookies)?,
            "privacy.block_trackers" => serde_json::to_value(self.privacy.block_trackers)?,
            "privacy.block_fingerprinting" => serde_json::to_value(self.privacy.block_fingerprinting)?,
            "privacy.https_only" => serde_json::to_value(self.privacy.https_only)?,
            "privacy.doh_enabled" => serde_json::to_value(self.privacy.doh_enabled)?,
            "privacy.doh_provider" => serde_json::to_value(&self.privacy.doh_provider)?,
            "privacy.clear_on_exit" => serde_json::to_value(self.privacy.clear_on_exit)?,
            "privacy.adblock_enabled" => serde_json::to_value(self.privacy.adblock_enabled)?,
            "privacy.adblock_whitelist" => serde_json::to_value(&self.privacy.adblock_whitelist)?,
            "privacy.adblock_custom_rules" => serde_json::to_value(&self.privacy.adblock_custom_rules)?,
            "privacy.autofill_passwords" => serde_json::to_value(self.privacy.autofill_passwords)?,
            "startup.behavior" => serde_json::to_value(self.startup.behavior)?,
            "startup.homepage" => serde_json::to_value(&self.startup.homepage)?,
            "startup.startup_tabs" => serde_json::to_value(&self.startup.startup_tabs)?,
            "startup.devtools" => serde_json::to_value(self.startup.devtools)?,
            "startup.background_mode" => serde_json::to_value(self.startup.background_mode)?,
            "startup.launch_on_login" => serde_json::to_value(self.startup.launch_on_login)?,
            "advanced.hardware_acceleration" => serde_json::to_value(self.advanced.hardware_acceleration)?,
            "advanced.webrtc_enabled" => serde_json::to_value(self.advanced.webrtc_enabled)?,
            "advanced.webrtc_ip_policy" => serde_json::to_value(self.advanced.webrtc_ip_policy)?,
            "advanced.javascript_enabled" => serde_json::to_value(self.advanced.javascript_enabled)?,
            "advanced.wasm_enabled" => serde_json::to_value(self.advanced.wasm_enabled)?,
            "advanced.default_zoom" => serde_json::to_value(self.advanced.default_zoom)?,
            "advanced.custom_user_agent" => serde_json::to_value(&self.advanced.custom_user_agent)?,
            "advanced.proxy" => serde_json::to_value(&self.advanced.proxy)?,
            "advanced.search_engine" => serde_json::to_value(&self.advanced.search_engine)?,
            "advanced.performance_mode" => serde_json::to_value(self.advanced.performance_mode)?,
            "advanced.tab_sleeping_enabled" => serde_json::to_value(self.advanced.tab_sleeping_enabled)?,
            "advanced.tab_sleep_timeout_mins" => serde_json::to_value(self.advanced.tab_sleep_timeout_mins)?,
            "advanced.max_active_webviews" => serde_json::to_value(self.advanced.max_active_webviews)?,
            "advanced.memory_limit_mb" => serde_json::to_value(self.advanced.memory_limit_mb)?,
            "advanced.raster_threads" => serde_json::to_value(self.advanced.raster_threads)?,
            "advanced.smooth_scrolling" => serde_json::to_value(self.advanced.smooth_scrolling)?,
            "advanced.auto_update" => serde_json::to_value(self.advanced.auto_update)?,
            "advanced.hardware_video_decode" => serde_json::to_value(self.advanced.hardware_video_decode)?,
            "advanced.adaptive_animations" => serde_json::to_value(self.advanced.adaptive_animations)?,
            "advanced.battery_saver_auto" => serde_json::to_value(self.advanced.battery_saver_auto)?,
            "advanced.battery_saver_threshold" => serde_json::to_value(self.advanced.battery_saver_threshold)?,
            "advanced.game_boost_auto" => serde_json::to_value(self.advanced.game_boost_auto)?,
            "advanced.language" => serde_json::to_value(&self.advanced.language)?,
            _ => return Err(anyhow::anyhow!("Unknown config key: {}", key)),
        };
        Ok(value)
    }

    /// Set configuration value from JSON
    pub(crate) fn set_json(&mut self, key: &str, value: serde_json::Value) -> CrateResult<()> {
        match key {
            "layout.tab_position" => self.layout.tab_position = serde_json::from_value(value)?,
            "layout.show_bookmarks_bar" => self.layout.show_bookmarks_bar = serde_json::from_value(value)?,
            "layout.zen_mode" => self.layout.zen_mode = serde_json::from_value(value)?,
            "layout.toolbar_items" => self.layout.toolbar_items = serde_json::from_value(value)?,
            "layout.dock_items" => self.layout.dock_items = serde_json::from_value(value)?,
            "layout.dock_position" => self.layout.dock_position = serde_json::from_value(value)?,
            "layout.sidebar_width" => self.layout.sidebar_width = serde_json::from_value(value)?,
            "layout.tab_bar_height" => self.layout.tab_bar_height = serde_json::from_value(value)?,
            "layout.window_controls" => self.layout.window_controls = serde_json::from_value(value)?,
            "layout.sidebar_overlay" => self.layout.sidebar_overlay = serde_json::from_value(value)?,
            "theme.mode" => self.theme.mode = serde_json::from_value(value)?,
            "theme.accent_hex" => self.theme.accent_hex = serde_json::from_value(value)?,
            "theme.border_radius_px" => self.theme.border_radius_px = serde_json::from_value(value)?,
            "theme.ui_scale" => self.theme.ui_scale = serde_json::from_value(value)?,
            "theme.font_family" => self.theme.font_family = serde_json::from_value(value)?,
            "theme.font_size_base" => self.theme.font_size_base = serde_json::from_value(value)?,
            "theme.custom_css" => self.theme.custom_css = serde_json::from_value(value)?,
            "theme.animations" => self.theme.animations = serde_json::from_value(value)?,
            "theme.reduced_motion" => self.theme.reduced_motion = serde_json::from_value(value)?,
            "theme.custom_theme" => self.theme.custom_theme = serde_json::from_value(value)?,
            "theme.background_image" => self.theme.background_image = serde_json::from_value(value)?,
            "theme.background_opacity" => self.theme.background_opacity = serde_json::from_value(value)?,
            "theme.background_blur" => self.theme.background_blur = serde_json::from_value(value)?,
            "theme.glass_enabled" => self.theme.glass_enabled = serde_json::from_value(value)?,
            "theme.glass_style" => self.theme.glass_style = serde_json::from_value(value)?,
            "theme.glass_opacity" => self.theme.glass_opacity = serde_json::from_value(value)?,
            "theme.glass_blur" => self.theme.glass_blur = serde_json::from_value(value)?,
            "theme.glow_enabled" => self.theme.glow_enabled = serde_json::from_value(value)?,
            "theme.glow_intensity" => self.theme.glow_intensity = serde_json::from_value(value)?,
            "theme.loading_style" => self.theme.loading_style = serde_json::from_value(value)?,
            "theme.page_transition_zoom" => self.theme.page_transition_zoom = serde_json::from_value(value)?,
            "theme.density" => self.theme.density = serde_json::from_value(value)?,
            "theme.bold_focus_rings" => self.theme.bold_focus_rings = serde_json::from_value(value)?,
            "theme.compact_sidebar_icons" => self.theme.compact_sidebar_icons = serde_json::from_value(value)?,
            "theme.show_grid_lines" => self.theme.show_grid_lines = serde_json::from_value(value)?,
            "profile.active_profile" => self.profile.active_profile = serde_json::from_value(value)?,
            "profile.isolated_storage" => self.profile.isolated_storage = serde_json::from_value(value)?,
            "privacy.telemetry_enabled" => self.privacy.telemetry_enabled = serde_json::from_value(value)?,
            "privacy.crash_reports_enabled" => self.privacy.crash_reports_enabled = serde_json::from_value(value)?,
            "privacy.usage_stats_enabled" => self.privacy.usage_stats_enabled = serde_json::from_value(value)?,
            "privacy.block_third_party_cookies" => self.privacy.block_third_party_cookies = serde_json::from_value(value)?,
            "privacy.block_trackers" => self.privacy.block_trackers = serde_json::from_value(value)?,
            "privacy.block_fingerprinting" => self.privacy.block_fingerprinting = serde_json::from_value(value)?,
            "privacy.https_only" => self.privacy.https_only = serde_json::from_value(value)?,
            "privacy.doh_enabled" => self.privacy.doh_enabled = serde_json::from_value(value)?,
            "privacy.doh_provider" => self.privacy.doh_provider = serde_json::from_value(value)?,
            "privacy.clear_on_exit" => self.privacy.clear_on_exit = serde_json::from_value(value)?,
            "privacy.adblock_enabled" => self.privacy.adblock_enabled = serde_json::from_value(value)?,
            "privacy.adblock_whitelist" => self.privacy.adblock_whitelist = serde_json::from_value(value)?,
            "privacy.adblock_custom_rules" => self.privacy.adblock_custom_rules = serde_json::from_value(value)?,
            "privacy.autofill_passwords" => self.privacy.autofill_passwords = serde_json::from_value(value)?,
            "startup.behavior" => self.startup.behavior = serde_json::from_value(value)?,
            "startup.homepage" => self.startup.homepage = serde_json::from_value(value)?,
            "startup.startup_tabs" => self.startup.startup_tabs = serde_json::from_value(value)?,
            "startup.devtools" => self.startup.devtools = serde_json::from_value(value)?,
            "startup.background_mode" => self.startup.background_mode = serde_json::from_value(value)?,
            "startup.launch_on_login" => self.startup.launch_on_login = serde_json::from_value(value)?,
            "advanced.hardware_acceleration" => self.advanced.hardware_acceleration = serde_json::from_value(value)?,
            "advanced.webrtc_enabled" => self.advanced.webrtc_enabled = serde_json::from_value(value)?,
            "advanced.webrtc_ip_policy" => self.advanced.webrtc_ip_policy = serde_json::from_value(value)?,
            "advanced.javascript_enabled" => self.advanced.javascript_enabled = serde_json::from_value(value)?,
            "advanced.wasm_enabled" => self.advanced.wasm_enabled = serde_json::from_value(value)?,
            "advanced.default_zoom" => self.advanced.default_zoom = serde_json::from_value(value)?,
            "advanced.custom_user_agent" => self.advanced.custom_user_agent = serde_json::from_value(value)?,
            "advanced.proxy" => self.advanced.proxy = serde_json::from_value(value)?,
            "advanced.search_engine" => self.advanced.search_engine = serde_json::from_value(value)?,
            "advanced.performance_mode" => self.advanced.performance_mode = serde_json::from_value(value)?,
            "advanced.tab_sleeping_enabled" => self.advanced.tab_sleeping_enabled = serde_json::from_value(value)?,
            "advanced.tab_sleep_timeout_mins" => self.advanced.tab_sleep_timeout_mins = serde_json::from_value(value)?,
            "advanced.max_active_webviews" => self.advanced.max_active_webviews = serde_json::from_value(value)?,
            "advanced.memory_limit_mb" => self.advanced.memory_limit_mb = serde_json::from_value(value)?,
            "advanced.raster_threads" => self.advanced.raster_threads = serde_json::from_value(value)?,
            "advanced.smooth_scrolling" => self.advanced.smooth_scrolling = serde_json::from_value(value)?,
            "advanced.auto_update" => self.advanced.auto_update = serde_json::from_value(value)?,
            "advanced.hardware_video_decode" => self.advanced.hardware_video_decode = serde_json::from_value(value)?,
            "advanced.adaptive_animations" => self.advanced.adaptive_animations = serde_json::from_value(value)?,
            "advanced.battery_saver_auto" => self.advanced.battery_saver_auto = serde_json::from_value(value)?,
            "advanced.battery_saver_threshold" => self.advanced.battery_saver_threshold = serde_json::from_value(value)?,
            "advanced.game_boost_auto" => self.advanced.game_boost_auto = serde_json::from_value(value)?,
            "advanced.language" => self.advanced.language = serde_json::from_value(value)?,
            _ => return Err(anyhow::anyhow!("Unknown config key: {}", key)),
        }
        Ok(())
    }

    /// Subscribe to configuration changes
    pub fn subscribe(&self) -> broadcast::Receiver<ConfigChange> {
        if let Some(tx) = &self.change_tx {
            tx.subscribe()
        } else {
            broadcast::channel(16).1
        }
    }

    /// Check if telemetry is enabled
    pub fn telemetry_enabled(&self) -> bool {
        self.privacy.telemetry_enabled
    }

    /// Check if crash reports are enabled
    pub fn crash_reports_enabled(&self) -> bool {
        self.privacy.crash_reports_enabled
    }

    /// Get effective theme mode
    pub fn effective_theme(&self) -> ThemeMode {
        self.theme.mode.effective()
    }

    /// Generate CSS variables for theme
    pub fn css_variables(&self) -> String {
        let mode = self.effective_theme();
        let accent = &self.theme.accent_hex;
        let radius = self.theme.border_radius_px;
        let scale = self.theme.ui_scale;
        let font_family = &self.theme.font_family;
        let font_size = self.theme.font_size_base;

        let (bg_primary, bg_secondary, bg_tertiary, text_primary, text_secondary, border_color) = match mode {
            ThemeMode::Light => (
                "#ffffff", "#f3f4f6", "#e5e7eb", "#111827", "#374151", "#d1d5db"
            ),
            ThemeMode::Dark => (
                "#111827", "#1f2937", "#374151", "#f9fafb", "#d1d5db", "#4b5563"
            ),
            ThemeMode::Amoled => (
                "#000000", "#0a0a0a", "#1a1a1a", "#ffffff", "#a1a1aa", "#333333"
            ),
            ThemeMode::Translucent => (
                "rgba(17, 24, 39, 0.85)", "rgba(31, 41, 55, 0.8)", "rgba(55, 65, 81, 0.75)",
                "#f9fafb", "#d1d5db", "rgba(75, 85, 99, 0.5)"
            ),
            ThemeMode::System | ThemeMode::Custom => (
                "#111827", "#1f2937", "#374151", "#f9fafb", "#d1d5db", "#4b5563"
            ),
        };

        format!(
            r#"
:root {{
    --theme-mode: {mode};
    --accent: {accent};
    --accent-rgb: {accent_rgb};
    --radius: {radius}px;
    --ui-scale: {scale};
    --font-family: {font_family};
    --font-size-base: {font_size}px;
    --tab-bar-height: {tab_height}px;
    --sidebar-width: {sidebar_width}px;

    /* Colors */
    --bg-primary: {bg_primary};
    --bg-secondary: {bg_secondary};
    --bg-tertiary: {bg_tertiary};
    --text-primary: {text_primary};
    --text-secondary: {text_secondary};
    --border-color: {border_color};

    /* Semantic colors */
    --color-success: #10b981;
    --color-warning: #f59e0b;
    --color-error: #ef4444;
    --color-info: {accent};

    /* Spacing */
    --space-xs: calc(4px * var(--ui-scale));
    --space-sm: calc(8px * var(--ui-scale));
    --space-md: calc(16px * var(--ui-scale));
    --space-lg: calc(24px * var(--ui-scale));
    --space-xl: calc(32px * var(--ui-scale));

    /* Transitions */
    --transition-fast: 120ms ease;
    --transition-normal: 200ms ease;
    --transition-slow: 300ms ease;
}}
"#,
            mode = mode.data_attr(),
            accent = accent,
            accent_rgb = hex_to_rgb(accent),
            radius = radius,
            scale = scale,
            font_family = font_family,
            font_size = font_size,
            tab_height = self.layout.tab_bar_height,
            sidebar_width = self.layout.sidebar_width,
            bg_primary = bg_primary,
            bg_secondary = bg_secondary,
            bg_tertiary = bg_tertiary,
            text_primary = text_primary,
            text_secondary = text_secondary,
            border_color = border_color,
        )
    }

    /// Export configuration as JSON
    pub fn export_json(&self) -> CrateResult<String> {
        serde_json::to_string_pretty(self).context("Failed to export config as JSON")
    }

    /// Export configuration as TOML
    pub fn export_toml(&self) -> CrateResult<String> {
        toml::to_string_pretty(self).context("Failed to export config as TOML")
    }

    /// Import configuration from JSON
    pub(crate) fn replace_settings(&mut self, mut next: Self) {
        next.config_path = self.config_path.take();
        next.change_tx = self.change_tx.take();
        next.watcher = self.watcher.take();
        next.profile.active_profile = self.profile.active_profile.clone();
        next.profile.profile_dir = self.profile.profile_dir.clone();
        *self = next;
    }

    /// Import settings without switching the active storage directory.
    pub fn import_json(&mut self, json: &str) -> CrateResult<()> {
        let imported: Config = serde_json::from_str(json)?;
        self.replace_settings(imported);
        Ok(())
    }

    /// Import configuration from TOML
    pub fn import_toml(&mut self, toml_str: &str) -> CrateResult<()> {
        let imported: Config = toml::from_str(toml_str)?;
        self.replace_settings(imported);
        Ok(())
    }

    /// Reset to defaults
    pub fn reset(&mut self) -> CrateResult<()> {
        self.replace_settings(Config::default());
        Ok(())
    }

    /// Set up file watcher for live reload
    async fn setup_watcher(&mut self) -> CrateResult<()> {
        let (tx, _rx) = broadcast::channel(16);
        self.change_tx = Some(tx.clone());

        if let Some(path) = &self.config_path {
            let path_clone = path.clone();
            let tx_clone = tx.clone();

            let mut watcher = RecommendedWatcher::new(
                move |res: Result<Event, notify::Error>| {
                    if let Ok(event) = res {
                        if matches!(event.kind, EventKind::Modify(_)) {
                            let _ = tx_clone.send(ConfigChange {
                                key: "file".to_string(),
                                old_value: serde_json::Value::Null,
                                new_value: serde_json::Value::Null,
                            });
                        }
                    }
                },
                notify::Config::default().with_poll_interval(Duration::from_secs(1)),
            )?;

            watcher.watch(&path_clone, RecursiveMode::NonRecursive)?;
            self.watcher = Some(watcher);
        }

        Ok(())
    }

    /// Get accent color as RGB tuple
    pub fn accent_rgb(&self) -> (u8, u8, u8) {
        hex_to_rgb_tuple(&self.theme.accent_hex).unwrap_or((59, 130, 246))
    }

    /// Build full Chromium / WebView2 command-line flags combining performance tuning,
    /// DoH, WebRTC IP policy, WASM toggle, and proxy configuration.
    pub fn effective_browser_args(&self) -> String {
        let mut args = self.advanced.performance_mode.browser_args_tuned_with_video(
            self.advanced.hardware_acceleration,
            self.advanced.memory_limit_mb,
            self.advanced.raster_threads,
            self.advanced.smooth_scrolling,
            self.advanced.hardware_video_decode,
        );
        let extra = build_privacy_browser_args(
            self.privacy.doh_enabled,
            &self.privacy.doh_provider,
            self.advanced.webrtc_enabled,
            self.advanced.webrtc_ip_policy,
            self.advanced.wasm_enabled,
            &self.advanced.proxy,
        );
        if !extra.is_empty() {
            args.push(' ');
            args.push_str(&extra);
        }
        args
    }

    /// Return a `url::Url` for `WebviewBuilder::proxy_url` when `fixed_servers` proxy is configured.
    pub fn resolved_proxy_url(&self) -> Option<url::Url> {
        if self.advanced.proxy.mode != ProxyMode::FixedServers {
            return None;
        }
        let raw = self.advanced.proxy.server.trim();
        if raw.is_empty() {
            return None;
        }
        let with_scheme = if raw.contains("://") {
            raw.to_string()
        } else {
            format!("http://{raw}")
        };
        url::Url::parse(&with_scheme).ok()
    }
}

/// Build privacy, DoH, WebRTC, WASM, and proxy Chromium CLI arguments.
pub fn build_privacy_browser_args(
    doh_enabled: bool,
    doh_provider: &str,
    webrtc_enabled: bool,
    webrtc_policy: WebRtcIpPolicy,
    wasm_enabled: bool,
    proxy: &ProxyConfig,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if doh_enabled {
        let prov = doh_provider.trim();
        if prov.starts_with("https://") {
            parts.push("--dns-over-https-mode=secure".to_string());
            parts.push(format!(r#"--dns-over-https-templates="{}""#, prov.replace('"', "")));
        }
    }
    if !webrtc_enabled {
        parts.push("--disable-webrtc".to_string());
    } else {
        match webrtc_policy {
            WebRtcIpPolicy::Default => {}
            WebRtcIpPolicy::DefaultPublicInterfaceOnly => {
                parts.push("--force-webrtc-ip-handling-policy=default_public_interface_only".to_string());
            }
            WebRtcIpPolicy::DefaultPublicAndPrivateInterfaces => {
                parts.push("--force-webrtc-ip-handling-policy=default_public_and_private_interfaces".to_string());
            }
            WebRtcIpPolicy::DisableNonProxiedUdp => {
                parts.push("--force-webrtc-ip-handling-policy=disable_non_proxied_udp".to_string());
            }
        }
    }
    if !wasm_enabled {
        parts.push(r#"--js-flags="--noexpose-wasm""#.to_string());
    }
    match proxy.mode {
        ProxyMode::System => {}
        ProxyMode::Direct => parts.push("--no-proxy-server".to_string()),
        ProxyMode::AutoDetect => parts.push("--proxy-auto-detect".to_string()),
        ProxyMode::Pac => {
            let pac = proxy.pac_url.trim();
            if !pac.is_empty() {
                parts.push(format!(r#"--proxy-pac-url="{}""#, pac.replace('"', "")));
            }
        }
        ProxyMode::FixedServers => {
            let srv = proxy.server.trim();
            if !srv.is_empty() {
                parts.push(format!(r#"--proxy-server="{}""#, srv.replace('"', "")));
            }
        }
    }
    if !proxy.bypass_list.is_empty() {
        parts.push(format!(
            r#"--proxy-bypass-list="{}""#,
            proxy.bypass_list.join(";").replace('"', "")
        ));
    }
    parts.join(" ")
}

/// Convert hex color to RGB string (for CSS)
fn hex_to_rgb(hex: &str) -> String {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(59);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(130);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(246);
        format!("{}, {}, {}", r, g, b)
    } else {
        "59, 130, 246".to_string()
    }
}

/// Convert hex color to RGB tuple
fn hex_to_rgb_tuple(hex: &str) -> Option<(u8, u8, u8)> {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 {
        Some((
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_preserves_storage_and_profile() {
        let mut cfg = Config::default();
        cfg.profile.active_profile = "work".into();
        cfg.config_path = Some("settings.toml".into());
        cfg.reset().unwrap();
        assert_eq!(cfg.profile.active_profile, "work");
        assert_eq!(cfg.config_path, Some("settings.toml".into()));
    }

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert_eq!(config.layout.tab_position, TabPosition::Vision);
        assert_eq!(config.theme.mode, ThemeMode::Custom);
        assert!(!config.privacy.telemetry_enabled);
    }

    #[test]
    fn test_css_variables() {
        let config = Config::default();
        let css = config.css_variables();
        assert!(css.contains("--accent: #a855f7"));
        assert!(css.contains("--radius: 12px"));
    }

    #[test]
    fn test_theme_mode_data_attr() {
        assert_eq!(ThemeMode::Light.data_attr(), "light");
        assert_eq!(ThemeMode::Dark.data_attr(), "dark");
        assert_eq!(ThemeMode::Amoled.data_attr(), "amoled");
        assert_eq!(ThemeMode::Translucent.data_attr(), "translucent");
    }

    #[test]
    fn test_privacy_browser_args() {
        let mut cfg = Config::default();
        cfg.privacy.doh_enabled = true;
        cfg.advanced.webrtc_ip_policy = WebRtcIpPolicy::DisableNonProxiedUdp;
        let args = cfg.effective_browser_args();
        assert!(args.contains("--dns-over-https-mode=secure"));
        assert!(args.contains("cloudflare-dns.com"));
        assert!(args.contains("disable_non_proxied_udp"));
        assert!(args.contains("--enable-zero-copy"));
        cfg.advanced.hardware_video_decode = false;
        let args_no_video = cfg.effective_browser_args();
        assert!(args_no_video.contains("--disable-accelerated-video-decode"));
    }
}
