//! Cross-browser data detection, import, and export for Avello.
//!
//! Supports auto-detecting and importing from:
//! - Google Chrome, Microsoft Edge, Opera, Opera GX, Brave, Vivaldi, Yandex Browser
//! - Mozilla Firefox
//! - Standard Netscape HTML bookmarks and RFC-4180 password CSV files

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::anyhow;
use base64::Engine as _;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use serde::{Deserialize, Serialize};
use tracing::debug;

use crate::extensions::ExtensionManager;
use crate::vault::{PasswordVault, SavedPasswordEntry};
use crate::win_interop::{dpapi_unprotect, query_sqlite_copy};
use crate::Result as CrateResult;

/// Detected installed browser profile and its available data categories.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedBrowserProfile {
    /// Composite identifier (`"<browser_id>|<profile_dir>"`).
    pub id: String,
    /// Browser identifier (`"chrome"`, `"edge"`, `"opera"`, `"opera_gx"`, `"brave"`, `"vivaldi"`, `"yandex"`, `"firefox"`).
    pub browser_id: String,
    /// Human-readable browser name.
    pub browser_name: String,
    /// Underlying engine format (`"chromium"` or `"firefox"`).
    pub engine_kind: String,
    /// Profile display name.
    pub profile_name: String,
    /// Path to the profile folder on disk.
    pub profile_path: String,
    /// Path to Chromium `Local State` file (for key retrieval).
    pub local_state_path: Option<String>,
    /// Availability flags.
    pub has_bookmarks: bool,
    pub has_history: bool,
    pub has_passwords: bool,
    pub has_extensions: bool,
    /// Quick counts shown in the UI before importing.
    pub estimated_bookmarks: usize,
    pub estimated_history: usize,
    pub estimated_passwords: usize,
    pub estimated_extensions: usize,
}

/// Imported bookmark record returned to the UI for live merge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedBookmark {
    /// Bookmark title.
    pub title: String,
    /// Target URL.
    pub url: String,
    /// Creation timestamp (Unix ms).
    pub created_at: u64,
}

/// Imported history record returned to the UI for live merge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportedHistoryEntry {
    /// Page title.
    pub title: String,
    /// Page URL.
    pub url: String,
    /// Visit timestamp (Unix ms).
    pub visited_at: u64,
}

/// What categories to import from a browser profile.
#[derive(Debug, Clone, Deserialize)]
pub struct BrowserImportOptions {
    /// Detected profile ID or direct path.
    pub profile_id: String,
    /// Import bookmarks.
    #[serde(default = "default_true")]
    pub import_bookmarks: bool,
    /// Import browsing history.
    #[serde(default = "default_true")]
    pub import_history: bool,
    /// Import saved passwords into Avello Vault.
    #[serde(default = "default_true")]
    pub import_passwords: bool,
    /// Import installed extensions into Avello.
    #[serde(default)]
    pub import_extensions: bool,
}

fn default_true() -> bool {
    true
}

/// Result summary returned after importing from another browser.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserImportResult {
    /// Source browser name.
    pub browser_name: String,
    /// Source profile name.
    pub profile_name: String,
    /// Imported bookmarks ready for live merge.
    pub bookmarks: Vec<ImportedBookmark>,
    /// Imported history entries ready for live merge.
    pub history: Vec<ImportedHistoryEntry>,
    /// Number of newly imported passwords.
    pub passwords_imported: usize,
    /// Duplicate passwords skipped.
    pub passwords_skipped_duplicates: usize,
    /// Passwords protected by Chrome App-Bound Encryption (`v20`) requiring CSV export.
    pub passwords_app_bound_locked: usize,
    /// Number of newly imported extensions.
    pub extensions_imported: usize,
    /// Human-readable notices or warnings.
    pub warnings: Vec<String>,
}

