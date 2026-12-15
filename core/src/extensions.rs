//! Native WebView2 Chromium extension & Avello built-in plugin manager.
//!
//! Supports:
//! - Unpacked Chromium MV2/MV3 extension directories (`manifest.json`)
//! - Packaged `.zip` and `.crx` (CRX2/CRX3) extension archives
//! - Importing extensions from Chrome, Edge, Opera, Opera GX, Brave, Vivaldi, Yandex
//! - Curated 1-click built-in Avello plugins (Dark Reader, Cookie Decliner, JSON Viewer, PiP Boost, Scroll Top)

use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context};
use base64::Engine as _;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::{debug, info, warn};
use zip::ZipArchive;

use crate::config::avello_project_dirs;
use crate::userscripts::url_matches_pattern;
use crate::Result as CrateResult;

/// Installed extension or built-in plugin record persisted in `extensions.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserExtensionRecord {
    /// Unique Avello extension identifier.
    pub id: String,
    /// Native WebView2 runtime extension ID (populated once mounted into profile).
    #[serde(default)]
    pub webview2_id: Option<String>,
    /// Display name.
    pub name: String,
    /// Semantic version string.
    pub version: String,
    /// Human-readable description.
    #[serde(default)]
    pub description: String,
    /// Whether the extension is active.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Kind: `"chromium_extension"` or `"avello_plugin"`.
    #[serde(default = "default_kind")]
    pub kind: String,
    /// Origin label (`"unpacked"`, `"archive"`, `"builtin"`, `"chrome"`, `"edge"`, etc.).
    #[serde(default = "default_source")]
    pub source: String,
    /// Local unpacked folder path (for Chromium/WebView2 extensions).
    #[serde(default)]
    pub install_path: String,
    /// Requested permissions list.
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Host permissions / match patterns.
    #[serde(default)]
    pub host_permissions: Vec<String>,
    /// Manifest version (`2` or `3` for Chromium, `1` for Avello plugins).
    #[serde(default = "default_mv")]
    pub manifest_version: u8,
    /// Optional popup HTML path relative to extension root.
    #[serde(default)]
    pub popup_page: Option<String>,
    /// Optional options HTML path relative to extension root.
    #[serde(default)]
    pub options_page: Option<String>,
    /// Cached base64 data URI icon.
    #[serde(default)]
    pub icon_data_url: Option<String>,
    /// Optional inline JS for `"avello_plugin"`.
    #[serde(default)]
    pub plugin_js: Option<String>,
    /// Optional inline CSS for `"avello_plugin"`.
    #[serde(default)]
    pub plugin_css: Option<String>,
    /// URL match patterns for `"avello_plugin"`.
    #[serde(default = "default_all_urls")]
    pub matches: Vec<String>,
    /// Installation timestamp in Unix milliseconds.
    #[serde(default)]
    pub installed_at: u64,
}

/// Built-in plugin catalog entry presented in the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinPluginCatalogEntry {
    /// Plugin identifier.
    pub id: String,
    /// Display title.
    pub name: String,
    /// Version string.
    pub version: String,
    /// Short summary.
    pub description: String,
    /// Category tag (`"Appearance"`, `"Privacy"`, `"Developer"`, `"Media"`, `"Navigation"`).
    pub category: String,
    /// Font Awesome icon class.
    pub icon_class: String,
    /// Whether this plugin is currently installed.
    pub installed: bool,
    /// Whether this plugin is currently enabled.
    pub enabled: bool,
}

/// Discovered external browser extension ready for 1-click import into Avello.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredBrowserExtension {
    /// Source browser ID (`"chrome"`, `"edge"`, `"opera"`, etc.).
    pub browser_id: String,
    /// Source browser display name.
    pub browser_name: String,
    /// Source browser profile label.
    pub profile_name: String,
    /// Original extension folder ID.
    pub external_id: String,
    /// Resolved display name.
    pub name: String,
    /// Extension version.
    pub version: String,
    /// Extension description.
    pub description: String,
    /// Path to unpacked extension root containing `manifest.json`.
    pub path: String,
    /// Optional cached icon data URI.
    pub icon_data_url: Option<String>,
    /// Requested permissions.
    pub permissions: Vec<String>,
}

/// A parsed Google Chrome Web Store extension entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromeStoreItem {
    /// 32-character Chrome Web Store extension ID.
    pub id: String,
    /// Localized extension title.
    pub name: String,
    /// Localized short description.
    pub description: String,
    /// Manifest version string if present in catalog metadata.
    pub version: String,
    /// Store icon URL.
    pub icon_url: String,
    /// Optional promotional thumbnail URL.
    pub banner_url: String,
    /// Average store rating (0.0..5.0).
    pub rating: f64,
    /// Number of user ratings.
    pub rating_count: u64,
    /// Human-readable user count label.
    pub users_label: String,
    /// Localized store category name.
    pub category: String,
    /// Direct Chrome Web Store page URL.
    pub store_url: String,
    /// Developer / homepage URL when available.
    pub author_url: String,
    /// Whether already installed in Avello.
    pub installed: bool,
    /// Whether currently enabled in Avello.
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

fn default_kind() -> String {
    "chromium_extension".to_string()
}

fn default_source() -> String {
    "unpacked".to_string()
}

fn default_mv() -> u8 {
    3
}

fn default_all_urls() -> Vec<String> {
    vec!["*://*/*".to_string()]
}

struct BuiltinPluginDef {
    id: &'static str,
    name: &'static str,
    version: &'static str,
    description: &'static str,
    category: &'static str,
    icon_class: &'static str,
    css: &'static str,
    js: &'static str,
}

