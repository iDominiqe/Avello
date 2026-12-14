//! Chromium / WebView2 runtime detection and fallback management.
//!
//! Ensures the browser can locate either the system Edge WebView2 runtime,
//! a bundled Fixed Chromium Runtime folder, or an installed Chromium-based
//! browser fallback on Windows when WebView2 is absent.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::config::PerformanceMode;

/// Runtime status of the underlying Chromium / WebView2 engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineRuntimeStatus {
    /// Human-readable active engine name.
    pub engine_name: String,
    /// Whether the system WebView2 runtime is installed.
    pub webview2_installed: bool,
    /// Detected system WebView2 version string, if available.
    pub webview2_version: Option<String>,
    /// Whether a bundled Fixed Chromium Runtime directory is being used.
    pub using_bundled_runtime: bool,
    /// Path to the bundled Fixed Chromium Runtime, if found.
    pub bundled_runtime_path: Option<String>,
    /// Path to a fallback Chromium executable on the machine, if found.
    pub fallback_chromium_path: Option<String>,
    /// Active performance mode.
    pub performance_mode: PerformanceMode,
    /// Active Chromium command-line flags.
    pub browser_args: String,
}

/// Detect WebView2 / Chromium runtimes and configure environment variables before Tauri starts.
pub fn detect_and_prepare_chromium(
    perf_mode: PerformanceMode,
    hardware_accel: bool,
) -> EngineRuntimeStatus {
    detect_and_prepare_chromium_tuned(perf_mode, hardware_accel, 4096, 4, true)
}

/// Detect WebView2 / Chromium runtimes and configure tuned performance flags before Tauri starts.
pub fn detect_and_prepare_chromium_tuned(
    perf_mode: PerformanceMode,
    hardware_accel: bool,
    memory_limit_mb: u32,
    raster_threads: u32,
    smooth_scrolling: bool,
) -> EngineRuntimeStatus {
    let browser_args = perf_mode.browser_args_tuned(
        hardware_accel,
        memory_limit_mb,
        raster_threads,
        smooth_scrolling,
    );
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", &browser_args);

    let system_version = tauri::webview_version().ok();
    let webview2_installed = system_version.is_some();

    let bundled = find_bundled_chromium_runtime();
    let prefer_bundled = std::env::var("BROWSER_PREFER_BUNDLED_CHROMIUM")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let mut using_bundled_runtime = false;
    let bundled_runtime_path = bundled.as_ref().map(|p| p.display().to_string());

    if let Some(ref folder) = bundled {
        if !webview2_installed || prefer_bundled {
            std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", folder);
            using_bundled_runtime = true;
            info!(
                "Using bundled Fixed Chromium Runtime at: {}",
                folder.display()
            );
        }
    }

    let fallback_chromium_path = find_system_chromium_executable().map(|p| p.display().to_string());

    let engine_name = if using_bundled_runtime {
        "Встроенный Chromium Runtime".to_string()
    } else if webview2_installed {
        "Edge WebView2 (Chromium)".to_string()
    } else if fallback_chromium_path.is_some() {
        "Резервный Chromium (внешний)".to_string()
    } else {
        "WebView2 не найден".to_string()
    };

    info!(
        "Engine status: {} | webview2={:?} | bundled={:?} | fallback={:?} | args={}",
        engine_name, system_version, bundled_runtime_path, fallback_chromium_path, browser_args
    );

    EngineRuntimeStatus {
        engine_name,
        webview2_installed,
        webview2_version: system_version,
        using_bundled_runtime,
        bundled_runtime_path,
        fallback_chromium_path,
        performance_mode: perf_mode,
        browser_args,
    }
}

/// Launch an external Chromium executable in `--app` mode if neither WebView2 nor bundled runtime exists.
pub fn launch_fallback_if_no_webview(status: &EngineRuntimeStatus) -> bool {
    #[cfg(target_os = "windows")]
    {
        if !status.webview2_installed && !status.using_bundled_runtime {
            if let Some(ref exe) = status.fallback_chromium_path {
                warn!(
                    "WebView2 Runtime not found on Windows; launching fallback Chromium: {}",
                    exe
                );
                let mut cmd = std::process::Command::new(exe);
                cmd.arg("--app=https://duckduckgo.com");
                for flag in status.browser_args.split_whitespace() {
                    cmd.arg(flag);
                }
                match cmd.spawn() {
                    Ok(_) => return true,
                    Err(e) => {
                        warn!("Failed to launch fallback Chromium: {}", e);
                    }
                }
            } else {
                warn!(
                    "WebView2 Runtime is missing. Install from https://go.microsoft.com/fwlink/p/?LinkId=2124703"
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = status;

    false
}

/// Search for a bundled Fixed Chromium WebView2 runtime directory (`msedgewebview2.exe`).
fn find_bundled_chromium_runtime() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("chromium-runtime"));
            candidates.push(dir.join("webview2-runtime"));
            candidates.push(dir.join("WebView2FixedRuntime"));
        }
    }

    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let base = PathBuf::from(local_app_data).join("Browser");
        candidates.push(base.join("chromium-runtime"));
        candidates.push(base.join("webview2-runtime"));
        candidates.push(base.join("WebView2FixedRuntime"));
    }

    for dir in candidates {
        if dir.join("msedgewebview2.exe").is_file() {
            return Some(dir);
        }
    }
    None
}

/// Search common Windows paths for installed Chromium-based browsers.
fn find_system_chromium_executable() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut paths = Vec::new();
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
        let pf86 = std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| "C:\\Program Files (x86)".to_string());
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();

        for base in [pf, pf86, local] {
            if base.is_empty() {
                continue;
            }
            let root = PathBuf::from(base);
            paths.push(root.join("Chromium\\Application\\chrome.exe"));
            paths.push(root.join("Google\\Chrome\\Application\\chrome.exe"));
            paths.push(root.join("Microsoft\\Edge\\Application\\msedge.exe"));
            paths.push(root.join("BraveSoftware\\Brave-Browser\\Application\\brave.exe"));
        }

        for path in paths {
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}