/// Scan Windows user directories for installed Chrome, Edge, Opera, Opera GX, Brave, Vivaldi, Yandex, and Firefox profiles.
pub fn detect_installed_browsers() -> Vec<DetectedBrowserProfile> {
    let mut found = Vec::new();
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);

    let mut chromium_roots: Vec<(&str, &str, PathBuf, bool)> = Vec::new();
    if let Some(ref l) = local {
        chromium_roots.push(("chrome", "Google Chrome", l.join("Google\\Chrome\\User Data"), false));
        chromium_roots.push(("edge", "Microsoft Edge", l.join("Microsoft\\Edge\\User Data"), false));
        chromium_roots.push(("brave", "Brave", l.join("BraveSoftware\\Brave-Browser\\User Data"), false));
        chromium_roots.push(("vivaldi", "Vivaldi", l.join("Vivaldi\\User Data"), false));
        chromium_roots.push(("yandex", "Yandex Browser", l.join("Yandex\\YandexBrowser\\User Data"), false));
    }
    if let Some(ref r) = roaming {
        // Opera stores Bookmarks/History/Login Data directly inside Opera Stable
        chromium_roots.push(("opera", "Opera", r.join("Opera Software\\Opera Stable"), true));
        chromium_roots.push(("opera_gx", "Opera GX", r.join("Opera Software\\Opera GX Stable"), true));
    }

    for (browser_id, browser_name, root, single_profile) in chromium_roots {
        if !root.is_dir() {
            continue;
        }
        let local_state = root.join("Local State");
        let local_state_path = if local_state.is_file() {
            Some(local_state.to_string_lossy().to_string())
        } else {
            None
        };

        let mut profile_dirs: Vec<(String, PathBuf)> = Vec::new();
        if single_profile {
            profile_dirs.push(("Default".to_string(), root.clone()));
        } else if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    let pname = entry.file_name().to_string_lossy().to_string();
                    if pname == "Default"
                        || pname.starts_with("Profile ")
                        || p.join("Bookmarks").is_file()
                        || p.join("Login Data").is_file()
                    {
                        profile_dirs.push((pname, p));
                    }
                }
            }
        }

        for (pname, pdir) in profile_dirs {
            if let Some(prof) =
                inspect_chromium_profile(browser_id, browser_name, &pname, &pdir, local_state_path.clone())
            {
                found.push(prof);
            }
        }
    }

    if let Some(ref r) = roaming {
        let ff_profiles = r.join("Mozilla\\Firefox\\Profiles");
        if ff_profiles.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&ff_profiles) {
                for entry in entries.flatten() {
                    let pdir = entry.path();
                    if !pdir.is_dir() {
                        continue;
                    }
                    let pname = entry.file_name().to_string_lossy().to_string();
                    if let Some(prof) = inspect_firefox_profile(&pname, &pdir) {
                        found.push(prof);
                    }
                }
            }
        }
    }

    found
}