const BUILTIN_PLUGINS: &[BuiltinPluginDef] = &[
    BuiltinPluginDef {
        id: "avello-dark-reader",
        name: "Dark Reader Vision",
        version: "1.2.0",
        description: "Мягкая ночная адаптация светлых сайтов и снижение яркости без искажения фото и видео.",
        category: "Внешний вид",
        icon_class: "fa-solid fa-moon",
        css: "html.avello-dark-reader { filter: invert(0.9) hue-rotate(180deg); background: #0e1118 !important; } html.avello-dark-reader img, html.avello-dark-reader video, html.avello-dark-reader picture, html.avello-dark-reader canvas, html.avello-dark-reader svg { filter: invert(1) hue-rotate(180deg) !important; }",
        js: "(() => { if (!document.documentElement.classList.contains('avello-dark-reader')) { const bg = getComputedStyle(document.body || document.documentElement).backgroundColor; const m = bg && bg.match(/rgba?\\((\\d+),\\s*(\\d+),\\s*(\\d+)/); const lum = m ? (0.299*+m[1] + 0.587*+m[2] + 0.114*+m[3]) : 255; if (lum > 140) document.documentElement.classList.add('avello-dark-reader'); } })();",
    },
    BuiltinPluginDef {
        id: "avello-cookie-autoclean",
        name: "Cookie Banner Auto-Dismiss",
        version: "1.1.0",
        description: "Автоматически скрывает и отклоняет навязчивые баннеры согласия на cookies (GDPR).",
        category: "Приватность",
        icon_class: "fa-solid fa-cookie-bite",
        css: "[id*='cookie-banner' i], [class*='cookie-banner' i], [id*='onetrust-banner' i], #CybotCookiebotDialog, .fc-consent-root { display: none !important; opacity: 0 !important; pointer-events: none !important; }",
        js: "(() => { const sels = ['button[id*=\"reject\" i]', 'button[class*=\"reject\" i]', 'button[aria-label*=\"reject\" i]', 'button[id*=\"decline\" i]', '#onetrust-reject-all-handler', '.fc-cta-do-not-consent']; for (const s of sels) { const btn = document.querySelector(s); if (btn && btn instanceof HTMLElement) { btn.click(); break; } } })();",
    },
    BuiltinPluginDef {
        id: "avello-json-viewer",
        name: "JSON & API Formatter",
        version: "1.0.4",
        description: "Автоматически форматирует сырые JSON-ответы API в удобную тёмную подсветку VisionOS.",
        category: "Разработка",
        icon_class: "fa-solid fa-brackets-curly",
        css: ".avello-json-pre { font-family: ui-monospace, Consolas, monospace; font-size: 13px; line-height: 1.55; padding: 24px; margin: 0; background: #0b0f19; color: #e2e8f0; min-height: 100vh; white-space: pre-wrap; word-break: break-word; }",
        js: "(() => { if (document.contentType === 'application/json' || (document.body && document.body.children.length === 1 && document.body.firstElementChild?.tagName === 'PRE')) { const pre = document.body.firstElementChild || document.body; try { const parsed = JSON.parse(pre.textContent || ''); const out = document.createElement('pre'); out.className = 'avello-json-pre'; out.textContent = JSON.stringify(parsed, null, 2); document.body.innerHTML = ''; document.body.appendChild(out); } catch(_) {} } })();",
    },
    BuiltinPluginDef {
        id: "avello-pip-boost",
        name: "Media PiP & Speed+",
        version: "1.3.0",
        description: "Горячие клавиши [ и ] для скорости видео (0.5x–3x) и P для режима «Картинка в картинке».",
        category: "Медиа",
        icon_class: "fa-solid fa-photo-film",
        css: "",
        js: "(() => { if (window.__AVELLO_PIP_BOUND) return; window.__AVELLO_PIP_BOUND = true; window.addEventListener('keydown', (e) => { const tag = (e.target && e.target.tagName) || ''; if (tag === 'INPUT' || tag === 'TEXTAREA' || (e.target && e.target.isContentEditable)) return; const v = document.querySelector('video'); if (!v) return; if (e.key === ']') { v.playbackRate = Math.min(3, Math.round((v.playbackRate + 0.25)*100)/100); } else if (e.key === '[') { v.playbackRate = Math.max(0.5, Math.round((v.playbackRate - 0.25)*100)/100); } else if (e.key.toLowerCase() === 'p' && e.altKey && document.pictureInPictureEnabled) { if (document.pictureInPictureElement) document.exitPictureInPicture().catch(()=>{}); else v.requestPictureInPicture().catch(()=>{}); } }); })();",
    },
    BuiltinPluginDef {
        id: "avello-scroll-top",
        name: "Spatial Quick Top",
        version: "1.0.2",
        description: "Парящая стеклянная кнопка «Наверх» при прокрутке длинных статей и лент.",
        category: "Навигация",
        icon_class: "fa-solid fa-arrow-up",
        css: "#avello-scroll-top-btn { position: fixed; right: 20px; bottom: 20px; z-index: 2147483640; width: 42px; height: 42px; border-radius: 999px; border: 1px solid rgba(255,255,255,0.28); background: rgba(15,23,42,0.72); color: #f8fafc; backdrop-filter: blur(14px); cursor: pointer; display: none; align-items: center; justify-content: center; box-shadow: 0 8px 24px rgba(0,0,0,0.4); font-size: 16px; transition: transform .18s ease, opacity .18s ease; } #avello-scroll-top-btn:hover { transform: translateY(-2px) scale(1.06); }",
        js: "(() => { if (document.getElementById('avello-scroll-top-btn') || !document.body) return; const btn = document.createElement('button'); btn.id = 'avello-scroll-top-btn'; btn.textContent = '↑'; btn.title = 'Наверх (Avello)'; btn.onclick = () => window.scrollTo({ top: 0, behavior: 'smooth' }); document.body.appendChild(btn); window.addEventListener('scroll', () => { btn.style.display = window.scrollY > 420 ? 'flex' : 'none'; }, { passive: true }); })();",
    },
];

