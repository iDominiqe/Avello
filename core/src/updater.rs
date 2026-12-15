//! GitHub Releases Auto-Updater for Avello Browser.
//!
//! Checks `https://api.github.com/repos/iDominiqe/Avello/releases/latest` for newer
//! versions, streams installer assets with live progress events, verifies executable
//! integrity, and launches the installer cleanly for automatic self-updating.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use parking_lot::RwLock;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Runtime};
use tokio::io::AsyncWriteExt;
use tracing::{debug, info, warn};

use crate::config::Config;
use crate::privacy::{InspectorPurpose, TelemetryGuard};
use crate::Result as CrateResult;

/// Default GitHub repository hosting Avello releases.
pub const GITHUB_REPO: &str = "iDominiqe/Avello";

/// Result of a GitHub update check returned to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    /// Whether a newer release is available on GitHub.
    pub update_available: bool,
    /// Currently installed Avello version.
    pub current_version: String,
    /// Latest version published on GitHub (or current if none found).
    pub latest_version: String,
    /// Release page URL on GitHub.
    pub release_url: String,
    /// Release notes / changelog body.
    pub notes: String,
    /// Publication timestamp string.
    pub pub_date: String,
    /// Selected installer asset filename, if present.
    pub asset_name: Option<String>,
    /// Direct download URL for the installer asset, if present.
    pub asset_url: Option<String>,
    /// Size of the installer asset in bytes.
    pub asset_size: u64,
    /// Optional expected SHA-256 hex digest from release notes/checksum asset.
    #[serde(default)]
    pub expected_sha256: Option<String>,
    /// Optional checksum asset download URL (e.g. `.sha256` or `SHA256SUMS`).
    #[serde(default)]
    pub checksum_asset_url: Option<String>,
    /// Human-readable status message.
    pub message: String,
}

/// Live progress payload emitted during update checks and downloads.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgress {
    /// Current updater state.
    pub status: UpdateStatus,
    /// Download percentage (0..=100).
    pub percent: u8,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Total bytes expected (0 if unknown).
    pub total_bytes: u64,
    /// Status description for UI display.
    pub message: String,
}

/// Lifecycle state of the GitHub auto-updater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    /// Idle / up to date.
    UpToDate,
    /// Querying GitHub Releases API.
    Checking,
    /// A newer release was found on GitHub.
    Available,
    /// Downloading installer asset from GitHub Releases.
    Downloading,
    /// Launching downloaded installer.
    Installing,
    /// Restart / installer handoff in progress.
    RestartRequired,
    /// An error occurred during check or download.
    Error,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

/// Manages checking, downloading, and installing Avello updates from GitHub Releases.
#[derive(Debug)]
pub struct UpdateManager<R: Runtime> {
    app_handle: AppHandle<R>,
    current_version: Version,
    repo: String,
    status: RwLock<UpdateStatus>,
    last_check: RwLock<Option<u64>>,
    latest_result: RwLock<Option<UpdateCheckResult>>,
    check_interval: Duration,
    telemetry: Option<Arc<TelemetryGuard>>,
}

impl<R: Runtime> UpdateManager<R> {
    /// Create a new [`UpdateManager`] pointing at the given GitHub `owner/repo`.
    pub fn new(app_handle: AppHandle<R>, repo: impl Into<String>) -> CrateResult<Self> {
        let current_version = Version::parse(env!("CARGO_PKG_VERSION"))
            .context("Failed to parse current Avello version")?;

        Ok(Self {
            app_handle,
            current_version,
            repo: repo.into(),
            status: RwLock::new(UpdateStatus::UpToDate),
            last_check: RwLock::new(None),
            latest_result: RwLock::new(None),
            check_interval: Duration::from_secs(6 * 60 * 60), // 6 hours
            telemetry: None,
        })
    }

    /// Attach a [`TelemetryGuard`] so all update API and asset requests appear in the Outgoing Inspector.
    pub fn with_telemetry(mut self, telemetry: Arc<TelemetryGuard>) -> Self {
        self.telemetry = Some(telemetry);
        self
    }

    /// Return current [`UpdateStatus`].
    pub fn status(&self) -> UpdateStatus {
        *self.status.read()
    }