fn inspect_chromium_profile(
    browser_id: &str,
    browser_name: &str,
    profile_name: &str,
    profile_dir: &Path,
    local_state_path: Option<String>,
) -> Option<DetectedBrowserProfile> {
    let bm_path = profile_dir.join("Bookmarks");
    let hist_path = profile_dir.join("History");
    let login_path = profile_dir.join("Login Data");
    let ext_path = profile_dir.join("Extensions");

    let has_bookmarks = bm_path.is_file();
    let has_history = hist_path.is_file();
    let has_passwords = login_path.is_file();
    let has_extensions = ext_path.is_dir();

    if !has_bookmarks && !has_history && !has_passwords && !has_extensions {
        return None;
    }

    let estimated_bookmarks = if has_bookmarks {
        parse_chromium_bookmarks(&bm_path).map(|v| v.len()).unwrap_or(0)
    } else {
        0
    };
    let estimated_history = if has_history {
        query_sqlite_copy(&hist_path, "SELECT COUNT(*) FROM urls WHERE url LIKE 'http%'")
            .ok()
            .and_then(|r| r.first()?.first()?.as_i64())
            .unwrap_or(0)
            .max(0) as usize
    } else {
        0
    };
    let estimated_passwords = if has_passwords {
        query_sqlite_copy(&login_path, "SELECT COUNT(*) FROM logins WHERE blacklisted_by_user = 0")
            .ok()
            .and_then(|r| r.first()?.first()?.as_i64())
            .unwrap_or(0)
            .max(0) as usize
    } else {
        0
    };
    let estimated_extensions = if has_extensions {
        count_chromium_extensions(&ext_path)
    } else {
        0
    };

    Some(DetectedBrowserProfile {
        id: format!("{}|{}", browser_id, profile_dir.to_string_lossy()),
        browser_id: browser_id.to_string(),
        browser_name: browser_name.to_string(),
        engine_kind: "chromium".to_string(),
        profile_name: profile_name.to_string(),
        profile_path: profile_dir.to_string_lossy().to_string(),
        local_state_path,
        has_bookmarks,
        has_history,
        has_passwords,
        has_extensions,
        estimated_bookmarks,
        estimated_history,
        estimated_passwords,
        estimated_extensions,
    })
}

fn inspect_firefox_profile(profile_name: &str, profile_dir: &Path) -> Option<DetectedBrowserProfile> {
    let places = profile_dir.join("places.sqlite");
    let logins = profile_dir.join("logins.json");
    let has_places = places.is_file();
    let has_logins = logins.is_file();
    if !has_places && !has_logins {
        return None;
    }

    let estimated_bookmarks = if has_places {
        query_sqlite_copy(
            &places,
            "SELECT COUNT(*) FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1 AND p.url LIKE 'http%'",
        )
        .ok()
        .and_then(|r| r.first()?.first()?.as_i64())
        .unwrap_or(0)
        .max(0) as usize
    } else {
        0
    };
    let estimated_history = if has_places {
        query_sqlite_copy(
            &places,
            "SELECT COUNT(*) FROM moz_places WHERE url LIKE 'http%' AND visit_count > 0",
        )
        .ok()
        .and_then(|r| r.first()?.first()?.as_i64())
        .unwrap_or(0)
        .max(0) as usize
    } else {
        0
    };
    let estimated_passwords = if has_logins {
        std::fs::read_to_string(&logins)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| v.get("logins").and_then(|l| l.as_array()).map(|a| a.len()))
            .unwrap_or(0)
    } else {
        0
    };

    Some(DetectedBrowserProfile {
        id: format!("firefox|{}", profile_dir.to_string_lossy()),
        browser_id: "firefox".to_string(),
        browser_name: "Mozilla Firefox".to_string(),
        engine_kind: "firefox".to_string(),
        profile_name: profile_name.to_string(),
        profile_path: profile_dir.to_string_lossy().to_string(),
        local_state_path: None,
        has_bookmarks: estimated_bookmarks > 0,
        has_history: estimated_history > 0,
        has_passwords: estimated_passwords > 0,
        has_extensions: false,
        estimated_bookmarks,
        estimated_history,
        estimated_passwords,
        estimated_extensions: 0,
    })
}

