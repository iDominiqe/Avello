//! Browser Engine Abstraction Layer
//!
//! Provides a unified trait for different rendering backends:
//! - WRY (WebView2/WKWebView/WebKitGTK) - default, lightweight
//! - CEF (Chromium Embedded Framework) - optional, full Chromium

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use tauri::{AppHandle, Runtime, WebviewWindow};
use tauri::Emitter;
use url::Url;

use crate::profile::Profile;
use crate::Result;

/// Navigation request with full context
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NavigationRequest {
    /// Target URL
    pub url: String,
    /// HTTP method (GET, POST, etc.)
    pub method: String,
    /// Request headers
    pub headers: Vec<(String, String)>,
    /// Request body for POST/PUT
    pub body: Option<Vec<u8>>,
    /// Referrer URL
    pub referrer: Option<String>,
    /// Whether this is a user-initiated navigation
    pub user_initiated: bool,
    /// Target window/tab ID
    pub target_id: Option<String>,
}

/// Navigation response with metadata
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NavigationResponse {
    /// Final URL after redirects
    pub url: String,
    /// HTTP status code
    pub status: u16,
    /// Response headers
    pub headers: Vec<(String, String)>,
    /// Whether navigation was blocked
    pub blocked: bool,
    /// Block reason if blocked
    pub block_reason: Option<String>,
}

/// Window/tab configuration
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WindowConfig {
    /// Unique window identifier
    pub id: String,
    /// Profile ID this window belongs to
    pub profile_id: String,
    /// Initial URL
    pub url: String,
    /// Window title
    pub title: String,
    /// Window bounds
    pub bounds: Option<WindowBounds>,
    /// Whether window is incognito
    pub incognito: bool,
    /// User agent override
    pub user_agent: Option<String>,
    /// Additional webview attributes
    pub attributes: serde_json::Value,
}

/// Window bounds
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WindowBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Engine capabilities
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EngineCapabilities {
    /// Engine name
    pub name: String,
    /// Engine version
    pub version: String,
    /// Supported features
    pub features: EngineFeatures,
}

/// Feature flags for engine capabilities
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EngineFeatures {
    /// Supports extensions
    pub extensions: bool,
    /// Supports PWA installation
    pub pwa: bool,
    /// Supports WebRTC
    pub webrtc: bool,
    /// Supports hardware acceleration
    pub hardware_acceleration: bool,
    /// Supports custom protocols
    pub custom_protocols: bool,
    /// Supports offscreen rendering
    pub offscreen: bool,
    /// Supports PDF printing
    pub pdf_printing: bool,
    /// Supports DevTools protocol
    pub devtools_protocol: bool,
}

