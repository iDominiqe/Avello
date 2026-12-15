//! Profile Management
//!
//! Handles isolated browser profiles with separate storage, settings, and data.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::{debug, info, warn};
use uuid::Uuid;

use crate::config::Config;
use crate::Result as CrateResult;

/// Profile manager for isolated browser profiles
#[derive(Debug)]
pub struct ProfileManager {
    /// Base directory for all profiles
    base_dir: PathBuf,
    /// Active profile ID
    active_profile_id: RwLock<String>,
    /// Loaded profiles cache
    profiles: RwLock<HashMap<String, Arc<Profile>>>,
    /// Configuration reference
    config: Arc<Config>,
}

/// Browser profile with isolated storage
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    /// Unique profile ID
    pub id: String,
    /// Human-readable name
    pub name: String,
    /// Profile directory path
    pub path: PathBuf,
    /// Whether this is the default profile
    pub is_default: bool,
    /// Whether this is an incognito profile
    pub incognito: bool,
    /// Profile creation timestamp
    pub created_at: u64,
    /// Last used timestamp
    pub last_used: u64,
    /// Profile-specific settings
    pub settings: ProfileSettings,
    /// Extensions installed in this profile
    pub extensions: Vec<String>,
}

/// Profile-specific settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileSettings {
    /// Homepage for this profile
    pub homepage: String,
    /// Search engine
    pub search_engine: String,
    /// Startup behavior
    pub startup_behavior: String,
    /// Content settings
    pub content_settings: ContentSettings,
    /// Privacy settings
    pub privacy: ProfilePrivacySettings,
}

/// Content settings per profile
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentSettings {
    pub cookies_allowed: bool,
    pub javascript_allowed: bool,
    pub images_allowed: bool,
    pub popups_allowed: bool,
    pub notifications_allowed: bool,
    pub location_allowed: bool,
    pub camera_allowed: bool,
    pub microphone_allowed: bool,
}

/// Privacy settings per profile
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfilePrivacySettings {
    pub block_third_party_cookies: bool,
    pub block_trackers: bool,
    pub block_fingerprinting: bool,
    pub do_not_track: bool,
    pub clear_on_exit: bool,
}

impl Default for ContentSettings {
    fn default() -> Self {
        Self {
            cookies_allowed: true,
            javascript_allowed: true,
            images_allowed: true,
            popups_allowed: false,
            notifications_allowed: false,
            location_allowed: false,
            camera_allowed: false,
            microphone_allowed: false,
        }
    }
}

impl Default for ProfilePrivacySettings {
    fn default() -> Self {
        Self {
            block_third_party_cookies: true,
            block_trackers: true,
            block_fingerprinting: true,
            do_not_track: true,
            clear_on_exit: false,
        }
    }
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self {
            homepage: "https://start.duckduckgo.com".to_string(),
            search_engine: "duckduckgo".to_string(),
            startup_behavior: "restore".to_string(),
            content_settings: ContentSettings::default(),
            privacy: ProfilePrivacySettings::default(),
        }
    }
}

impl ProfileManager {
    /// Create new profile manager
    pub async fn new(config: &Arc<Config>) -> CrateResult<Arc<Self>> {
        let base_dir = Self::profiles_base_dir(config)?;
        let active_profile_id = config.profile.active_profile.clone();

        let manager = Arc::new(Self {
            base_dir,
            active_profile_id: RwLock::new(active_profile_id),
            profiles: RwLock::new(HashMap::new()),
            config: config.clone(),
        });

        // Load existing profiles
        manager.load_profiles().await?;

        // Ensure default profile exists
        manager.ensure_default_profile().await?;
        if manager.get_active().is_err() {
            manager.set_active("default").await?;
        }

        info!("Profile manager initialized with {} profiles", manager.profiles.read().len());
        Ok(manager)
    }