/// Import selected data categories from a detected browser profile.
pub async fn import_from_browser_profile(
    opts: BrowserImportOptions,
    vault: Arc<PasswordVault>,
    extensions: Arc<ExtensionManager>,
) -> CrateResult<BrowserImportResult> {
    let detected = detect_installed_browsers();
    let profile = detected
        .into_iter()
        .find(|p| p.id == opts.profile_id || p.profile_path == opts.profile_id)
        .ok_or_else(|| anyhow!("Selected browser profile not found: {}", opts.profile_id))?;

    let pdir = PathBuf::from(&profile.profile_path);
    let mut result = BrowserImportResult {
        browser_name: profile.browser_name.clone(),
        profile_name: profile.profile_name.clone(),
        bookmarks: Vec::new(),
        history: Vec::new(),
        passwords_imported: 0,
        passwords_skipped_duplicates: 0,
        passwords_app_bound_locked: 0,
        extensions_imported: 0,
        warnings: Vec::new(),
    };

    if profile.engine_kind == "chromium" {
        if opts.import_bookmarks {
            let bm_path = pdir.join("Bookmarks");
            if bm_path.is_file() {
                match parse_chromium_bookmarks(&bm_path) {
                    Ok(items) => result.bookmarks = items,
                    Err(e) => result.warnings.push(format!("Bookmarks: {}", e)),
                }
            }
        }

        if opts.import_history {
            let hist_path = pdir.join("History");
            if hist_path.is_file() {
                match read_chromium_history(&hist_path) {
                    Ok(items) => result.history = items,
                    Err(e) => result.warnings.push(format!("History: {}", e)),
                }
            }
        }

        if opts.import_passwords {
            let login_path = pdir.join("Login Data");
            if login_path.is_file() {
                let local_state = profile.local_state_path.as_deref().map(Path::new);
                match read_chromium_passwords(&login_path, local_state, &profile.browser_id) {
                    Ok((entries, app_bound_count)) => {
                        result.passwords_app_bound_locked = app_bound_count;
                        if app_bound_count > 0 {
                            result.warnings.push(format!(
                                "{} паролей защищены App-Bound Encryption (v20) в {}. Экспортируйте их из {} в CSV и загрузите через «Импорт CSV».",
                                app_bound_count, profile.browser_name, profile.browser_name
                            ));
                        }
                        let (added, skipped) = vault.merge_bulk(entries).await?;
                        result.passwords_imported = added;
                        result.passwords_skipped_duplicates = skipped;
                    }
                    Err(e) => result.warnings.push(format!("Passwords: {}", e)),
                }
            }
        }

        if opts.import_extensions {
            let ext_root = pdir.join("Extensions");
            if ext_root.is_dir() {
                let existing_names: HashSet<String> = extensions
                    .list()
                    .into_iter()
                    .map(|e| e.name.to_lowercase())
                    .collect();

                if let Ok(entries) = std::fs::read_dir(&ext_root) {
                    for entry in entries.flatten() {
                        let ext_dir = entry.path();
                        if !ext_dir.is_dir() {
                            continue;
                        }
                        if let Some(ver_dir) = newest_manifest_dir(&ext_dir) {
                            match extensions.install_from_folder(&ver_dir, &profile.browser_id).await {
                                Ok(rec) => {
                                    if !existing_names.contains(&rec.name.to_lowercase()) {
                                        result.extensions_imported += 1;
                                    }
                                }
                                Err(e) => {
                                    debug!("Skipped external extension {}: {}", ver_dir.display(), e);
                                }
                            }
                        }
                    }
                }
            }
        }
    } else if profile.engine_kind == "firefox" {
        let places = pdir.join("places.sqlite");
        if opts.import_bookmarks && places.is_file() {
            match read_firefox_bookmarks(&places) {
                Ok(items) => result.bookmarks = items,
                Err(e) => result.warnings.push(format!("Firefox Bookmarks: {}", e)),
            }
        }
        if opts.import_history && places.is_file() {
            match read_firefox_history(&places) {
                Ok(items) => result.history = items,
                Err(e) => result.warnings.push(format!("Firefox History: {}", e)),
            }
        }
        if opts.import_passwords && profile.estimated_passwords > 0 {
            result.warnings.push(
                "Пароли Firefox зашифрованы мастер-ключом NSS (key4.db). В Firefox откройте «Пароли → Экспорт в CSV» и импортируйте файл в Avello.".to_string(),
            );
        }
    }

    Ok(result)
}

fn count_chromium_extensions(ext_root: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(ext_root) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| e.path().is_dir() && newest_manifest_dir(&e.path()).is_some())
        .count()
}