    /// Return last cached [`UpdateCheckResult`], if a check has already run.
    pub fn last_result(&self) -> Option<UpdateCheckResult> {
        self.latest_result.read().clone()
    }

    /// Build a configured `reqwest::Client` with Avello User-Agent.
    fn http_client(&self) -> CrateResult<reqwest::Client> {
        reqwest::Client::builder()
            .user_agent(format!("Avello-Browser/{}", self.current_version))
            .timeout(Duration::from_secs(30))
            .build()
            .context("Failed to initialize HTTP client for updater")
    }

    /// Check GitHub Releases API for a newer version of Avello.
    pub async fn check_updates(&self) -> CrateResult<UpdateCheckResult> {
        *self.status.write() = UpdateStatus::Checking;
        *self.last_check.write() = Some(current_timestamp());

        let api_url = format!(
            "https://api.github.com/repos/{}/releases/latest",
            self.repo
        );
        let fallback_repo_url = format!("https://github.com/{}/releases", self.repo);

        if let Some(ref telemetry) = self.telemetry {
            let (allowed, _) = telemetry.inspect_request(
                &api_url,
                InspectorPurpose::UpdateCheck,
                "GET",
                &[("Accept".to_string(), "application/vnd.github+json".to_string())],
                None,
            );
            if !allowed {
                *self.status.write() = UpdateStatus::Error;
                return Err(anyhow::anyhow!("Update check blocked by Privacy Guard"));
            }
        }

        let client = self.http_client()?;
        let resp = match client
            .get(&api_url)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                *self.status.write() = UpdateStatus::Error;
                return Err(anyhow::anyhow!("Не удалось подключиться к GitHub: {}", e));
            }
        };

        // 404 means the repository exists but has no published releases yet.
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            let result = UpdateCheckResult {
                update_available: false,
                current_version: self.current_version.to_string(),
                latest_version: self.current_version.to_string(),
                release_url: fallback_repo_url,
                notes: String::new(),
                pub_date: String::new(),
                asset_name: None,
                asset_url: None,
                asset_size: 0,
                expected_sha256: None,
                checksum_asset_url: None,
                message: format!(
                    "Установлена актуальная версия v{} (релизы на GitHub ещё не опубликованы)",
                    self.current_version
                ),
            };
            *self.status.write() = UpdateStatus::UpToDate;
            *self.latest_result.write() = Some(result.clone());
            return Ok(result);
        }

        if !resp.status().is_success() {
            let code = resp.status();
            *self.status.write() = UpdateStatus::Error;
            return Err(anyhow::anyhow!("GitHub API вернул статус {}", code));
        }

        let release: GithubRelease = resp
            .json()
            .await
            .context("Failed to parse GitHub release JSON")?;

        let raw_tag = release.tag_name.trim().trim_start_matches('v').trim_start_matches('V');
        let latest_ver = parse_lenient_semver(raw_tag).unwrap_or_else(|| self.current_version.clone());
        let update_available = latest_ver > self.current_version;

        let chosen_asset = pick_windows_installer_asset(&release.assets);
        let chosen_checksum_asset = pick_checksum_asset(&release.assets, chosen_asset.map(|a| a.name.as_str()));
        let release_url = release.html_url.unwrap_or(fallback_repo_url);
        let notes = release
            .body
            .filter(|b| !b.trim().is_empty())
            .or(release.name)
            .unwrap_or_default();
        let pub_date = release.published_at.unwrap_or_default();
        let expected_sha256 = chosen_asset
            .and_then(|a| extract_sha256_for_asset(&notes, &a.name));

        let message = if update_available {
            format!("Доступна новая версия Avello v{}", latest_ver)
        } else {
            format!("Установлена последняя версия Avello v{}", self.current_version)
        };

        let result = UpdateCheckResult {
            update_available,
            current_version: self.current_version.to_string(),
            latest_version: latest_ver.to_string(),
            release_url,
            notes,
            pub_date,
            asset_name: chosen_asset.map(|a| a.name.clone()),
            asset_url: chosen_asset.map(|a| a.browser_download_url.clone()),
            asset_size: chosen_asset.map(|a| a.size).unwrap_or(0),
            expected_sha256,
            checksum_asset_url: chosen_checksum_asset.map(|a| a.browser_download_url.clone()),
            message,
        };

        *self.status.write() = if update_available {
            UpdateStatus::Available
        } else {
            UpdateStatus::UpToDate
        };
        *self.latest_result.write() = Some(result.clone());

        if update_available {
            info!(
                "Update available on GitHub: v{} -> v{}",
                self.current_version, result.latest_version
            );
            let _ = self.app_handle.emit("update-available", &result);
        } else {
            debug!("Avello is up to date (v{})", self.current_version);
        }

        Ok(result)
    }

    /// Download the latest Windows installer from GitHub Releases and launch it.
    pub async fn download_and_install(&self) -> CrateResult<PathBuf> {
        let cached = self.latest_result.read().clone();
        let info = match cached {
            Some(r) if r.update_available => r,
            _ => self.check_updates().await?,
        };

        if !info.update_available {
            return Err(anyhow::anyhow!("У вас уже установлена последняя версия Avello"));
        }

        let download_url = info
            .asset_url
            .clone()
            .ok_or_else(|| anyhow::anyhow!("В релизе v{} не найден установщик (.exe/.msi)", info.latest_version))?;
        if !is_trusted_github_download_url(&download_url) {
            *self.status.write() = UpdateStatus::Error;
            return Err(anyhow::anyhow!(
                "Заблокирован недоверенный источник обновления: {}",
                download_url
            ));
        }
        let asset_name = info
            .asset_name
            .clone()
            .unwrap_or_else(|| format!("Avello_{}_x64-setup.exe", info.latest_version));

        if let Some(ref telemetry) = self.telemetry {
            telemetry.inspect_request(
                &download_url,
                InspectorPurpose::UpdateCheck,
                "GET",
                &[],
                None,
            );
        }

        *self.status.write() = UpdateStatus::Downloading;
        self.emit_progress(
            UpdateStatus::Downloading,
            0,
            0,
            info.asset_size,
            format!("Скачивание Avello v{}...", info.latest_version),
        );

        let updates_dir = update_cache_dir()?;
        tokio::fs::create_dir_all(&updates_dir).await?;
        let safe_name: String = asset_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let target_path = updates_dir.join(&safe_name);

        let client = reqwest::Client::builder()
            .user_agent(format!("Avello-Browser/{}", self.current_version))
            .timeout(Duration::from_secs(300))
            .build()?;

        let mut resp = client
            .get(&download_url)
            .send()
            .await
            .context("Не удалось скачать файл обновления с GitHub")?;

        if !resp.status().is_success() {
            *self.status.write() = UpdateStatus::Error;
            return Err(anyhow::anyhow!(
                "Ошибка скачивания обновления: HTTP {}",
                resp.status()
            ));
        }

        let total = resp.content_length().unwrap_or(info.asset_size);
        let mut file = tokio::fs::File::create(&target_path)
            .await
            .context("Не удалось создать временный файл установщика")?;

        let mut downloaded: u64 = 0;
        let mut last_percent: u8 = 0;
        let mut header_checked = false;
        let mut hasher = Sha256::new();

        while let Some(chunk) = resp.chunk().await.context("Сбой при загрузке пакета обновления")? {
            if !header_checked && chunk.len() >= 2 {
                // Basic PE/MSI magic check for Windows downloads
                let is_pe = chunk[0] == b'M' && chunk[1] == b'Z';
                let is_msi = chunk[0] == 0xD0 && chunk[1] == 0xCF;
                if !is_pe && !is_msi {
                    *self.status.write() = UpdateStatus::Error;
                    let _ = tokio::fs::remove_file(&target_path).await;
                    return Err(anyhow::anyhow!("Загруженный файл не является корректным установщиком Windows"));
                }
                header_checked = true;
            }
            hasher.update(&chunk);
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            let pct = if total > 0 {
                ((downloaded.saturating_mul(100)) / total).min(100) as u8
            } else {
                0
            };
            if pct != last_percent {
                last_percent = pct;
                self.emit_progress(
                    UpdateStatus::Downloading,
                    pct,
                    downloaded,
                    total,
                    format!("Скачивание Avello v{}: {}%", info.latest_version, pct),
                );
            }
        }
        file.flush().await?;
        drop(file);

        let actual_sha256 = hex::encode(hasher.finalize());
        let mut expected_sha = info.expected_sha256.clone();
        if expected_sha.is_none() {
            if let Some(ref csum_url) = info.checksum_asset_url {
                if is_trusted_github_download_url(csum_url) {
                    if let Some(ref telemetry) = self.telemetry {
                        telemetry.inspect_request(csum_url, InspectorPurpose::UpdateCheck, "GET", &[], None);
                    }
                    if let Ok(csum_resp) = client.get(csum_url).send().await.and_then(|r| r.error_for_status()) {
                        if let Ok(text) = csum_resp.text().await {
                            expected_sha = extract_sha256_for_asset(&text, &asset_name);
                        }
                    }
                }
            }
        }
        if let Some(ref expected) = expected_sha {
            if !expected.eq_ignore_ascii_case(&actual_sha256) {
                *self.status.write() = UpdateStatus::Error;
                let _ = tokio::fs::remove_file(&target_path).await;
                return Err(anyhow::anyhow!(
                    "Контрольная сумма SHA-256 не совпадает (ожидалось {}, получено {})",
                    expected,
                    actual_sha256
                ));
            }
            info!("Verified update installer SHA-256: {}", actual_sha256);
        } else {
            *self.status.write() = UpdateStatus::Error;
            let _ = tokio::fs::remove_file(&target_path).await;
            return Err(anyhow::anyhow!("Установка отменена. В релизе не найдена контрольная сумма SHA-256 для {}", asset_name));
        }

        *self.status.write() = UpdateStatus::Installing;
        self.emit_progress(
            UpdateStatus::Installing,
            100,
            downloaded,
            total,
            format!("Запуск установщика Avello v{}...", info.latest_version),
        );

        launch_installer(&target_path)?;

        *self.status.write() = UpdateStatus::RestartRequired;
        self.emit_progress(
            UpdateStatus::RestartRequired,
            100,
            downloaded,
            total,
            "Установка запущена — перезапуск Avello...".to_string(),
        );

        let app_for_exit = self.app_handle.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(900)).await;
            app_for_exit.exit(0);
        });

        Ok(target_path)
    }

    /// Start background automatic GitHub update checks after startup.
    pub fn start_auto_check(self: Arc<Self>, config: Arc<RwLock<Config>>) {
        tokio::spawn(async move {
            // Short delay so window startup stays instant
            tokio::time::sleep(Duration::from_secs(12)).await;

            loop {
                let enabled = config.read().advanced.auto_update;
                if enabled {
                    match self.check_updates().await {
                        Ok(res) if res.update_available => {
                            info!(
                                "Auto-update found Avello v{} (asset={:?})",
                                res.latest_version, res.asset_name
                            );
                        }
                        Ok(_) => {}
                        Err(e) => {
                            warn!("Background GitHub update check failed: {}", e);
                        }
                    }
                }
                tokio::time::sleep(self.check_interval).await;
            }
        });
    }

    fn emit_progress(
        &self,
        status: UpdateStatus,
        percent: u8,
        downloaded_bytes: u64,
        total_bytes: u64,
        message: String,
    ) {
        let _ = self.app_handle.emit(
            "update-progress",
            UpdateProgress {
                status,
                percent,
                downloaded_bytes,
                total_bytes,
                message,
            },
        );
    }
}