/// Manages native WebView2 Chromium extensions and Avello built-in plugins.
#[derive(Debug)]
pub struct ExtensionManager {
    extensions: DashMap<String, BrowserExtensionRecord>,
    base_dir: PathBuf,
    store_path: PathBuf,
}

impl ExtensionManager {
    /// Load persisted extensions from `Avello/data/extensions/extensions.json`.
    pub async fn new() -> Self {
        let base_dir = avello_project_dirs()
            .map(|d| d.data_dir().join("extensions"))
            .unwrap_or_else(|_| std::env::temp_dir().join("avello-extensions"));
        let store_path = base_dir.join("extensions.json");

        let extensions = DashMap::new();
        if let Ok(raw) = fs::read_to_string(&store_path).await {
            if let Ok(list) = serde_json::from_str::<Vec<BrowserExtensionRecord>>(&raw) {
                for item in list {
                    extensions.insert(item.id.clone(), item);
                }
            }
        }
        Self {
            extensions,
            base_dir,
            store_path,
        }
    }

    /// Base folder where unpacked extensions are stored.
    pub fn extensions_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Return all installed extensions and plugins sorted newest-first.
    pub fn list(&self) -> Vec<BrowserExtensionRecord> {
        let mut all: Vec<BrowserExtensionRecord> =
            self.extensions.iter().map(|e| e.value().clone()).collect();
        all.sort_by(|a, b| b.installed_at.cmp(&a.installed_at));
        all
    }

    /// Return enabled native Chromium extensions `(id, install_path, enabled)`.
    pub fn enabled_chromium_extensions(&self) -> Vec<BrowserExtensionRecord> {
        self.extensions
            .iter()
            .filter(|e| {
                let v = e.value();
                v.kind == "chromium_extension" && v.enabled && !v.install_path.is_empty()
            })
            .map(|e| e.value().clone())
            .collect()
    }

    /// Return a single extension by Avello ID.
    pub fn get(&self, id: &str) -> Option<BrowserExtensionRecord> {
        self.extensions.get(id).map(|e| e.value().clone())
    }

    /// Record the runtime WebView2 extension ID assigned by `AddBrowserExtension`.
    pub async fn set_webview2_id(&self, id: &str, webview2_id: String) {
        let changed = if let Some(mut item) = self.extensions.get_mut(id) {
            if item.webview2_id.as_deref() != Some(&webview2_id) {
                item.webview2_id = Some(webview2_id);
                true
            } else {
                false
            }
        } else {
            false
        };
        if changed {
            let _ = self.save().await;
        }
    }

    /// Return the curated built-in Avello plugins catalog with installation status.
    pub fn builtin_catalog(&self) -> Vec<BuiltinPluginCatalogEntry> {
        BUILTIN_PLUGINS
            .iter()
            .map(|def| {
                let existing = self.extensions.get(def.id).map(|e| e.value().clone());
                BuiltinPluginCatalogEntry {
                    id: def.id.to_string(),
                    name: def.name.to_string(),
                    version: def.version.to_string(),
                    description: def.description.to_string(),
                    category: def.category.to_string(),
                    icon_class: def.icon_class.to_string(),
                    installed: existing.is_some(),
                    enabled: existing.map(|e| e.enabled).unwrap_or(false),
                }
            })
            .collect()
    }

    /// Install or enable a built-in Avello plugin by ID.
    pub async fn install_builtin(&self, plugin_id: &str) -> CrateResult<BrowserExtensionRecord> {
        let def = BUILTIN_PLUGINS
            .iter()
            .find(|p| p.id == plugin_id)
            .ok_or_else(|| anyhow!("Unknown built-in plugin: {}", plugin_id))?;

        let record = BrowserExtensionRecord {
            id: def.id.to_string(),
            webview2_id: None,
            name: def.name.to_string(),
            version: def.version.to_string(),
            description: def.description.to_string(),
            enabled: true,
            kind: "avello_plugin".to_string(),
            source: "builtin".to_string(),
            install_path: String::new(),
            permissions: vec!["activeTab".to_string(), "scripting".to_string()],
            host_permissions: default_all_urls(),
            manifest_version: 3,
            popup_page: None,
            options_page: None,
            icon_data_url: None,
            plugin_js: Some(def.js.to_string()),
            plugin_css: if def.css.is_empty() {
                None
            } else {
                Some(def.css.to_string())
            },
            matches: default_all_urls(),
            installed_at: now_ms(),
        };
        self.extensions.insert(record.id.clone(), record.clone());
        self.save().await?;
        info!("Installed built-in Avello plugin: {}", record.name);
        Ok(record)
    }

    /// Install an unpacked Chromium/Edge extension from a folder containing `manifest.json`.
    pub async fn install_from_folder(
        &self,
        src_dir: &Path,
        source: &str,
    ) -> CrateResult<BrowserExtensionRecord> {
        if !src_dir.is_dir() {
            return Err(anyhow!("Directory does not exist: {}", src_dir.display()));
        }
        let manifest_path = src_dir.join("manifest.json");
        if !manifest_path.is_file() {
            return Err(anyhow!(
                "manifest.json not found in {}",
                src_dir.display()
            ));
        }

        let parsed = parse_chromium_manifest(src_dir)?;
        let ext_id = format!(
            "ext-{}",
            uuid::Uuid::new_v4().to_string().split('-').next().unwrap_or("item")
        );
        let dest_dir = self.base_dir.join(&ext_id);
        copy_dir_recursive(src_dir, &dest_dir).await?;

        let record = BrowserExtensionRecord {
            id: ext_id,
            webview2_id: None,
            name: parsed.name,
            version: parsed.version,
            description: parsed.description,
            enabled: true,
            kind: "chromium_extension".to_string(),
            source: source.to_string(),
            install_path: dest_dir.to_string_lossy().to_string(),
            permissions: parsed.permissions,
            host_permissions: parsed.host_permissions,
            manifest_version: parsed.manifest_version,
            popup_page: parsed.popup_page,
            options_page: parsed.options_page,
            icon_data_url: parsed.icon_data_url,
            plugin_js: None,
            plugin_css: None,
            matches: default_all_urls(),
            installed_at: now_ms(),
        };

        self.extensions.insert(record.id.clone(), record.clone());
        self.save().await?;
        info!("Installed Chromium extension '{}' from {}", record.name, src_dir.display());
        Ok(record)
    }

