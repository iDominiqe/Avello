//! Auto-Updater
//!
//! Handles checking for and applying updates with signature verification.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use parking_lot::RwLock;
use semver::Version;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio::time::interval;
use tracing::{debug, info, warn};

use crate::Result as CrateResult;

/// Update information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub pub_date: String,
    pub platforms: HashMap<String, PlatformUpdate>,
}

/// Platform-specific update
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatformUpdate {
    pub url: String,
    pub signature: String,
    pub size: u64,
    pub sha256: String,
}

/// Update check result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub update_available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub update_info: Option<UpdateInfo>,
}

/// Update status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStatus {
    Checking,
    Available,
    Downloading,
    Installing,
    RestartRequired,
    UpToDate,
    Error,
}

/// Update manager
pub struct UpdateManager {
    app_handle: AppHandle,
    current_version: Version,
    update_url: String,
    public_key: Vec<u8>,
    status: RwLock<UpdateStatus>,
    last_check: RwLock<Option<u64>>,
    check_interval: Duration,
}

impl UpdateManager {
    /// Create new update manager
    pub fn new(app_handle: AppHandle, update_url: String, public_key_pem: &str) -> CrateResult<Self> {
        let current_version = Version::parse(env!("CARGO_PKG_VERSION"))
            .context("Failed to parse current version")?;

        // Parse public key (in production, use proper key parsing)
        let public_key = public_key_pem.as_bytes().to_vec();

        Ok(Self {
            app_handle,
            current_version,
            update_url,
            public_key,
            status: RwLock::new(UpdateStatus::UpToDate),
            last_check: RwLock::new(None),
            check_interval: Duration::from_secs(24 * 60 * 60), // 24 hours
        })
    }

    /// Get current update status
    pub fn status(&self) -> UpdateStatus {
        *self.status.read()
    }

    /// Check for updates
    pub async fn check_updates(&self) -> CrateResult<UpdateCheckResult> {
        *self.status.write() = UpdateStatus::Checking;
        *self.last_check.write() = Some(current_timestamp());

        // In production, fetch from update server
        // For now, return no update available
        let result = UpdateCheckResult {
            update_available: false,
            current_version: self.current_version.to_string(),
            latest_version: self.current_version.to_string(),
            update_info: None,
        };

        *self.status.write() = UpdateStatus::UpToDate;
        Ok(result)
    }

    /// Download and verify update
    pub async fn download_update(&self, update_info: &UpdateInfo) -> CrateResult<PathBuf> {
        *self.status.write() = UpdateStatus::Downloading;

        // Get platform-specific update
        let platform = current_platform();
        let platform_update = update_info.platforms.get(&platform)
            .ok_or_else(|| anyhow::anyhow!("No update for platform: {}", platform))?;

        // Download update (placeholder)
        let download_path = std::env::temp_dir().join(format!("browser-update-{}.tmp", update_info.version));

        // In production:
        // 1. Download file from platform_update.url
        // 2. Verify SHA256 matches platform_update.sha256
        // 3. Verify signature using public_key
        // 4. Save to download_path

        *self.status.write() = UpdateStatus::Available;
        Ok(download_path)
    }

    /// Install update
    pub async fn install_update(&self, update_path: &PathBuf) -> CrateResult<()> {
        *self.status.write() = UpdateStatus::Installing;

        // In production, use Tauri's updater or platform-specific installer
        // For now, just mark as restart required
        *self.status.write() = UpdateStatus::RestartRequired;
        Ok(())
    }

    /// Start automatic update checking
    pub fn start_auto_check(self: Arc<Self>) {
        tokio::spawn(async move {
            let mut interval = interval(self.check_interval);
            loop {
                interval.tick().await;
                if let Err(e) = self.check_updates().await {
                    warn!("Auto-update check failed: {}", e);
                }
            }
        });
    }
}

/// Get current timestamp
fn current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Get current platform identifier
fn current_platform() -> String {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    format!("{}-{}", os, arch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_parsing() {
        let version = Version::parse("1.2.3").unwrap();
        assert_eq!(version.major, 1);
        assert_eq!(version.minor, 2);
        assert_eq!(version.patch, 3);
    }

    #[test]
    fn test_platform_identifier() {
        let platform = current_platform();
        assert!(platform.contains("-"));
    }
}