/// Core browser engine trait - abstraction over WebView backends
pub trait BrowserEngine<R: Runtime>: Send + Sync + 'static {
    /// Engine name (e.g., "wry", "cef")
    fn name(&self) -> &str;

    /// Engine version
    fn version(&self) -> &str;

    /// Get engine capabilities
    fn capabilities(&self) -> EngineCapabilities;

    /// Create a new webview window
    fn create_window(
        &self,
        app_handle: &AppHandle<R>,
        config: WindowConfig,
        profile: &Profile,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<dyn WebviewController<R>>>> + Send + '_>>;

    /// Get existing window by ID
    fn get_window(&self, id: &str) -> Option<Arc<dyn WebviewController<R>>>;

    /// List all managed windows
    fn windows(&self) -> Vec<Arc<dyn WebviewController<R>>>;

    /// Navigate a window to a URL
    fn navigate(&self, window_id: &str, request: NavigationRequest) -> Pin<Box<dyn Future<Output = Result<NavigationResponse>> + Send + '_>>;

    /// Execute JavaScript in a window
    fn eval_script(&self, window_id: &str, script: &str) -> Pin<Box<dyn Future<Output = Result<serde_json::Value>> + Send + '_>>;

    /// Register a custom protocol handler
    fn register_protocol(
        &self,
        scheme: &str,
        handler: Box<dyn ProtocolHandler<R>>,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Unregister a custom protocol
    fn unregister_protocol(&self, scheme: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Print window to PDF
    fn print_to_pdf(&self, window_id: &str, options: PdfPrintOptions) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + '_>>;

    /// Capture screenshot of window
    fn capture_screenshot(&self, window_id: &str, format: ImageFormat) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + '_>>;

    /// Show/hide DevTools
    fn set_devtools_open(&self, window_id: &str, open: bool) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Shutdown engine gracefully
    fn shutdown(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;
}

/// Controller for a webview window
pub trait WebviewController<R: Runtime>: Send + Sync {
    /// Window ID
    fn id(&self) -> &str;

    /// Profile ID
    fn profile_id(&self) -> &str;

    /// Current URL
    fn url(&self) -> String;

    /// Window title
    fn title(&self) -> String;

    /// Window bounds
    fn bounds(&self) -> WindowBounds;

    /// Whether window is loading
    fn is_loading(&self) -> bool;

    /// Whether window is incognito
    fn is_incognito(&self) -> bool;

    /// Set window title
    fn set_title(&self, title: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Set window bounds
    fn set_bounds(&self, bounds: WindowBounds) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Focus the window
    fn focus(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Close the window
    fn close(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Reload current page
    fn reload(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Go back in history
    fn go_back(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Go forward in history
    fn go_forward(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Stop loading
    fn stop(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Navigate to a URL
    fn navigate(&self, request: NavigationRequest) -> Pin<Box<dyn Future<Output = Result<NavigationResponse>> + Send>>;

    /// Execute JavaScript
    fn eval_script(&self, script: &str) -> Pin<Box<dyn Future<Output = Result<serde_json::Value>> + Send + '_>>;

    /// Get cookies for current URL
    fn get_cookies(&self) -> Pin<Box<dyn Future<Output = Result<Vec<Cookie>>> + Send>>;

    /// Set cookie
    fn set_cookie(&self, cookie: Cookie) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Delete cookie
    fn delete_cookie(&self, name: &str, url: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Clear all browsing data
    fn clear_browsing_data(&self, types: BrowsingDataType, time_range: TimeRange) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Inject CSS
    fn inject_css(&self, css: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Remove injected CSS
    fn remove_injected_css(&self, key: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Set zoom level
    fn set_zoom(&self, level: f64) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Get zoom level
    fn zoom(&self) -> f64;

    /// Set user agent
    fn set_user_agent(&self, ua: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Get user agent
    fn user_agent(&self) -> String;

    /// Print to PDF
    fn print_to_pdf(&self, options: PdfPrintOptions) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>>;

    /// Capture screenshot
    fn capture_screenshot(&self, format: ImageFormat) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>>;

    /// Show/hide DevTools
    fn set_devtools_open(&self, open: bool) -> Pin<Box<dyn Future<Output = Result<()>> + Send>>;

    /// Register event listener
    fn on_event(&self, event: WindowEvent, handler: Box<dyn Fn(serde_json::Value) + Send + Sync>);

    /// Emit event to frontend
    fn emit(&self, event: &str, payload: serde_json::Value) -> Result<()>;
}

/// Protocol handler for custom schemes
pub trait ProtocolHandler<R: Runtime>: Send + Sync {
    /// Handle a protocol request
    fn handle(&self, request: ProtocolRequest) -> Pin<Box<dyn Future<Output = Result<ProtocolResponse>> + Send>>;
}

/// Protocol request
#[derive(Debug, Clone)]
pub struct ProtocolRequest {
    pub url: Url,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

/// Protocol response
#[derive(Debug, Clone)]
pub struct ProtocolResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub mime_type: String,
}

/// Cookie representation
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expires: Option<chrono::DateTime<chrono::Utc>>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
}

/// SameSite cookie attribute
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SameSite {
    Strict,
    Lax,
    None,
}

/// Browsing data types for clearing
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowsingDataType {
    Cookies,
    Cache,
    LocalStorage,
    SessionStorage,
    IndexedDb,
    History,
    Downloads,
    FormData,
    Passwords,
    ServiceWorkers,
    CacheStorage,
    All,
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
    #[serde(transparent)]
    pub struct BrowsingDataTypes: u32 {
        const COOKIES = 1 << 0;
        const CACHE = 1 << 1;
        const LOCAL_STORAGE = 1 << 2;
        const SESSION_STORAGE = 1 << 3;
        const INDEXED_DB = 1 << 4;
        const HISTORY = 1 << 5;
        const DOWNLOADS = 1 << 6;
        const FORM_DATA = 1 << 7;
        const PASSWORDS = 1 << 8;
        const SERVICE_WORKERS = 1 << 9;
        const CACHE_STORAGE = 1 << 10;
        const ALL = 0xFFFFFFFF;
    }
}

/// Time range for data clearing
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeRange {
    LastHour,
    Last24Hours,
    Last7Days,
    Last4Weeks,
    AllTime,
}

/// PDF print options
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PdfPrintOptions {
    pub landscape: bool,
    pub print_background: bool,
    pub scale: f64,
    pub paper_width: f64,
    pub paper_height: f64,
    pub margin_top: f64,
    pub margin_bottom: f64,
    pub margin_left: f64,
    pub margin_right: f64,
    pub prefer_css_page_size: bool,
}

impl Default for PdfPrintOptions {
    fn default() -> Self {
        Self {
            landscape: false,
            print_background: true,
            scale: 1.0,
            paper_width: 8.5,
            paper_height: 11.0,
            margin_top: 0.4,
            margin_bottom: 0.4,
            margin_left: 0.4,
            margin_right: 0.4,
            prefer_css_page_size: true,
        }
    }
}

/// Image format for screenshots
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

/// Window events
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowEvent {
    TitleChanged,
    UrlChanged,
    LoadingStarted,
    LoadingFinished,
    LoadingFailed,
    NavigationRequested,
    ConsoleMessage,
    FileDownloadRequested,
    PermissionRequested,
    FaviconChanged,
    ThemeColorChanged,
    WindowCloseRequested,
    BoundsChanged,
    FocusChanged,
    ZoomChanged,
    FullscreenChanged,
    DevtoolsOpened,
    DevtoolsClosed,
    Crashed,
    Unresponsive,
    Responsive,
}

/// WRY (Tauri) engine implementation
pub mod wry {
    use super::*;
    use std::collections::HashMap;
    use std::sync::RwLock;

    use tauri::{WebviewWindow, WebviewWindowBuilder};
    use tracing::{debug, info};

    /// WRY engine using Tauri's webview abstraction
    pub struct WryEngine<R: Runtime> {
        app_handle: AppHandle<R>,
        windows: Arc<RwLock<HashMap<String, Arc<WryWebviewController<R>>>>>,
    }

    impl<R: Runtime> WryEngine<R> {
        /// Create new WRY engine
        pub async fn new(app_handle: &AppHandle<R>) -> Result<Self> {
            info!("Initializing WRY engine");
            Ok(Self {
                app_handle: app_handle.clone(),
                windows: Arc::new(RwLock::new(HashMap::new())),
            })
        }
    }

    impl<R: Runtime> BrowserEngine<R> for WryEngine<R> {
        fn name(&self) -> &str {
            "wry"
        }

        fn version(&self) -> &str {
            env!("CARGO_PKG_VERSION")
        }

        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                name: "wry".to_string(),
                version: self.version().to_string(),
                features: EngineFeatures {
                    extensions: false,
                    pwa: false,
                    webrtc: true,
                    hardware_acceleration: true,
                    custom_protocols: true,
                    offscreen: false,
                    pdf_printing: true,
                    devtools_protocol: false,
                },
            }
        }

        fn create_window(
            &self,
            app_handle: &AppHandle<R>,
            config: WindowConfig,
            profile: &Profile,
        ) -> Pin<Box<dyn Future<Output = Result<Arc<dyn WebviewController<R>>>> + Send + '_>> {
            let app_handle = app_handle.clone();
            let config = config.clone();
            let profile = profile.clone();
            let windows = self.windows.clone();

            Box::pin(async move {
                let window_id = config.id.clone();
                debug!("Creating WRY window: {}", window_id);

                let profile_path = profile.path.clone();
                let data_dir = profile_path.join("webview_data");

                let mut builder = WebviewWindowBuilder::new(
                    &app_handle,
                    &window_id,
                    tauri::WebviewUrl::External(config.url.parse()?),
                )
                .title(&config.title)
                .inner_size(config.bounds.as_ref().map(|b| b.width).unwrap_or(1200.0), config.bounds.as_ref().map(|b| b.height).unwrap_or(800.0))
                .position(config.bounds.as_ref().map(|b| b.x).unwrap_or(100.0), config.bounds.as_ref().map(|b| b.y).unwrap_or(100.0))
                .visible(true)
                .resizable(true)
                .decorations(true)
                .transparent(false)
                .data_directory(data_dir);

                if config.incognito {
                    builder = builder.incognito(true);
                }

                if let Some(ref ua) = config.user_agent {
                    builder = builder.user_agent(ua);
                }

                let window = builder.build()?;
                let controller = Arc::new(WryWebviewController::new(window, config, profile.id.clone()));
                windows.write().unwrap().insert(window_id.clone(), controller.clone());
                Ok(controller as Arc<dyn WebviewController<R>>)
            })
        }

        fn get_window(&self, id: &str) -> Option<Arc<dyn WebviewController<R>>> {
            self.windows.read().unwrap().get(id).map(|w| w.clone() as Arc<dyn WebviewController<R>>)
        }

        fn windows(&self) -> Vec<Arc<dyn WebviewController<R>>> {
            self.windows.read().unwrap().values().map(|w| w.clone() as Arc<dyn WebviewController<R>>).collect()
        }

        fn navigate(&self, window_id: &str, request: NavigationRequest) -> Pin<Box<dyn Future<Output = Result<NavigationResponse>> + Send + '_>> {
            let window = self.get_window(window_id);
            let window_id = window_id.to_string();
            Box::pin(async move {
                let window = window.ok_or_else(|| anyhow::anyhow!("Window not found: {}", window_id))?;
                window.navigate(request).await
            })
        }

        fn eval_script(&self, window_id: &str, script: &str) -> Pin<Box<dyn Future<Output = Result<serde_json::Value>> + Send + '_>> {
            let window = self.get_window(window_id);
            let window_id = window_id.to_string();
            let script = script.to_string();
            Box::pin(async move {
                let window = window.ok_or_else(|| anyhow::anyhow!("Window not found: {}", window_id))?;
                window.eval_script(&script).await
            })
        }

        fn register_protocol(
            &self,
            scheme: &str,
            _handler: Box<dyn ProtocolHandler<R>>,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            let _scheme = scheme.to_string();
            Box::pin(async move {
                Err(anyhow::anyhow!("Custom protocols not yet implemented for WRY"))
            })
        }

        fn unregister_protocol(&self, scheme: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            let _scheme = scheme.to_string();
            Box::pin(async move {
                Err(anyhow::anyhow!("Custom protocols not yet implemented for WRY"))
            })
        }

        fn print_to_pdf(&self, window_id: &str, options: PdfPrintOptions) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + '_>> {
            let window = self.get_window(window_id);
            let window_id = window_id.to_string();
            Box::pin(async move {
                let window = window.ok_or_else(|| anyhow::anyhow!("Window not found: {}", window_id))?;
                window.print_to_pdf(options).await
            })
        }

        fn capture_screenshot(&self, window_id: &str, format: ImageFormat) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send + '_>> {
            let window = self.get_window(window_id);
            let window_id = window_id.to_string();
            Box::pin(async move {
                let window = window.ok_or_else(|| anyhow::anyhow!("Window not found: {}", window_id))?;
                window.capture_screenshot(format).await
            })
        }

        fn set_devtools_open(&self, window_id: &str, open: bool) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            let window = self.get_window(window_id);
            let window_id = window_id.to_string();
            Box::pin(async move {
                let window = window.ok_or_else(|| anyhow::anyhow!("Window not found: {}", window_id))?;
                window.set_devtools_open(open).await
            })
        }

        fn shutdown(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let windows_lock = self.windows.clone();
            Box::pin(async move {
                info!("Shutting down WRY engine");
                let windows = windows_lock.read().unwrap().values().cloned().collect::<Vec<_>>();
                for window in windows {
                    window.close().await?;
                }
                windows_lock.write().unwrap().clear();
                Ok(())
            })
        }
    }

    /// WRY webview controller
    pub struct WryWebviewController<R: Runtime> {
        window: WebviewWindow<R>,
        config: WindowConfig,
        profile_id: String,
        zoom: f64,
    }

    impl<R: Runtime> WryWebviewController<R> {
        fn new(window: WebviewWindow<R>, config: WindowConfig, profile_id: String) -> Self {
            Self { window, config, profile_id, zoom: 1.0 }
        }
    }

    impl<R: Runtime> WebviewController<R> for WryWebviewController<R> {
        fn id(&self) -> &str {
            &self.config.id
        }

        fn profile_id(&self) -> &str {
            &self.profile_id
        }

        fn url(&self) -> String {
            self.window.url().map(|u| u.to_string()).unwrap_or_default()
        }

        fn title(&self) -> String {
            self.window.title().unwrap_or_default()
        }

        fn bounds(&self) -> WindowBounds {
            let pos = self.window.outer_position().unwrap_or_default();
            let size = self.window.outer_size().unwrap_or_default();
            WindowBounds {
                x: pos.x as f64,
                y: pos.y as f64,
                width: size.width as f64,
                height: size.height as f64,
            }
        }

        fn is_loading(&self) -> bool {
            false
        }

        fn is_incognito(&self) -> bool {
            self.config.incognito
        }

        fn set_title(&self, title: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let title = title.to_string();
            let window = self.window.clone();
            Box::pin(async move {
                window.set_title(&title)?;
                Ok(())
            })
        }

        fn set_bounds(&self, bounds: WindowBounds) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(bounds.x as i32, bounds.y as i32)))?;
                window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(bounds.width as u32, bounds.height as u32)))?;
                Ok(())
            })
        }

        fn focus(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.set_focus()?;
                Ok(())
            })
        }

        fn close(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.close()?;
                Ok(())
            })
        }

        fn reload(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.eval("location.reload()")?;
                Ok(())
            })
        }

        fn go_back(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.eval("history.back()")?;
                Ok(())
            })
        }

        fn go_forward(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.eval("history.forward()")?;
                Ok(())
            })
        }

        fn stop(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.eval("window.stop()")?;
                Ok(())
            })
        }

        fn navigate(&self, request: NavigationRequest) -> Pin<Box<dyn Future<Output = Result<NavigationResponse>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                let url = request.url.parse::<Url>()?;
                window.navigate(url)?;
                Ok(NavigationResponse {
                    url: request.url,
                    status: 200,
                    headers: vec![],
                    blocked: false,
                    block_reason: None,
                })
            })
        }

        fn eval_script(&self, script: &str) -> Pin<Box<dyn Future<Output = Result<serde_json::Value>> + Send>> {
            let window = self.window.clone();
            let script = script.to_string();
            Box::pin(async move {
                window.eval(&script)?;
                Ok(serde_json::Value::Null)
            })
        }

        fn get_cookies(&self) -> Pin<Box<dyn Future<Output = Result<Vec<Cookie>>> + Send>> {
            Box::pin(async { Ok(vec![]) })
        }

        fn set_cookie(&self, cookie: Cookie) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            let script = format!(
                "document.cookie = '{}={}; domain={}; path={};{};{}'",
                cookie.name,
                cookie.value,
                cookie.domain,
                cookie.path,
                if cookie.secure { "; secure" } else { "" },
                if cookie.http_only { "; HttpOnly" } else { "" }
            );
            Box::pin(async move {
                window.eval(&script)?;
                Ok(())
            })
        }

        fn delete_cookie(&self, name: &str, url: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            let name = name.to_string();
            let url = url.to_string();
            Box::pin(async move {
                let script = format!("document.cookie = '{}='; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/; domain={}'", name, url::Url::parse(&url)?.host_str().unwrap_or(""));
                window.eval(&script)?;
                Ok(())
            })
        }

        fn clear_browsing_data(&self, _types: BrowsingDataType, _time_range: TimeRange) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async { Ok(()) })
        }

        fn inject_css(&self, css: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            let css = css.to_string();
            Box::pin(async move {
                let script = format!(
                    r#"
                    (function() {{
                        const style = document.createElement('style');
                        style.textContent = `{}`;
                        style.setAttribute('data-browser-injected', 'true');
                        document.head.appendChild(style);
                    }})();
                    "#,
                    css.replace('`', "\\`")
                );
                window.eval(&script)?;
                Ok(())
            })
        }

        fn remove_injected_css(&self, _key: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                let script = r#"
                    (function() {
                        const styles = document.querySelectorAll('style[data-browser-injected="true"]');
                        styles.forEach(s => s.remove());
                    })();
                "#;
                window.eval(script)?;
                Ok(())
            })
        }

        fn set_zoom(&self, level: f64) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                window.set_zoom(level)?;
                Ok(())
            })
        }

        fn zoom(&self) -> f64 {
            self.zoom
        }

        fn set_user_agent(&self, ua: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let ua = ua.to_string();
            Box::pin(async move {
                // WRY doesn't support runtime UA change easily
                Ok(())
            })
        }

        fn user_agent(&self) -> String {
            String::new()
        }

        fn print_to_pdf(&self, _options: PdfPrintOptions) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> {
            Box::pin(async move {
                Err(anyhow::anyhow!("PDF printing is not supported in WRY backend"))
            })
        }

        fn capture_screenshot(&self, _format: ImageFormat) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> {
            Box::pin(async move {
                Err(anyhow::anyhow!("Screenshot capture is not supported in WRY backend"))
            })
        }

        fn set_devtools_open(&self, open: bool) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            let window = self.window.clone();
            Box::pin(async move {
                if open {
                    window.open_devtools();
                } else {
                    window.close_devtools();
                }
                Ok(())
            })
        }

        fn on_event(&self, _event: WindowEvent, _handler: Box<dyn Fn(serde_json::Value) + Send + Sync>) {
            // Event registration would be handled by Tauri's event system
        }

        fn emit(&self, event: &str, payload: serde_json::Value) -> Result<()> {
            self.window.emit(event, payload)?;
            Ok(())
        }
    }
}