fn newest_manifest_dir(ext_dir: &Path) -> Option<PathBuf> {
    let versions = std::fs::read_dir(ext_dir).ok()?;
    let mut best: Option<(String, PathBuf)> = None;
    for v in versions.flatten() {
        let vp = v.path();
        if vp.is_dir() && vp.join("manifest.json").is_file() {
            let vname = v.file_name().to_string_lossy().to_string();
            if best.as_ref().map_or(true, |(b, _)| vname > *b) {
                best = Some((vname, vp));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn parse_chromium_bookmarks(path: &Path) -> CrateResult<Vec<ImportedBookmark>> {
    let raw = std::fs::read_to_string(path)?;
    let root: serde_json::Value = serde_json::from_str(&raw)?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if let Some(roots) = root.get("roots").and_then(|r| r.as_object()) {
        for (_, node) in roots {
            collect_chromium_bookmark_node(node, &mut out, &mut seen);
        }
    }
    Ok(out)
}

fn collect_chromium_bookmark_node(
    node: &serde_json::Value,
    out: &mut Vec<ImportedBookmark>,
    seen: &mut HashSet<String>,
) {
    let node_type = node.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if node_type == "url" {
        if let Some(url) = node.get("url").and_then(|u| u.as_str()) {
            if (url.starts_with("http://") || url.starts_with("https://"))
                && seen.insert(url.to_string())
            {
                let title = node
                    .get("name")
                    .and_then(|n| n.as_str())
                    .unwrap_or(url)
                    .to_string();
                let date_added = node
                    .get("date_added")
                    .and_then(|d| d.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(webkit_us_to_unix_ms)
                    .unwrap_or_else(now_ms);
                out.push(ImportedBookmark {
                    title,
                    url: url.to_string(),
                    created_at: date_added,
                });
            }
        }
    }
    if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        for child in children {
            collect_chromium_bookmark_node(child, out, seen);
        }
    }
}

fn read_chromium_history(history_db: &Path) -> CrateResult<Vec<ImportedHistoryEntry>> {
    let rows = query_sqlite_copy(
        history_db,
        "SELECT url, title, last_visit_time FROM urls WHERE url LIKE 'http%' ORDER BY last_visit_time DESC LIMIT 1500",
    )?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(url) = row.first().and_then(|v| v.as_str()) else {
            continue;
        };
        let title = row
            .get(1)
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| url.clone());
        let visited_at = row
            .get(2)
            .and_then(|v| v.as_i64())
            .map(|us| webkit_us_to_unix_ms(us.max(0) as u64))
            .unwrap_or_else(now_ms);
        out.push(ImportedHistoryEntry {
            title,
            url,
            visited_at,
        });
    }
    Ok(out)
}

fn read_chromium_passwords(
    login_db: &Path,
    local_state_path: Option<&Path>,
    browser_id: &str,
) -> CrateResult<(Vec<SavedPasswordEntry>, usize)> {
    let master_key = local_state_path.and_then(extract_chromium_master_key);
    let rows = query_sqlite_copy(
        login_db,
        "SELECT origin_url, username_value, password_value, date_created FROM logins WHERE blacklisted_by_user = 0",
    )?;

    let mut out = Vec::new();
    let mut app_bound_locked = 0usize;
    let now = now_ms();

    for row in rows {
        let origin_url = row.first().and_then(|v| v.as_str()).unwrap_or_default();
        let username = row.get(1).and_then(|v| v.as_str()).unwrap_or_default();
        let blob = row.get(2).and_then(|v| v.as_bytes()).unwrap_or(&[]);
        if origin_url.is_empty() || blob.is_empty() {
            continue;
        }
        let created_at = row
            .get(3)
            .and_then(|v| v.as_i64())
            .map(|us| webkit_us_to_unix_ms(us.max(0) as u64))
            .unwrap_or(now);

        if blob.starts_with(b"v20") {
            app_bound_locked += 1;
            continue;
        }

        let decrypted = if blob.starts_with(b"v10") || blob.starts_with(b"v11") {
            if let Some(ref key) = master_key {
                decrypt_aes_256_gcm_chromium(key, blob)
            } else {
                None
            }
        } else {
            dpapi_unprotect(blob)
                .ok()
                .and_then(|plain| String::from_utf8(plain).ok())
        };

        if let Some(password) = decrypted {
            if password.is_empty() {
                continue;
            }
            let name = url::Url::parse(&origin_url)
                .ok()
                .and_then(|u| u.host_str().map(str::to_string))
                .unwrap_or_else(|| origin_url.clone());
            out.push(SavedPasswordEntry {
                id: uuid::Uuid::new_v4().to_string(),
                origin_url,
                name,
                username,
                password,
                note: String::new(),
                source_browser: browser_id.to_string(),
                created_at,
                updated_at: now,
            });
        }
    }

    Ok((out, app_bound_locked))
}

fn extract_chromium_master_key(local_state_path: &Path) -> Option<Vec<u8>> {
    let raw = std::fs::read_to_string(local_state_path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let enc_b64 = json
        .get("os_crypt")
        .and_then(|o| o.get("encrypted_key"))
        .and_then(|k| k.as_str())?;
    let decoded = base64::engine::general_purpose::STANDARD.decode(enc_b64).ok()?;
    let stripped = decoded.strip_prefix(b"DPAPI")?;
    dpapi_unprotect(stripped).ok()
}

fn decrypt_aes_256_gcm_chromium(key_bytes: &[u8], blob: &[u8]) -> Option<String> {
    if blob.len() <= 3 + 12 + 16 || key_bytes.len() != 32 {
        return None;
    }
    let nonce_bytes: [u8; 12] = blob[3..15].try_into().ok()?;
    let mut ciphertext_and_tag = blob[15..].to_vec();

    let unbound = UnboundKey::new(&AES_256_GCM, key_bytes).ok()?;
    let key = LessSafeKey::new(unbound);
    let plain = key
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::empty(),
            &mut ciphertext_and_tag,
        )
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

fn read_firefox_bookmarks(places_db: &Path) -> CrateResult<Vec<ImportedBookmark>> {
    let rows = query_sqlite_copy(
        places_db,
        "SELECT COALESCE(b.title, p.title, p.url), p.url, b.dateAdded FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1 AND p.url LIKE 'http%' ORDER BY b.dateAdded DESC LIMIT 1500",
    )?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for row in rows {
        let title = row.first().and_then(|v| v.as_str()).unwrap_or_default();
        let Some(url) = row.get(1).and_then(|v| v.as_str()) else {
            continue;
        };
        if !seen.insert(url.to_string()) {
            continue;
        }
        let created_at = row
            .get(2)
            .and_then(|v| v.as_i64())
            .map(|us| (us.max(0) as u64) / 1000)
            .unwrap_or_else(now_ms);
        out.push(ImportedBookmark {
            title: if title.is_empty() { url.clone() } else { title },
            url,
            created_at,
        });
    }
    Ok(out)
}

fn read_firefox_history(places_db: &Path) -> CrateResult<Vec<ImportedHistoryEntry>> {
    let rows = query_sqlite_copy(
        places_db,
        "SELECT COALESCE(title, url), url, last_visit_date FROM moz_places WHERE url LIKE 'http%' AND visit_count > 0 ORDER BY last_visit_date DESC LIMIT 1500",
    )?;
    let mut out = Vec::new();
    for row in rows {
        let title = row.first().and_then(|v| v.as_str()).unwrap_or_default();
        let Some(url) = row.get(1).and_then(|v| v.as_str()) else {
            continue;
        };
        let visited_at = row
            .get(2)
            .and_then(|v| v.as_i64())
            .map(|us| (us.max(0) as u64) / 1000)
            .unwrap_or_else(now_ms);
        out.push(ImportedHistoryEntry {
            title: if title.is_empty() { url.clone() } else { title },
            url,
            visited_at,
        });
    }
    Ok(out)
}

/// Parse Netscape HTML bookmarks export (`bookmarks.html`) from any browser.
pub fn parse_bookmarks_html(html: &str) -> Vec<ImportedBookmark> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let now = now_ms();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0usize;

    while let Some(rel_a) = lower[cursor..].find("<a ") {
        let start = cursor + rel_a;
        let Some(rel_gt) = html[start..].find('>') else {
            break;
        };
        let tag_end = start + rel_gt;
        let attrs = &html[start..tag_end];
        let after_tag = tag_end + 1;
        let close_rel = lower[after_tag..].find("</a>");
        let title = close_rel
            .map(|len| html[after_tag..after_tag + len].trim().to_string())
            .unwrap_or_default();

        if let Some(href) = extract_attr_value(attrs, "href") {
            if (href.starts_with("http://") || href.starts_with("https://"))
                && seen.insert(href.clone())
            {
                out.push(ImportedBookmark {
                    title: if title.is_empty() {
                        href.clone()
                    } else {
                        html_unescape(&title)
                    },
                    url: href,
                    created_at: now,
                });
            }
        }
        cursor = after_tag;
    }
    out
}

/// Format bookmarks as a standard Netscape HTML bookmarks file compatible with Chrome, Edge, Opera, and Firefox.
pub fn export_bookmarks_html(bookmarks: &[ImportedBookmark]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<!-- This is an automatically generated file by Avello Browser. -->\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Avello Bookmarks</H1>\n<DL><p>\n",
    );
    for bm in bookmarks {
        let ts = bm.created_at / 1000;
        out.push_str(&format!(
            "    <DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
            html_escape(&bm.url),
            ts,
            html_escape(&bm.title),
        ));
    }
    out.push_str("</DL><p>\n");
    out
}

fn extract_attr_value(tag_attrs: &str, attr_name: &str) -> Option<String> {
    let lower = tag_attrs.to_ascii_lowercase();
    let needle = format!("{}=", attr_name);
    let idx = lower.find(&needle)?;
    let rest = tag_attrs[idx + needle.len()..].trim_start();
    if let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
        let inner = &rest[1..];
        let end = inner.find(q)?;
        Some(inner[..end].to_string())
    } else {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn webkit_us_to_unix_ms(webkit_us: u64) -> u64 {
    (webkit_us / 1000).saturating_sub(11_644_473_600_000)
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
    fn test_bookmarks_html_roundtrip() {
        let items = vec![
            ImportedBookmark {
                title: "GitHub & Docs".to_string(),
                url: "https://github.com/iDominiqe/Avello".to_string(),
                created_at: 1_700_000_000_000,
            },
            ImportedBookmark {
                title: "MDN".to_string(),
                url: "https://developer.mozilla.org".to_string(),
                created_at: 1_700_000_000_000,
            },
        ];
        let html = export_bookmarks_html(&items);
        let parsed = parse_bookmarks_html(&html);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].title, "GitHub & Docs");
        assert_eq!(parsed[0].url, "https://github.com/iDominiqe/Avello");
    }

    #[test]
    fn test_aes_gcm_chromium_decrypt() {
        let key = [7u8; 32];
        let nonce_bytes = [3u8; 12];
        let mut buf = b"super-secret-password".to_vec();
        let unbound = UnboundKey::new(&AES_256_GCM, &key).unwrap();
        let aead_key = LessSafeKey::new(unbound);
        aead_key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce_bytes),
                Aad::empty(),
                &mut buf,
            )
            .unwrap();
        let mut blob = Vec::from(&b"v10"[..]);
        blob.extend_from_slice(&nonce_bytes);
        blob.extend_from_slice(&buf);
        let plain = decrypt_aes_256_gcm_chromium(&key, &blob).unwrap();
        assert_eq!(plain, "super-secret-password");
    }
}