    /// Install an extension from a `.zip` or `.crx` archive file.
    pub async fn install_from_archive(&self, archive_path: &Path) -> CrateResult<BrowserExtensionRecord> {
        self.install_from_archive_with_source(archive_path, "archive").await
    }

    /// Install an extension from a `.zip` or `.crx` archive file with an explicit source tag.
    pub async fn install_from_archive_with_source(
        &self,
        archive_path: &Path,
        source: &str,
    ) -> CrateResult<BrowserExtensionRecord> {
        if !archive_path.is_file() {
            return Err(anyhow!("Archive file not found: {}", archive_path.display()));
        }
        let bytes = fs::read(archive_path)
            .await
            .context("Failed to read extension archive")?;

        let zip_slice = extract_zip_slice(&bytes)
            .ok_or_else(|| anyhow!("Unsupported or invalid ZIP/CRX archive"))?;

        let temp_dir = std::env::temp_dir().join(format!("avello-ext-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;

        let unpack_res = (|| -> CrateResult<PathBuf> {
            let mut archive = ZipArchive::new(Cursor::new(zip_slice))
                .context("Failed to open ZIP/CRX payload")?;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i)?;
                let entry_name = entry
                    .name()
                    .map_err(|e| anyhow!("Invalid archive entry name: {}", e))?
                    .to_string();
                let rel_path = sanitize_zip_path(&entry_name)
                    .ok_or_else(|| anyhow!("Unsafe archive path: {}", entry_name))?;
                let out_path = temp_dir.join(&rel_path);
                if entry.is_dir() {
                    std::fs::create_dir_all(&out_path)?;
                } else {
                    if let Some(parent) = out_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    let mut out_file = std::fs::File::create(&out_path)?;
                    let mut buf = Vec::new();
                    entry.read_to_end(&mut buf)?;
                    std::io::Write::write_all(&mut out_file, &buf)?;
                }
            }
            find_manifest_root(&temp_dir)
                .ok_or_else(|| anyhow!("manifest.json not found inside extension archive"))
        })();

        let manifest_root = match unpack_res {
            Ok(root) => root,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&temp_dir);
                return Err(e);
            }
        };

        let result = self.install_from_folder(&manifest_root, source).await;
        let _ = std::fs::remove_dir_all(&temp_dir);
        result
    }

    /// Build immediate JS/CSS runner payload for a single installed `avello_plugin`.
    pub fn build_plugin_script_by_id(&self, id: &str) -> Option<String> {
        let entry = self.extensions.get(id)?;
        let ext = entry.value();
        if ext.kind != "avello_plugin" {
            return None;
        }
        format_plugin_snippet(ext)
    }

    /// Search or browse Chrome Web Store directly and mark already-installed items.
    pub async fn browse_chrome_web_store(
        &self,
        query: Option<&str>,
        category: Option<&str>,
    ) -> CrateResult<Vec<ChromeStoreItem>> {
        let q = query.unwrap_or("").trim();
        let url = if !q.is_empty() {
            if let Some(ext_id) = extract_chrome_extension_id(q) {
                format!("https://chromewebstore.google.com/detail/{}?hl=ru", ext_id)
            } else {
                let encoded = url::form_urlencoded::byte_serialize(q.as_bytes()).collect::<String>();
                format!("https://chromewebstore.google.com/search/{}?hl=ru", encoded)
            }
        } else {
            match category.unwrap_or("popular") {
                "privacy" => "https://chromewebstore.google.com/category/ext/12-privacy?hl=ru".to_string(),
                "productivity" => "https://chromewebstore.google.com/category/ext/7-productivity?hl=ru".to_string(),
                "developer" => "https://chromewebstore.google.com/category/ext/11-web-development?hl=ru".to_string(),
                "accessibility" => "https://chromewebstore.google.com/search/dark%20reader?hl=ru".to_string(),
                _ => "https://chromewebstore.google.com/category/extensions?hl=ru".to_string(),
            }
        };

        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(18))
            .build()?;

        let html = client
            .get(&url)
            .header("Accept-Language", "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7")
            .send()
            .await
            .context("Не удалось подключиться к Chrome Web Store")?
            .error_for_status()
            .context("Chrome Web Store вернул ошибку HTTP")?
            .text()
            .await?;

        let mut items = parse_cws_af_init_items(&html);
        if items.is_empty() {
            items = parse_cws_fallback_links(&html);
        }

        let installed_list = self.list();
        for item in &mut items {
            let source_tag = format!("cws:{}", item.id);
            if let Some(rec) = installed_list.iter().find(|r| {
                r.source == source_tag || (!item.name.is_empty() && r.name.eq_ignore_ascii_case(&item.name))
            }) {
                item.installed = true;
                item.enabled = rec.enabled;
            }
        }
        items.truncate(36);
        Ok(items)
    }

    /// Download a `.crx` package directly from Google Chrome Web Store and install it into Avello.
    pub async fn install_from_chrome_web_store(&self, id_or_url: &str) -> CrateResult<BrowserExtensionRecord> {
        let ext_id = extract_chrome_extension_id(id_or_url)
            .ok_or_else(|| anyhow!("Укажите корректный ID или ссылку Chrome Web Store"))?;

        let crx_url = format!(
            "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=131.0.6778.205&acceptformat=crx2,crx3&x=id%3D{}%26installsource%3Dondemand%26uc",
            ext_id
        );

        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(45))
            .build()?;

        let resp = client
            .get(&crx_url)
            .send()
            .await
            .context("Не удалось скачать расширение из Google Chrome Web Store")?;

        if !resp.status().is_success() {
            return Err(anyhow!(
                "Google Chrome Web Store отклонил загрузку ({}) — расширение может быть недоступно как CRX",
                resp.status()
            ));
        }

        let bytes = resp.bytes().await?;
        if bytes.is_empty() || extract_zip_slice(&bytes).is_none() {
            return Err(anyhow!(
                "Получен некорректный пакет расширения ({} байт)",
                bytes.len()
            ));
        }

        let tmp = std::env::temp_dir().join(format!("avello-cws-{}-{}.crx", ext_id, uuid::Uuid::new_v4()));
        fs::write(&tmp, &bytes).await?;
        let res = self
            .install_from_archive_with_source(&tmp, &format!("cws:{}", ext_id))
            .await;
        let _ = fs::remove_file(&tmp).await;
        res
    }

    /// Enable or disable an extension/plugin by ID.
    pub async fn toggle(&self, id: &str, enabled: bool) -> CrateResult<Option<BrowserExtensionRecord>> {
        let updated = if let Some(mut entry) = self.extensions.get_mut(id) {
            entry.enabled = enabled;
            Some(entry.clone())
        } else {
            None
        };
        if updated.is_some() {
            self.save().await?;
        }
        Ok(updated)
    }

    /// Remove an extension/plugin and delete its unpacked directory if managed by Avello.
    pub async fn remove(&self, id: &str) -> CrateResult<Option<BrowserExtensionRecord>> {
        let removed = self.extensions.remove(id).map(|(_, v)| v);
        if let Some(ref ext) = removed {
            if !ext.install_path.is_empty() {
                let path = PathBuf::from(&ext.install_path);
                if path.starts_with(&self.base_dir) && path.exists() {
                    if let Err(e) = fs::remove_dir_all(&path).await {
                        warn!("Failed to remove extension folder {}: {}", path.display(), e);
                    }
                }
            }
            self.save().await?;
        }
        Ok(removed)
    }

    /// Collect combined JS/CSS injection script for enabled `"avello_plugin"` items matching `url`.
    pub fn matching_plugin_js_for_url(&self, url: &str) -> Option<String> {
        let chunks: Vec<String> = self
            .extensions
            .iter()
            .filter(|e| {
                let ext = e.value();
                ext.enabled
                    && ext.kind == "avello_plugin"
                    && ext.matches.iter().any(|pat| url_matches_pattern(url, pat))
            })
            .filter_map(|e| format_plugin_snippet(e.value()))
            .collect();

        if chunks.is_empty() {
            None
        } else {
            Some(chunks.join("\n"))
        }
    }

    /// Scan Chrome, Edge, Opera, Opera GX, Brave, Vivaldi, and Yandex extension folders on this PC.
    pub fn discover_external_browser_extensions(&self) -> Vec<DiscoveredBrowserExtension> {
        let mut results = Vec::new();
        for (browser_id, browser_name, profile_name, ext_root) in external_extension_roots() {
            let Ok(entries) = std::fs::read_dir(&ext_root) else {
                continue;
            };
            for entry in entries.flatten() {
                let ext_dir = entry.path();
                if !ext_dir.is_dir() {
                    continue;
                }
                let external_id = entry.file_name().to_string_lossy().to_string();
                let Ok(versions) = std::fs::read_dir(&ext_dir) else {
                    continue;
                };
                let mut best_ver_dir: Option<PathBuf> = None;
                let mut best_name = String::new();
                for v_entry in versions.flatten() {
                    let vp = v_entry.path();
                    if vp.join("manifest.json").is_file() {
                        let vname = v_entry.file_name().to_string_lossy().to_string();
                        if best_ver_dir.is_none() || vname > best_name {
                            best_name = vname;
                            best_ver_dir = Some(vp);
                        }
                    }
                }
                let Some(ver_dir) = best_ver_dir else {
                    continue;
                };
                if let Ok(parsed) = parse_chromium_manifest(&ver_dir) {
                    debug!(
                        "Discovered external extension '{}' ({}) from {}",
                        parsed.name, parsed.version, browser_name
                    );
                    results.push(DiscoveredBrowserExtension {
                        browser_id: browser_id.clone(),
                        browser_name: browser_name.clone(),
                        profile_name: profile_name.clone(),
                        external_id,
                        name: parsed.name,
                        version: parsed.version,
                        description: parsed.description,
                        path: ver_dir.to_string_lossy().to_string(),
                        icon_data_url: parsed.icon_data_url,
                        permissions: parsed.permissions,
                    });
                }
            }
        }
        results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        results
    }

    async fn save(&self) -> CrateResult<()> {
        fs::create_dir_all(&self.base_dir).await?;
        let json = serde_json::to_string_pretty(&self.list())?;
        fs::write(&self.store_path, json).await?;
        Ok(())
    }
}

