//! Download history tracking and Windows Explorer file reveal helpers.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use tracing::debug;
use crate::profile::Profile;
use crate::Result as CrateResult;

/// Single download entry tracked across sessions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadEntry {
    /// Unique download ID.
    pub id: String,
    /// Origin URL of the downloaded file.
    pub url: String,
    /// Display filename.
    pub filename: String,
    /// Destination filesystem path.
    pub path: String,
    /// Download state: `"in_progress"`, `"completed"`, `"cancelled"`, or `"interrupted"`.
    pub state: String,
    /// Start timestamp in Unix milliseconds.
    pub start_time: u64,
    /// Completion timestamp in Unix milliseconds, if finished.
    #[serde(default)]
    pub end_time: Option<u64>,
    /// File size in bytes when known.
    #[serde(default)]
    pub total_bytes: u64,
}

/// Manages active & persisted browser downloads.
#[derive(Debug)]
pub struct DownloadManager {
    items: DashMap<String, DownloadEntry>,
    store_path: PathBuf,
    writer: tokio::sync::Mutex<()>,
}

impl DownloadManager {
    /// Use separate stores and import the old shared log only in the default profile.
    pub async fn open(profile: &Profile) -> CrateResult<Self> {
        let store_path = profile.path.join("avello.sqlite");
        let path = store_path.clone();
        let legacy = profile.is_default;
        let items = tokio::task::spawn_blocking(move || -> CrateResult<_> {
            let list = match crate::library::read(&path,"downloads")? {
                Some(rows) => rows,
                None if legacy => {
                    let old = crate::config::avello_project_dirs()?.data_dir().join("downloads.json");
                    if old.is_file() { serde_json::from_slice(&std::fs::read(old)?)? } else { vec![] }
                }
                None => vec![],
            };
            let items = DashMap::new();
            for value in list {
                let mut entry:DownloadEntry = serde_json::from_value(value)?;
                if entry.state == "in_progress" { entry.state = "interrupted".into(); }
                items.insert(entry.id.clone(), entry);
            }
            Ok(items)
        }).await??;
        let manager = Self { items, store_path, writer: tokio::sync::Mutex::new(()) };
        manager.save().await?;
        Ok(manager)
    }

    /// Return all tracked downloads sorted newest-first.
    pub fn list(&self) -> Vec<DownloadEntry> {
        let mut all: Vec<DownloadEntry> = self.items.iter().map(|e| e.value().clone()).collect();
        all.sort_by(|a, b| b.start_time.cmp(&a.start_time));
        all
    }

    /// Record a newly started download and return the created entry.
    pub fn record_started(&self, url: &str, dest_path: &std::path::Path) -> DownloadEntry {
        let filename = dest_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("download")
            .to_string();
        let entry = DownloadEntry {
            id: uuid::Uuid::new_v4().to_string(),
            url: url.to_string(),
            filename,
            path: dest_path.to_string_lossy().to_string(),
            state: "in_progress".to_string(),
            start_time: now_ms(),
            end_time: None,
            total_bytes: 0,
        };
        self.items.insert(entry.id.clone(), entry.clone());
        debug!("Download started");
        entry
    }

    /// Update the matching active download on completion or failure.
    pub fn record_finished(
        &self,
        url: &str,
        path: Option<&std::path::Path>,
        success: bool,
    ) -> Option<DownloadEntry> {
        let path_str = path.map(|p| p.to_string_lossy().to_string());
        let target_id = self
            .items
            .iter()
            .filter(|e| {
                e.value().state == "in_progress"
                    && (e.value().url == url
                        || path_str.as_deref() == Some(e.value().path.as_str()))
            })
            .max_by_key(|e| e.value().start_time)
            .map(|e| e.key().clone());

        if let Some(id) = target_id {
            if let Some(mut entry) = self.items.get_mut(&id) {
                if let Some(ref ps) = path_str {
                    entry.path = ps.clone();
                }
                entry.state = if success { "completed" } else { "interrupted" }.to_string();
                entry.end_time = Some(now_ms());
                if success {
                    if let Ok(meta) = std::fs::metadata(&entry.path) {
                        entry.total_bytes = meta.len();
                    }
                }
                return Some(entry.clone());
            }
        }
        None
    }

    /// Remove a download entry by ID.
    pub fn remove(&self, id: &str) {
        self.items.remove(id);
    }

    /// Remove all non-active download entries.
    pub fn clear_completed(&self) {
        self.items.retain(|_, v| v.state == "in_progress");
    }

    /// Persist download history to disk.
    pub async fn save(&self) -> CrateResult<()> {
        let _writer = self.writer.lock().await;
        let path = self.store_path.clone();
        let items = self.list();
        tokio::task::spawn_blocking(move || {
            let ids = items.iter().map(|item|item.id.clone()).collect::<Vec<_>>();
            let data = items.into_iter().map(serde_json::to_value).collect::<Result<Vec<_>,_>>()?;
            crate::library::write(&path,"downloads",&ids,&data)
        }).await?
    }
}

/// Resolve user's default Downloads directory safely.
pub fn default_download_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir)
}

/// Reveal a downloaded file in Windows Explorer / OS file manager.
pub fn open_in_folder(path_str: &str) -> CrateResult<()> {
    let path = PathBuf::from(path_str);
    #[cfg(target_os = "windows")]
    {
        if path.exists() {
            std::process::Command::new("explorer")
                .args(["/select,", &path.to_string_lossy()])
                .spawn()?;
        } else if let Some(parent) = path.parent() {
            if parent.exists() {
                std::process::Command::new("explorer").arg(parent).spawn()?;
            }
        }
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
        Ok(())
    }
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
    fn test_download_lifecycle() {
        let mgr = DownloadManager {
            items: DashMap::new(),
            store_path: std::env::temp_dir().join("test-dl-unused.json"),
            writer: tokio::sync::Mutex::new(()),
        };
        let started = mgr.record_started(
            "https://example.com/file.zip",
            std::path::Path::new("file.zip"),
        );
        assert_eq!(started.state, "in_progress");
        let finished = mgr
            .record_finished(
                "https://example.com/file.zip",
                Some(std::path::Path::new("file.zip")),
                true,
            )
            .unwrap();
        assert_eq!(finished.state, "completed");
        assert_eq!(mgr.list().len(), 1);
    }
}