fn pick_windows_installer_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".exe") && (n.contains("setup") || n.contains("installer"))
        })
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
        .or_else(|| assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".msi")))
}

fn pick_checksum_asset<'a>(assets: &'a [GithubAsset], installer_name: Option<&str>) -> Option<&'a GithubAsset> {
    if let Some(name) = installer_name {
        let specific = format!("{name}.sha256").to_ascii_lowercase();
        if let Some(found) = assets.iter().find(|a| a.name.to_ascii_lowercase() == specific) {
            return Some(found);
        }
    }
    assets.iter().find(|a| {
        let n = a.name.to_ascii_lowercase();
        n == "sha256sums"
            || n == "sha256sums.txt"
            || n == "checksums.txt"
            || n.ends_with(".sha256")
            || n.ends_with(".sha256sum")
    })
}

fn is_trusted_github_download_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https" {
        return false;
    }
    let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    matches!(
        host.as_str(),
        "github.com"
            | "api.github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

fn extract_sha256_for_asset(text: &str, asset_name: &str) -> Option<String> {
    let mut expected = None;
    for raw_line in text.lines() {
        let Some((digest, name)) = raw_line.trim().split_once(char::is_whitespace) else { continue };
        if name.trim_start().trim_start_matches('*') != asset_name { continue; }
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let value = digest.to_ascii_lowercase();
        if expected.as_ref().is_some_and(|old| old != &value) { return None; }
        expected = Some(value);
    }
    expected
}

fn parse_lenient_semver(raw: &str) -> Option<Version> {
    if let Ok(v) = Version::parse(raw) {
        return Some(v);
    }
    let parts: Vec<&str> = raw.split('.').collect();
    if parts.len() == 2 {
        return Version::parse(&format!("{}.{}.0", parts[0], parts[1])).ok();
    }
    None
}

fn update_cache_dir() -> CrateResult<PathBuf> {
    if let Some(dirs) = directories::ProjectDirs::from("dev", "avello", "Avello") {
        return Ok(dirs.cache_dir().join("updates"));
    }
    Ok(std::env::temp_dir().join("avello-updates"))
}

fn launch_installer(path: &PathBuf) -> CrateResult<()> {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".msi") {
        std::process::Command::new("msiexec")
            .args(["/i", &path.to_string_lossy(), "/passive"])
            .spawn()
            .context("Не удалось запустить msiexec для установки обновления")?;
    } else {
        // NSIS silent update + relaunch supported cleanly for currentUser installs
        std::process::Command::new(path)
            .arg("/S")
            .spawn()
            .context("Не удалось запустить установщик обновления Avello")?;
    }
    Ok(())
}

fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_parsing() {
        let version = parse_lenient_semver("1.2.3").unwrap();
        assert_eq!(version.major, 1);
        assert_eq!(version.minor, 2);
        assert_eq!(version.patch, 3);
        let short = parse_lenient_semver("1.4").unwrap();
        assert_eq!(short, Version::new(1, 4, 0));
    }

    #[test]
    fn test_pick_windows_installer_asset() {
        let assets = vec![
            GithubAsset {
                name: "Avello_0.2.0_x64-setup.exe".into(),
                browser_download_url: "https://example.com/setup.exe".into(),
                size: 12345,
            },
            GithubAsset {
                name: "Avello_0.2.0_x64.msi".into(),
                browser_download_url: "https://example.com/setup.msi".into(),
                size: 12345,
            },
        ];
        let picked = pick_windows_installer_asset(&assets).unwrap();
        assert_eq!(picked.name, "Avello_0.2.0_x64-setup.exe");
    }

    #[test]
    fn test_is_trusted_github_download_url() {
        assert!(is_trusted_github_download_url("https://github.com/iDominiqe/Avello/releases/download/v0.2.0/Avello.exe"));
        assert!(is_trusted_github_download_url("https://objects.githubusercontent.com/github-production-release-asset/123"));
        assert!(!is_trusted_github_download_url("http://github.com/iDominiqe/Avello/releases/download/v0.2.0/Avello.exe"));
        assert!(!is_trusted_github_download_url("https://evil.example.com/Avello.exe"));
    }

    #[test]
    fn test_extract_sha256_for_asset() {
        let h = "a".repeat(64);
        assert!(extract_sha256_for_asset(&h, "app.exe").is_none());
        assert!(extract_sha256_for_asset(&format!("{h}  app.exe.bak"), "app.exe").is_none());
        assert!(extract_sha256_for_asset(&format!("{h}  app.exe\n{}  app.exe", "b".repeat(64)), "app.exe").is_none());
        let manifest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  Avello_0.2.0_x64-setup.exe\n\
                        fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210  Avello_0.2.0_x64.msi\n";
        let digest = extract_sha256_for_asset(manifest, "Avello_0.2.0_x64-setup.exe").unwrap();
        assert_eq!(digest, "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    }
}
