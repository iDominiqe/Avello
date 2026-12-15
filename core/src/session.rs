//! Atomic session and workspace persistence for Avello Browser.
//!
//! Saves open non-incognito tabs, workspaces, active tab selection, and
//! split-view state to `session.json` via temporary-file + atomic rename so
//! crashes never corrupt saved sessions.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::{debug, warn};

use crate::config::avello_project_dirs;
use crate::Result as CrateResult;

/// Workspace metadata persisted across browser restarts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceState {
    /// Unique workspace identifier.
    pub id: String,
    /// Display name of the workspace.
    pub name: String,
    /// Font Awesome / emoji icon token.
    pub icon: String,
    /// Accent color hex for the workspace badge.
    pub color: String,
    /// Creation timestamp in Unix milliseconds.
    pub created_at: u64,
}

/// Serializable tab state saved in `session.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedTab {
    /// Unique tab ID.
    pub id: String,
    /// Tab URL (`about:newtab`, `https://...`, etc.).
    pub url: String,
    /// Last known tab title.
    pub title: String,
    /// Optional cached favicon data URI or URL.
    #[serde(default)]
    pub favicon: Option<String>,
    /// Whether the tab is pinned.
    #[serde(default)]
    pub pinned: bool,
    /// Whether the tab is muted.
    #[serde(default)]
    pub muted: bool,
    /// Workspace ID that owns this tab.
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    /// Tab order index.
    #[serde(default)]
    pub index: usize,
    /// Optional tab group ID (`Avello Tab Groups`).
    #[serde(default)]
    pub group_id: Option<String>,
}

/// Visual color-coded group of tabs persisted in `session.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TabGroupState {
    /// Unique group identifier.
    pub id: String,
    /// Group label.
    pub title: String,
    /// Accent color hex for the group chip and tab highlight.
    pub color: String,
    /// Workspace ID that owns this group.
    #[serde(default = "default_workspace_id")]
    pub workspace_id: String,
    /// Whether the group pill is collapsed in the tab bar.
    #[serde(default)]
    pub collapsed: bool,
}

/// Serializable Split View layout state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "SplitWire")]
pub struct PersistedSplit {
    /// Whether split view is currently active.
    pub enabled: bool,
    /// Split orientation: `"vertical"` (side-by-side) or `"horizontal"` (top/bottom).
    pub orientation: String,
    /// Ordered tab IDs shared with the React client.
    pub pane_ids: [String; 2],
    /// Split ratio in `[0.2, 0.8]`.
    pub ratio: f64,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SplitWire {
    Current { enabled: bool, orientation: String, pane_ids: [String; 2], ratio: f64 },
    Legacy { enabled: bool, orientation: String, primary_tab_id: String, secondary_tab_id: String, ratio: f64 },
}

impl From<SplitWire> for PersistedSplit {
    fn from(value: SplitWire) -> Self {
        let (enabled, orientation, pane_ids, ratio) = match value {
            SplitWire::Current { enabled, orientation, pane_ids, ratio } => (enabled, orientation, pane_ids, ratio),
            SplitWire::Legacy { enabled, orientation, primary_tab_id, secondary_tab_id, ratio } =>
                (enabled, orientation, [primary_tab_id, secondary_tab_id], ratio),
        };
        Self { enabled, orientation, pane_ids, ratio: ratio.clamp(0.22, 0.78) }
    }
}

/// Full browser session snapshot stored on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionData {
    /// Schema version.
    #[serde(default = "default_version")]
    pub version: u32,
    /// Currently active tab ID.
    #[serde(default)]
    pub active_tab_id: Option<String>,
    /// Currently active workspace ID.
    #[serde(default = "default_workspace_id")]
    pub active_workspace_id: String,
    /// Configured workspaces.
    #[serde(default = "default_workspaces")]
    pub workspaces: Vec<WorkspaceState>,
    /// Non-incognito tabs in the session.
    #[serde(default)]
    pub tabs: Vec<PersistedTab>,
    /// Visual tab groups in the session.
    #[serde(default)]
    pub groups: Vec<TabGroupState>,
    /// Optional Split View state.
    #[serde(default)]
    pub split: Option<PersistedSplit>,
    /// Unix milliseconds when this session was saved.
    #[serde(default)]
    pub saved_at: u64,
}

fn default_version() -> u32 {
    1
}

fn default_workspace_id() -> String {
    "personal".to_string()
}

/// Build default starter workspaces.
pub fn default_workspaces() -> Vec<WorkspaceState> {
    let now = current_timestamp_ms();
    vec![
        WorkspaceState {
            id: "personal".to_string(),
            name: "Основное".to_string(),
            icon: "fa-solid fa-compass".to_string(),
            color: "#a855f7".to_string(),
            created_at: now,
        },
        WorkspaceState {
            id: "work".to_string(),
            name: "Работа".to_string(),
            icon: "fa-solid fa-briefcase".to_string(),
            color: "#06b6d4".to_string(),
            created_at: now,
        },
        WorkspaceState {
            id: "gaming".to_string(),
            name: "Игры".to_string(),
            icon: "fa-solid fa-gamepad".to_string(),
            color: "#10b981".to_string(),
            created_at: now,
        },
        WorkspaceState {
            id: "media".to_string(),
            name: "Отдых".to_string(),
            icon: "fa-solid fa-mug-hot".to_string(),
            color: "#ec4899".to_string(),
            created_at: now,
        },
    ]
}