struct ParsedManifest {
    name: String,
    version: String,
    description: String,
    manifest_version: u8,
    permissions: Vec<String>,
    host_permissions: Vec<String>,
    popup_page: Option<String>,
    options_page: Option<String>,
    icon_data_url: Option<String>,
}

fn parse_chromium_manifest(ext_dir: &Path) -> CrateResult<ParsedManifest> {
    let manifest_raw = std::fs::read_to_string(ext_dir.join("manifest.json"))
        .context("Failed to read manifest.json")?;
    let val: serde_json::Value =
        serde_json::from_str(&manifest_raw).context("Invalid manifest.json")?;

    let default_locale = val
        .get("default_locale")
        .and_then(|v| v.as_str())
        .unwrap_or("en");

    let raw_name = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Unnamed Extension");
    let raw_desc = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0.0")
        .to_string();
    let manifest_version = val
        .get("manifest_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(3) as u8;

    let name = resolve_i18n_msg(ext_dir, default_locale, raw_name);
    let description = resolve_i18n_msg(ext_dir, default_locale, raw_desc);

    let permissions = val
        .get("permissions")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let host_permissions = val
        .get("host_permissions")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let popup_page = val
        .get("action")
        .or_else(|| val.get("browser_action"))
        .or_else(|| val.get("page_action"))
        .and_then(|a| a.get("default_popup"))
        .and_then(|p| p.as_str())
        .map(str::to_string);

    let options_page = val
        .get("options_ui")
        .and_then(|o| o.get("page"))
        .or_else(|| val.get("options_page"))
        .and_then(|p| p.as_str())
        .map(str::to_string);

    let icon_data_url = load_best_icon(ext_dir, &val);

    Ok(ParsedManifest {
        name,
        version,
        description,
        manifest_version,
        permissions,
        host_permissions,
        popup_page,
        options_page,
        icon_data_url,
    })
}

fn resolve_i18n_msg(ext_dir: &Path, default_locale: &str, input: &str) -> String {
    let trimmed = input.trim();
    if !(trimmed.starts_with("__MSG_") && trimmed.ends_with("__")) {
        return trimmed.to_string();
    }
    let key = &trimmed[6..trimmed.len() - 2];
    for locale in ["ru", default_locale, "en", "en_US"] {
        let msg_path = ext_dir.join("_locales").join(locale).join("messages.json");
        if let Ok(raw) = std::fs::read_to_string(&msg_path) {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(msg) = json
                    .get(key)
                    .or_else(|| {
                        json.as_object().and_then(|m| {
                            m.iter()
                                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                                .map(|(_, v)| v)
                        })
                    })
                    .and_then(|v| v.get("message"))
                    .and_then(|m| m.as_str())
                {
                    return msg.to_string();
                }
            }
        }
    }
    trimmed.to_string()
}

