//! Local userscripts manager & URL glob matcher for Avello Browser.
//!
//! Stores user scripts in `userscripts.json` and evaluates enabled scripts
//! safely inside matching web tabs without external store dependencies.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::warn;

use crate::config::avello_project_dirs;
use crate::Result as CrateResult;

/// A local custom JS userscript entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Userscript {
    /// Unique identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Match glob patterns (`*://*/*`, `*://*.github.com/*`, `<all_urls>`).
    #[serde(default = "default_matches")]
    pub matches: Vec<String>,
    /// Whether the script is active.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Raw JavaScript code executed inside matching frames.
    pub code: String,
    /// Execution phase (`"document-start"` or `"document-end"`).
    #[serde(default = "default_run_at")]
    pub run_at: String,
    /// Creation timestamp in Unix milliseconds.
    #[serde(default)]
    pub created_at: u64,
}

fn default_matches() -> Vec<String> {
    vec!["*://*/*".to_string()]
}

fn default_true() -> bool {
    true
}

fn default_run_at() -> String {
    "document-end".to_string()
}

/// Manages local JavaScript userscripts persisted to `userscripts.json`.
#[derive(Debug)]
pub struct UserscriptManager {
    scripts: DashMap<String, Userscript>,
    store_path: PathBuf,
}

impl UserscriptManager {
    /// Load saved userscripts from `userscripts.json` (creates an empty store if missing).
    pub async fn new() -> Self {
        let store_path = avello_project_dirs()
            .map(|d| d.data_dir().join("userscripts.json"))
            .unwrap_or_else(|_| std::env::temp_dir().join("avello-userscripts.json"));

        let scripts = DashMap::new();
        if let Ok(raw) = fs::read_to_string(&store_path).await {
            if let Ok(list) = serde_json::from_str::<Vec<Userscript>>(&raw) {
                for item in list {
                    scripts.insert(item.id.clone(), item);
                }
            }
        }
        Self {
            scripts,
            store_path,
        }
    }

    /// Return all userscripts sorted newest-first.
    pub fn list(&self) -> Vec<Userscript> {
        let mut all: Vec<Userscript> = self.scripts.iter().map(|e| e.value().clone()).collect();
        all.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        all
    }

    /// Create or update a userscript.
    pub async fn upsert(&self, mut script: Userscript) -> CrateResult<Userscript> {
        if script.id.trim().is_empty() {
            script.id = uuid::Uuid::new_v4().to_string();
        }
        if script.created_at == 0 {
            script.created_at = now_ms();
        }
        if script.matches.is_empty() {
            script.matches = default_matches();
        }
        self.scripts.insert(script.id.clone(), script.clone());
        self.save().await?;
        Ok(script)
    }

    /// Enable or disable an existing userscript.
    pub async fn toggle(&self, id: &str, enabled: bool) -> CrateResult<Option<Userscript>> {
        let updated = if let Some(mut item) = self.scripts.get_mut(id) {
            item.enabled = enabled;
            Some(item.clone())
        } else {
            None
        };
        if updated.is_some() {
            self.save().await?;
        }
        Ok(updated)
    }

    /// Delete a userscript by ID.
    pub async fn remove(&self, id: &str) -> CrateResult<()> {
        self.scripts.remove(id);
        self.save().await?;
        Ok(())
    }

    /// Collect enabled scripts matching `url` and `phase` (`"document-start"` or `"document-end"`).
    pub fn matching_js_for_url(&self, url: &str, phase: &str) -> Option<String> {
        let matched: Vec<String> = self
            .scripts
            .iter()
            .filter(|e| {
                let s = e.value();
                s.enabled
                    && s.run_at == phase
                    && !s.code.trim().is_empty()
                    && s.matches.iter().any(|pat| url_matches_pattern(url, pat))
            })
            .map(|e| {
                let s = e.value();
                format!(
                    "try {{ (() => {{\n{}\n}})(); }} catch (err) {{ console.error('[Avello Userscript: {}]', err); }}",
                    s.code,
                    s.name.replace('\'', "")
                )
            })
            .collect();

        if matched.is_empty() {
            None
        } else {
            Some(matched.join("\n"))
        }
    }

    async fn save(&self) -> CrateResult<()> {
        if let Some(parent) = self.store_path.parent() {
            fs::create_dir_all(parent).await?;
        }
        let json = serde_json::to_string_pretty(&self.list())?;
        if let Err(e) = fs::write(&self.store_path, json).await {
            warn!("Failed to save userscripts.json: {}", e);
        }
        Ok(())
    }
}

/// Match URL against Chrome/Userscript glob syntax (`*`, `<all_urls>`, `*://*.example.com/*`).
pub fn url_matches_pattern(url: &str, pattern: &str) -> bool {
    let pat = pattern.trim();
    if pat == "<all_urls>" || pat == "*" {
        return url.starts_with("http://") || url.starts_with("https://");
    }
    if wildcard_match(pat, url) {
        return true;
    }
    if pat.contains("://*.") {
        let apex = pat.replacen("://*.", "://", 1);
        return wildcard_match(&apex, url);
    }
    false
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None::<usize>, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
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
    fn test_url_pattern_matching() {
        assert!(url_matches_pattern("https://github.com/iDominiqe/Avello", "*://*.github.com/*"));
        assert!(url_matches_pattern("https://github.com/iDominiqe/Avello", "*://github.com/*"));
        assert!(url_matches_pattern("https://example.org/", "<all_urls>"));
        assert!(!url_matches_pattern("https://gitlab.com/", "*://*.github.com/*"));
    }
}