impl Default for SessionData {
    fn default() -> Self {
        Self {
            version: 1,
            active_tab_id: None,
            active_workspace_id: default_workspace_id(),
            workspaces: default_workspaces(),
            tabs: vec![],
            groups: vec![],
            split: None,
            saved_at: current_timestamp_ms(),
        }
    }
}

/// Keep the original default session path. Other profiles never read it.
pub(crate) fn profile_session_path(profile: &crate::profile::Profile) -> PathBuf {
    if profile.is_default {
        if let Ok(path) = session_file_path() { return path; }
    }
    profile.path.join("session.json")
}

/// Resolve the path to `session.json` inside Avello's data directory.
pub fn session_file_path() -> CrateResult<PathBuf> {
    let dirs = avello_project_dirs()?;
    let data_dir = dirs.data_dir().to_path_buf();
    std::fs::create_dir_all(&data_dir)?;
    Ok(data_dir.join("session.json"))
}

/// Load persisted session from `path` (returns `None` if missing or unreadable).
pub async fn load_session_from(path: &PathBuf) -> Option<SessionData> {
    let raw = match fs::read_to_string(path).await {
        Ok(s) => s,
        Err(_) => return None,
    };
    match serde_json::from_str::<SessionData>(&raw) {
        Ok(mut data) => {
            if data.workspaces.is_empty() {
                data.workspaces = default_workspaces();
            }
            if data.active_workspace_id.is_empty() {
                data.active_workspace_id = data.workspaces[0].id.clone();
            }
            Some(data)
        }
        Err(e) => {
            warn!("Failed to parse session.json: {}", e);
            None
        }
    }
}

/// Atomically persist `session` to `path` via write-to-temp + rename.
pub async fn save_session_to(path: &PathBuf, session: &SessionData) -> CrateResult<()> {
    static WRITER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = WRITER.lock().await;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let mut sanitized = session.clone();
    for tab in &mut sanitized.tabs {
        tab.favicon = None;
    }
    sanitized.split = sanitized.split.filter(|split| {
        split.enabled && split.pane_ids[0] != split.pane_ids[1]
            && split.pane_ids.iter().all(|id| sanitized.tabs.iter().any(|t| &t.id == id))
    });
    sanitized.saved_at = current_timestamp_ms();
    if sanitized.workspaces.is_empty() {
        sanitized.workspaces = default_workspaces();
    }

    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_vec(&sanitized).context("Failed to serialize session")?;
    fs::write(&tmp_path, json).await.context("Failed to write temp session")?;

    // Replace in one operation. On failure keep the previous snapshot intact.
    fs::rename(&tmp_path, path)
        .await
        .context("Failed to finalize session.json")?;
    debug!("Saved session ({} tabs)", sanitized.tabs.len());
    Ok(())
}

/// Remove persisted session file at `path`.
pub async fn clear_session_at(path: &PathBuf) -> CrateResult<()> {
    if path.exists() {
        fs::remove_file(path).await?;
    }
    Ok(())
}

fn current_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn split_roundtrips_current_and_legacy_without_inline_images() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.json");
        for split in [
            serde_json::json!({"enabled":true, "orientation":"vertical", "pane_ids":["a","b"], "ratio":0.4}),
            serde_json::json!({"enabled":true, "orientation":"vertical", "primary_tab_id":"a","secondary_tab_id":"b", "ratio":0.4}),
        ] {
            let input: SessionData = serde_json::from_value(serde_json::json!({
                "split":split, "tabs":[{"id":"a","url":"https://a.test","title":"A","favicon":"data:image/png;base64,TEST"},
                 {"id":"b","url":"https://b.test","title":"B"}]
            })).unwrap();
            save_session_to(&path,&input).await.unwrap();
            let loaded = load_session_from(&path).await.unwrap();
            assert!(loaded.tabs[0].favicon.is_none());
            let wire = serde_json::to_value(loaded).unwrap();
            assert_eq!(wire["split"]["pane_ids"],serde_json::json!(["a","b"]));
        }
    }

    #[tokio::test]
    async fn test_session_roundtrip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("session.json");
        let session = SessionData {
            version: 1,
            active_tab_id: Some("tab-1".to_string()),
            active_workspace_id: "work".to_string(),
            workspaces: default_workspaces(),
            tabs: vec![PersistedTab {
                id: "tab-1".to_string(),
                url: "https://github.com".to_string(),
                title: "GitHub".to_string(),
                favicon: None,
                pinned: true,
                muted: false,
                workspace_id: "work".to_string(),
                index: 0,
                group_id: Some("grp-dev".to_string()),
            }],
            groups: vec![TabGroupState {
                id: "grp-dev".to_string(),
                title: "Dev".to_string(),
                color: "#06b6d4".to_string(),
                workspace_id: "work".to_string(),
                collapsed: false,
            }],
            split: None,
            saved_at: 0,
        };
        save_session_to(&path, &session).await.unwrap();
        let loaded = load_session_from(&path).await.unwrap();
        assert_eq!(loaded.tabs.len(), 1);
        assert_eq!(loaded.tabs[0].url, "https://github.com");
        assert_eq!(loaded.tabs[0].group_id.as_deref(), Some("grp-dev"));
        assert_eq!(loaded.groups.len(), 1);
        assert_eq!(loaded.active_workspace_id, "work");
    }
}