fn load_best_icon(ext_dir: &Path, manifest: &serde_json::Value) -> Option<String> {
    let icons_obj = manifest
        .get("icons")
        .or_else(|| manifest.get("action").and_then(|a| a.get("default_icon")))
        .or_else(|| manifest.get("browser_action").and_then(|a| a.get("default_icon")));

    let rel_path = match icons_obj {
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        Some(serde_json::Value::Object(map)) => {
            ["128", "64", "48", "32", "16"]
                .iter()
                .find_map(|size| map.get(*size).and_then(|v| v.as_str()).map(str::to_string))
                .or_else(|| map.values().find_map(|v| v.as_str().map(str::to_string)))
        }
        _ => None,
    }?;

    let clean_rel = rel_path.trim_start_matches('/');
    let icon_path = ext_dir.join(clean_rel);
    let bytes = std::fs::read(&icon_path).ok()?;
    if bytes.len() > 512 * 1024 {
        return None;
    }
    let ext = icon_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        _ => "image/png",
    };
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{};base64,{}", mime, b64))
}

fn format_plugin_snippet(ext: &BrowserExtensionRecord) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(ref css) = ext.plugin_css {
        if !css.trim().is_empty() {
            let css_json = serde_json::to_string(css).ok()?;
            let style_id = format!("avello-plugin-css-{}", ext.id);
            parts.push(format!(
                "if (!document.getElementById('{style_id}')) {{ const st = document.createElement('style'); st.id = '{style_id}'; st.textContent = {css_json}; (document.head || document.documentElement).appendChild(st); }}"
            ));
        }
    }
    if let Some(ref js) = ext.plugin_js {
        if !js.trim().is_empty() {
            parts.push(js.clone());
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!(
            "try {{\n{}\n}} catch (err) {{ console.error('[Avello Plugin: {}]', err); }}",
            parts.join("\n"),
            ext.name.replace('\'', "")
        ))
    }
}

fn is_chrome_ext_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'a'..=b'p'))
}

/// Extract a 32-character Chrome Web Store extension ID (`a`..`p`) from raw ID or URL.
pub fn extract_chrome_extension_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if is_chrome_ext_id(trimmed) {
        return Some(trimmed.to_string());
    }
    for segment in trimmed.split(|c: char| !c.is_ascii_alphanumeric()) {
        if is_chrome_ext_id(segment) {
            return Some(segment.to_string());
        }
    }
    None
}

/// Parse Chrome Web Store SSR `AF_initDataCallback` payload into structured items.
pub fn parse_cws_af_init_items(html: &str) -> Vec<ChromeStoreItem> {
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for key in ["key: 'ds:1'", "key: 'ds:0'"] {
        let Some(pos) = html.find(key) else { continue };
        let after_key = &html[pos..];
        let Some(data_rel) = after_key.find("data:") else { continue };
        let after_data = &after_key[data_rel + 5..];
        let Some(end_rel) = after_data.find(", sideChannel:") else { continue };
        let json_slice = after_data[..end_rel].trim();
        let Ok(root) = serde_json::from_str::<serde_json::Value>(json_slice) else {
            continue;
        };
        collect_cws_tuples(&root, &mut seen, &mut items);
    }

    items
}