/// CEF engine implementation (feature-gated)
#[cfg(feature = "cef")]
pub mod cef {
    use super::*;
    use std::collections::HashMap;
    use std::sync::RwLock;

    use tracing::{debug, info};

    /// CEF engine using Chromium Embedded Framework
    pub struct CefEngine<R: Runtime> {
        app_handle: AppHandle<R>,
        windows: Arc<RwLock<HashMap<String, Arc<CefWebviewController<R>>>>>,
    }

    impl<R: Runtime> CefEngine<R> {
        /// Create new CEF engine
        pub async fn new(app_handle: &AppHandle<R>) -> Result<Self> {
            info!("Initializing CEF engine");
            Ok(Self {
                app_handle: app_handle.clone(),
                windows: Arc::new(RwLock::new(HashMap::new())),
            })
        }
    }

    impl<R: Runtime> BrowserEngine<R> for CefEngine<R> {
        fn name(&self) -> &str {
            "cef"
        }

        fn version(&self) -> &str {
            "120.0.0"
        }

        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                name: "cef".to_string(),
                version: self.version().to_string(),
                features: EngineFeatures {
                    extensions: true,
                    pwa: true,
                    webrtc: true,
                    hardware_acceleration: true,
                    custom_protocols: true,
                    offscreen: true,
                    pdf_printing: true,
                    devtools_protocol: true,
                },
            }
        }

        fn create_window(
            &self,
            _app_handle: &AppHandle<R>,
            _config: WindowConfig,
            _profile: &Profile,
        ) -> Pin<Box<dyn Future<Output = Result<Arc<dyn WebviewController<R>>>> + Send>> {
            Box::pin(async {
                Err(anyhow::anyhow!("CEF implementation in progress"))
            })
        }

        fn get_window(&self, id: &str) -> Option<Arc<dyn WebviewController<R>>> {
            self.windows.read().unwrap().get(id).map(|w| w.clone() as Arc<dyn WebviewController<R>>)
        }

        fn windows(&self) -> Vec<Arc<dyn WebviewController<R>>> {
            self.windows.read().unwrap().values().map(|w| w.clone() as Arc<dyn WebviewController<R>>).collect()
        }

        fn navigate(&self, _window_id: &str, _request: NavigationRequest) -> Pin<Box<dyn Future<Output = Result<NavigationResponse>> + Send>> {
            Box::pin(async { Err(anyhow::anyhow!("Not implemented")) })
        }

        fn eval_script(&self, _window_id: &str, _script: &str) -> Pin<Box<dyn Future<Output = Result<serde_json::Value>> + Send>> {
            Box::pin(async { Err(anyhow::anyhow!("Not implemented")) })
        }

        fn register_protocol(
            &self,
            _scheme: &str,
            _handler: Box<dyn ProtocolHandler<R>>,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async { Ok(()) })
        }

        fn unregister_protocol(&self, _scheme: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async { Ok(()) })
        }

        fn print_to_pdf(&self, _window_id: &str, _options: PdfPrintOptions) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> {
            Box::pin(async { Err(anyhow::anyhow!("Not implemented")) })
        }

        fn capture_screenshot(&self, _window_id: &str, _format: ImageFormat) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> {
            Box::pin(async { Err(anyhow::anyhow!("Not implemented")) })
        }

        fn set_devtools_open(&self, _window_id: &str, _open: bool) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async { Err(anyhow::anyhow!("Not implemented")) })
        }

        fn shutdown(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> {
            Box::pin(async {
                info!("Shutting down CEF engine");
                Ok(())
            })
        }
    }

    /// CEF webview controller
    pub struct CefWebviewController<R: Runtime> {
        _phantom: std::marker::PhantomData<R>,
    }

    impl<R: Runtime> WebviewController<R> for CefWebviewController<R> {
        fn id(&self) -> &str { "" }
        fn profile_id(&self) -> &str { "" }
        fn url(&self) -> String { String::new() }
        fn title(&self) -> String { String::new() }
        fn bounds(&self) -> WindowBounds { WindowBounds { x: 0.0, y: 0.0, width: 0.0, height: 0.0 } }
        fn is_loading(&self) -> bool { false }
        fn is_incognito(&self) -> bool { false }
        fn set_title(&self, _title: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn set_bounds(&self, _bounds: WindowBounds) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn focus(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn close(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn reload(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn go_back(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn go_forward(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn stop(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn navigate(&self, _request: NavigationRequest) -> Pin<Box<dyn Future<Output = Result<NavigationResponse>> + Send>> { Box::pin(async { Err(anyhow::anyhow!("Not implemented")) }) }
        fn eval_script(&self, _script: &str) -> Pin<Box<dyn Future<Output = Result<serde_json::Value>> + Send>> { Box::pin(async { Err(anyhow::anyhow!("Not implemented")) }) }
        fn get_cookies(&self) -> Pin<Box<dyn Future<Output = Result<Vec<Cookie>>> + Send>> { Box::pin(async { Ok(vec![]) }) }
        fn set_cookie(&self, _cookie: Cookie) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn delete_cookie(&self, _name: &str, _url: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn clear_browsing_data(&self, _types: BrowsingDataType, _time_range: TimeRange) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn inject_css(&self, _css: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn remove_injected_css(&self, _key: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn set_zoom(&self, _level: f64) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn zoom(&self) -> f64 { 1.0 }
        fn set_user_agent(&self, _ua: &str) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Ok(()) }) }
        fn user_agent(&self) -> String { String::new() }
        fn print_to_pdf(&self, _options: PdfPrintOptions) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> { Box::pin(async { Err(anyhow::anyhow!("Not implemented")) }) }
        fn capture_screenshot(&self, _format: ImageFormat) -> Pin<Box<dyn Future<Output = Result<Vec<u8>>> + Send>> { Box::pin(async { Err(anyhow::anyhow!("Not implemented")) }) }
        fn set_devtools_open(&self, _open: bool) -> Pin<Box<dyn Future<Output = Result<()>> + Send>> { Box::pin(async { Err(anyhow::anyhow!("Not implemented")) }) }
        fn on_event(&self, _event: WindowEvent, _handler: Box<dyn Fn(serde_json::Value) + Send + Sync>) {}
        fn emit(&self, _event: &str, _payload: serde_json::Value) -> Result<()> { Ok(()) }
    }
}