    /// Get profiles base directory
    fn profiles_base_dir(config: &Config) -> CrateResult<PathBuf> {
        let dirs = crate::config::avello_project_dirs()?;
        let base = dirs.data_dir().join(&config.profile.profile_dir);
        std::fs::create_dir_all(&base)?;
        Ok(base)
    }

    /// Load all profiles from disk
    async fn load_profiles(&self) -> CrateResult<()> {
        let mut entries = fs::read_dir(&self.base_dir).await?;
        let mut profiles = self.profiles.write();

        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if path.is_dir() {
                let profile_json = path.join("profile.json");
                if profile_json.exists() {
                    let content = fs::read_to_string(&profile_json).await?;
                    if let Ok(mut profile) = serde_json::from_str::<Profile>(&content) {
                        if path.file_name().and_then(|n| n.to_str()) != Some(&profile.id) { continue; }
                        profile.path = path.clone();
                        profile.is_default = profile.id == "default";
                        profiles.insert(profile.id.clone(), Arc::new(profile));
                    }
                }
            }
        }

        Ok(())
    }

    /// Ensure default profile exists
    async fn ensure_default_profile(&self) -> CrateResult<()> {
        let has_default = self.profiles.read().contains_key("default");
        if !has_default {
            self.create_profile_internal("default", "Default", false).await?;
        }
        Ok(())
    }

    /// Create a new profile
    pub async fn create_profile(&self, name: &str) -> CrateResult<Arc<Profile>> {
        let id = Uuid::new_v4().to_string();
        self.create_profile_internal(&id, name, false).await
    }

    /// Create incognito profile
    pub async fn create_incognito_profile(&self) -> CrateResult<Arc<Profile>> {
        let id = format!("incognito-{}", Uuid::new_v4());
        self.create_profile_internal(&id, "Incognito", true).await
    }

    /// Internal profile creation
    async fn create_profile_internal(&self, id: &str, name: &str, incognito: bool) -> CrateResult<Arc<Profile>> {
        let profile_path = self.base_dir.join(id);
        fs::create_dir_all(&profile_path).await?;

        // Create subdirectories
        fs::create_dir_all(profile_path.join("cache")).await?;
        fs::create_dir_all(profile_path.join("storage")).await?;
        fs::create_dir_all(profile_path.join("extensions")).await?;

        let now = current_timestamp_ms();
        let profile = Profile {
            id: id.to_string(),
            name: name.to_string(),
            path: profile_path.clone(),
            is_default: id == "default",
            incognito,
            created_at: now,
            last_used: now,
            settings: ProfileSettings::default(),
            extensions: vec![],
        };

        // Save profile metadata
        self.save_profile(&profile).await?;

        let arc_profile = Arc::new(profile);
        self.profiles.write().insert(id.to_string(), arc_profile.clone());

        info!("Created profile: {} ({})", name, id);
        Ok(arc_profile)
    }

    /// Save profile to disk and refresh in-memory cache
    pub async fn save_profile(&self, profile: &Profile) -> CrateResult<()> {
        let profile_json = profile.path.join("profile.json");
        let content = serde_json::to_string_pretty(profile)?;
        fs::write(&profile_json, content).await?;
        self.profiles
            .write()
            .insert(profile.id.clone(), Arc::new(profile.clone()));
        Ok(())
    }

    /// Update profile settings in cache and persist to disk
    pub async fn update_profile_settings(&self, id: &str, settings: ProfileSettings) -> CrateResult<Arc<Profile>> {
        let mut updated = (*self.get_profile(id)?).clone();
        updated.settings = settings;
        self.save_profile(&updated).await?;
        self.get_profile(id)
    }

    /// Get active profile
    pub fn get_active(&self) -> CrateResult<Arc<Profile>> {
        let active_id = self.active_profile_id.read().clone();
        self.get_profile(&active_id)
    }

    /// Get profile by ID
    pub fn get_profile(&self, id: &str) -> CrateResult<Arc<Profile>> {
        let profiles = self.profiles.read();
        profiles.get(id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Profile not found: {}", id))
    }

    /// Set active profile
    pub async fn set_active(&self, id: &str) -> CrateResult<()> {
        if !self.profiles.read().contains_key(id) {
            return Err(anyhow::anyhow!("Profile not found: {}", id));
        }
        *self.active_profile_id.write() = id.to_string();
        info!("Active profile changed to: {}", id);
        Ok(())
    }

    /// List all profiles
    pub fn list_profiles(&self) -> Vec<Arc<Profile>> {
        self.profiles.read().values().cloned().collect()
    }

    /// Delete a profile
    pub async fn delete_profile(&self, id: &str) -> CrateResult<()> {
        if id == "default" {
            return Err(anyhow::anyhow!("Cannot delete default profile"));
        }

        let active_id = self.active_profile_id.read().clone();
        if active_id == id {
            return Err(anyhow::anyhow!("Cannot delete active profile"));
        }

        let profile = self.get_profile(id)?;
        if !profile.incognito {
            // Remove profile directory
            fs::remove_dir_all(&profile.path).await?;
        }

        self.profiles.write().remove(id);
        info!("Deleted profile: {}", id);
        Ok(())
    }

    /// Update profile last used timestamp
    pub async fn touch_profile(&self, id: &str) -> CrateResult<()> {
        let updated = {
            let mut profiles = self.profiles.write();
            if let Some(profile) = profiles.get_mut(id) {
                let mut updated = (**profile).clone();
                updated.last_used = current_timestamp_ms();
                let updated_arc = Arc::new(updated);
                *profile = updated_arc.clone();
                Some(updated_arc)
            } else {
                None
            }
        };
        if let Some(updated) = updated {
            self.save_profile(&updated).await?;
        }
        Ok(())
    }

    /// Get profile data directory (for WebView)
    pub fn profile_data_dir(&self, profile_id: &str) -> CrateResult<PathBuf> {
        let profile = self.get_profile(profile_id)?;
        Ok(profile.path.join("webview_data"))
    }

    /// Save all profiles
    pub async fn save_all(&self) -> CrateResult<()> {
        let profiles = self.profiles.read();
        for profile in profiles.values() {
            if !profile.incognito {
                self.save_profile(profile).await?;
            }
        }
        Ok(())
    }

    /// Get storage quota for profile (recursive across WebView2 data directories)
    pub async fn storage_quota(&self, profile_id: &str) -> CrateResult<StorageQuota> {
        let profile = self.get_profile(profile_id)?;
        let mut total_size = 0u64;
        let mut dirs = vec![profile.path.clone()];

        while let Some(dir) = dirs.pop() {
            let Ok(mut entries) = fs::read_dir(&dir).await else {
                continue;
            };
            while let Ok(Some(entry)) = entries.next_entry().await {
                if let Ok(meta) = entry.metadata().await {
                    if meta.is_dir() {
                        dirs.push(entry.path());
                    } else {
                        total_size += meta.len();
                    }
                }
            }
        }

        Ok(StorageQuota {
            used_bytes: total_size,
            quota_bytes: 1024 * 1024 * 1024, // 1GB default
            percentage: (total_size as f64 / (1024 * 1024 * 1024) as f64) * 100.0,
        })
    }
}

/// Storage quota information
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageQuota {
    pub used_bytes: u64,
    pub quota_bytes: u64,
    pub percentage: f64,
}

/// Get current timestamp in milliseconds
fn current_timestamp_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn test_profile_creation() {
        let temp_dir = TempDir::new().unwrap();
        let config = Arc::new(Config::default());
        let manager = Arc::new(ProfileManager {
            base_dir: temp_dir.path().to_path_buf(),
            active_profile_id: RwLock::new("default".to_string()),
            profiles: RwLock::new(HashMap::new()),
            config,
        });
        manager.ensure_default_profile().await.unwrap();
        let created = manager.create_profile("Work").await.unwrap();
        assert_eq!(created.name, "Work");
        assert!(manager.get_profile(&created.id).is_ok());
    }
}