fn collect_cws_tuples(
    val: &serde_json::Value,
    seen: &mut std::collections::HashSet<String>,
    out: &mut Vec<ChromeStoreItem>,
) {
    let Some(arr) = val.as_array() else { return };
    // Check if this array looks like a CWS catalog item tuple: [id32, iconUrl, title, rating, ...]
    if arr.len() >= 7 {
        if let (Some(id), Some(name)) = (arr[0].as_str(), arr[2].as_str()) {
            if is_chrome_ext_id(id) && !name.trim().is_empty() && seen.insert(id.to_string()) {
                let raw_icon = arr[1].as_str().unwrap_or("");
                let icon_url = if raw_icon.starts_with("http") && !raw_icon.contains('=') {
                    format!("{}=s128", raw_icon)
                } else {
                    raw_icon.to_string()
                };
                let rating = arr.get(3).and_then(|v| v.as_f64()).unwrap_or(0.0);
                let rating_count = arr.get(4).and_then(|v| v.as_u64()).unwrap_or(0);
                let banner_url = arr.get(5).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let description = arr.get(6).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let author_url = arr.get(7).and_then(|v| v.as_str()).unwrap_or("").to_string();

                let raw_cat = arr
                    .iter()
                    .filter_map(|v| v.as_array())
                    .find_map(|sub| sub.first().and_then(|s| s.as_str()))
                    .unwrap_or("");
                let category = map_cws_category(raw_cat);

                let users_num = arr
                    .iter()
                    .skip(8)
                    .filter_map(|v| v.as_u64())
                    .find(|&n| n >= 100)
                    .unwrap_or(0);
                let users_label = format_cws_users(users_num, rating_count);

                let version = arr
                    .iter()
                    .filter_map(|v| v.as_str())
                    .find(|s| s.contains("\"manifest_version\"") && s.contains("\"version\""))
                    .and_then(|m| serde_json::from_str::<serde_json::Value>(m).ok())
                    .and_then(|m| m.get("version").and_then(|v| v.as_str()).map(str::to_string))
                    .unwrap_or_else(|| "Latest".to_string());

                out.push(ChromeStoreItem {
                    id: id.to_string(),
                    name: name.to_string(),
                    description,
                    version,
                    icon_url,
                    banner_url,
                    rating: (rating * 10.0).round() / 10.0,
                    rating_count,
                    users_label,
                    category,
                    store_url: format!("https://chromewebstore.google.com/detail/{}", id),
                    author_url,
                    installed: false,
                    enabled: false,
                });
                return;
            }
        }
    }
    for child in arr {
        collect_cws_tuples(child, seen, out);
    }
}

fn parse_cws_fallback_links(html: &str) -> Vec<ChromeStoreItem> {
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rest = html;
    while let Some(pos) = rest.find("./detail/") {
        rest = &rest[pos + 9..];
        let end = rest.find('"').unwrap_or_else(|| rest.len().min(140));
        let path_part = &rest[..end];
        let parts: Vec<&str> = path_part.split('/').collect();
        if let Some(&maybe_id) = parts.last() {
            let clean_id = maybe_id.split('?').next().unwrap_or(maybe_id);
            if is_chrome_ext_id(clean_id) && seen.insert(clean_id.to_string()) {
                let slug = if parts.len() >= 2 { parts[parts.len() - 2] } else { clean_id };
                let title = slug.replace('-', " ");
                items.push(ChromeStoreItem {
                    id: clean_id.to_string(),
                    name: if title.is_empty() { clean_id.to_string() } else { title },
                    description: "Расширение из Chrome Web Store".to_string(),
                    version: "Latest".to_string(),
                    icon_url: String::new(),
                    banner_url: String::new(),
                    rating: 0.0,
                    rating_count: 0,
                    users_label: "Chrome Web Store".to_string(),
                    category: "Chrome Store".to_string(),
                    store_url: format!("https://chromewebstore.google.com/detail/{}", clean_id),
                    author_url: String::new(),
                    installed: false,
                    enabled: false,
                });
            }
        }
    }
    items
}

fn map_cws_category(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("privacy") || lower.contains("security") {
        "Приватность".to_string()
    } else if lower.contains("accessibility") {
        "Доступность".to_string()
    } else if lower.contains("developer") || lower.contains("web-development") {
        "Разработка".to_string()
    } else if lower.contains("workflow") || lower.contains("productivity") || lower.contains("tools") {
        "Продуктивность".to_string()
    } else if lower.contains("shopping") {
        "Покупки".to_string()
    } else {
        "Chrome Store".to_string()
    }
}

fn format_cws_users(users: u64, rating_count: u64) -> String {
    if users >= 1_000_000 {
        format!("{:.1}M+ пользователей", users as f64 / 1_000_000.0)
    } else if users >= 1_000 {
        format!("{}K+ пользователей", users / 1_000)
    } else if users > 0 {
        format!("{}+ пользователей", users)
    } else if rating_count > 0 {
        format!("{} оценок", rating_count)
    } else {
        "Chrome Web Store".to_string()
    }
}

fn extract_zip_slice(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return Some(bytes);
    }
    // CRX2 / CRX3 packages embed a standard ZIP stream starting at `PK\x03\x04`.
    if bytes.starts_with(b"Cr24") && bytes.len() >= 12 {
        let ver = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        if ver == 3 {
            let hdr_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let zip_start = 12usize.saturating_add(hdr_len);
            if zip_start + 4 <= bytes.len() && bytes[zip_start..].starts_with(b"PK\x03\x04") {
                return Some(&bytes[zip_start..]);
            }
        } else if ver == 2 && bytes.len() >= 16 {
            let pk_len = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
            let sig_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
            let zip_start = 16usize.saturating_add(pk_len).saturating_add(sig_len);
            if zip_start + 4 <= bytes.len() && bytes[zip_start..].starts_with(b"PK\x03\x04") {
                return Some(&bytes[zip_start..]);
            }
        }
        if let Some(pos) = bytes.windows(4).position(|w| w == b"PK\x03\x04") {
            return Some(&bytes[pos..]);
        }
    }
    None
}

fn sanitize_zip_path(name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in Path::new(name).components() {
        match comp {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn find_manifest_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("manifest.json").is_file() {
        return Some(dir.to_path_buf());
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join("manifest.json").is_file() {
            return Some(p);
        }
    }
    None
}

async fn copy_dir_recursive(src: &Path, dst: &Path) -> CrateResult<()> {
    let src_owned = src.to_path_buf();
    let dst_owned = dst.to_path_buf();
    tokio::task::spawn_blocking(move || copy_dir_sync(&src_owned, &dst_owned))
        .await
        .context("Copy task panicked")?
}

fn copy_dir_sync(src: &Path, dst: &Path) -> CrateResult<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_sync(&entry.path(), &target)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn external_extension_roots() -> Vec<(String, String, String, PathBuf)> {
    let mut roots = Vec::new();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);

    let mut candidates: Vec<(&str, &str, PathBuf)> = Vec::new();
    if let Some(ref l) = local {
        candidates.push(("chrome", "Google Chrome", l.join("Google\\Chrome\\User Data")));
        candidates.push(("edge", "Microsoft Edge", l.join("Microsoft\\Edge\\User Data")));
        candidates.push(("brave", "Brave", l.join("BraveSoftware\\Brave-Browser\\User Data")));
        candidates.push(("vivaldi", "Vivaldi", l.join("Vivaldi\\User Data")));
        candidates.push(("yandex", "Yandex Browser", l.join("Yandex\\YandexBrowser\\User Data")));
    }
    if let Some(ref r) = roaming {
        candidates.push(("opera", "Opera", r.join("Opera Software\\Opera Stable")));
        candidates.push(("opera_gx", "Opera GX", r.join("Opera Software\\Opera GX Stable")));
    }

    for (bid, bname, base) in candidates {
        if !base.is_dir() {
            continue;
        }
        // Single-profile Opera style (`Extensions` directly under base)
        let direct_ext = base.join("Extensions");
        if direct_ext.is_dir() {
            roots.push((
                bid.to_string(),
                bname.to_string(),
                "Default".to_string(),
                direct_ext,
            ));
        }
        // Multi-profile Chromium (`Default`, `Profile 1`, ...)
        if let Ok(entries) = std::fs::read_dir(&base) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let pname = entry.file_name().to_string_lossy().to_string();
                    if pname == "Default" || pname.starts_with("Profile ") {
                        let ext_dir = p.join("Extensions");
                        if ext_dir.is_dir() {
                            roots.push((bid.to_string(), bname.to_string(), pname, ext_dir));
                        }
                    }
                }
            }
        }
    }
    roots
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crx_zip_extraction() {
        let mut raw = Vec::from(&b"Cr24\x03\x00\x00\x00\x04\x00\x00\x00abcd"[..]);
        raw.extend_from_slice(b"PK\x03\x04payload");
        let extracted = extract_zip_slice(&raw).expect("CRX should find ZIP header");
        assert!(extracted.starts_with(b"PK\x03\x04"));
    }

    #[test]
    fn test_sanitize_zip_path_blocks_traversal() {
        assert!(sanitize_zip_path("../../evil.js").is_none());
        assert_eq!(
            sanitize_zip_path("manifest.json"),
            Some(PathBuf::from("manifest.json"))
        );
    }

    #[test]
    fn test_parse_manifest_with_locales() {
        let tmp = tempfile::tempdir().unwrap();
        let ext_dir = tmp.path();
        std::fs::create_dir_all(ext_dir.join("_locales/en")).unwrap();
        std::fs::write(
            ext_dir.join("_locales/en/messages.json"),
            r#"{"extName":{"message":"Sample Vision Addon"}}"#,
        )
        .unwrap();
        std::fs::write(
            ext_dir.join("manifest.json"),
            r#"{"manifest_version":3,"name":"__MSG_extName__","version":"2.1.0","default_locale":"en","permissions":["storage"]}"#,
        )
        .unwrap();

        let parsed = parse_chromium_manifest(ext_dir).unwrap();
        assert_eq!(parsed.name, "Sample Vision Addon");
        assert_eq!(parsed.version, "2.1.0");
        assert_eq!(parsed.permissions, vec!["storage"]);
    }

    #[test]
    fn test_cws_id_and_af_init_parser() {
        assert_eq!(
            extract_chrome_extension_id("https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh?hl=ru"),
            Some("eimadpbcbfnmbkopoojfekhnkhdbieeh".to_string())
        );
        let sample_html = r#"<script>AF_initDataCallback({key: 'ds:1', hash: '2', data:[[[["eimadpbcbfnmbkopoojfekhnkhdbieeh","https://lh3.googleusercontent.com/icon","Dark Reader",4.7,12000,"https://lh3.googleusercontent.com/banner","Тёмная тема","https://darkreader.org/",1,1,null,["make_chrome_yours/accessibility",null,20],1,1,5000000,"{\"manifest_version\":3,\"version\":\"4.9.10\"}"]]]], sideChannel: {}});</script>"#;
        let parsed = parse_cws_af_init_items(sample_html);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "Dark Reader");
        assert_eq!(parsed[0].version, "4.9.10");
        assert_eq!(parsed[0].category, "Доступность");
        assert_eq!(parsed[0].icon_url, "https://lh3.googleusercontent.com/icon=s128");
    }
}
