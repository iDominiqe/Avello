//! DPAPI-encrypted local Password Vault for Avello Browser.
//!
//! Stores saved and imported credentials encrypted at rest using Windows DPAPI
//! (`passwords_vault.dat`) and supports RFC-4180 CSV import/export compatible
//! with Chrome, Edge, Opera, Firefox, Brave, Vivaldi, and Yandex.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use tokio::fs;
use tracing::warn;

use crate::config::avello_project_dirs;
use crate::win_interop::{dpapi_protect, dpapi_unprotect};
use crate::Result as CrateResult;

/// A saved website credential entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedPasswordEntry {
    /// Unique identifier.
    #[serde(default)]
    pub id: String,
    /// Origin or login URL (e.g. `https://github.com/login`).
    pub origin_url: String,
    /// Human-friendly site name or domain.
    #[serde(default)]
    pub name: String,
    /// Account username or email.
    pub username: String,
    /// Account password.
    pub password: String,
    /// Optional user note.
    #[serde(default)]
    pub note: String,
    /// Provenance (`"avello"`, `"chrome"`, `"edge"`, `"opera"`, `"firefox"`, `"csv"`, etc.).
    #[serde(default = "default_source")]
    pub source_browser: String,
    /// Creation timestamp (Unix ms).
    #[serde(default)]
    pub created_at: u64,
    /// Last modification timestamp (Unix ms).
    #[serde(default)]
    pub updated_at: u64,
}

fn default_source() -> String {
    "avello".to_string()
}

/// Encrypted credential store persisted to `passwords_vault.dat`.
#[derive(Debug)]
pub struct PasswordVault {
    entries: DashMap<String, SavedPasswordEntry>,
    vault_path: PathBuf,
}

impl PasswordVault {
    /// Load and decrypt saved credentials from `passwords_vault.dat`.
    pub async fn new() -> Self {
        let vault_path = avello_project_dirs()
            .map(|d| d.data_dir().join("passwords_vault.dat"))
            .unwrap_or_else(|_| std::env::temp_dir().join("avello-passwords-vault.dat"));

        let entries = DashMap::new();
        if let Ok(cipher) = fs::read(&vault_path).await {
            if !cipher.is_empty() {
                match dpapi_unprotect(&cipher)
                    .ok()
                    .and_then(|plain| serde_json::from_slice::<Vec<SavedPasswordEntry>>(&plain).ok())
                {
                    Some(list) => {
                        for item in list {
                            entries.insert(item.id.clone(), item);
                        }
                    }
                    None => warn!("Could not decrypt passwords_vault.dat; starting empty"),
                }
            }
        }
        Self {
            entries,
            vault_path,
        }
    }

    /// Return all credentials sorted newest-first.
    pub fn list(&self) -> Vec<SavedPasswordEntry> {
        let mut all: Vec<SavedPasswordEntry> =
            self.entries.iter().map(|e| e.value().clone()).collect();
        all.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        all
    }

    /// Count stored credentials.
    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// Insert or update a credential entry.
    pub async fn upsert(&self, mut entry: SavedPasswordEntry) -> CrateResult<SavedPasswordEntry> {
        let now = now_ms();
        if entry.id.trim().is_empty() {
            entry.id = uuid::Uuid::new_v4().to_string();
        }
        if entry.name.trim().is_empty() {
            entry.name = domain_from_url(&entry.origin_url);
        }
        if entry.created_at == 0 {
            entry.created_at = now;
        }
        entry.updated_at = now;
        self.entries.insert(entry.id.clone(), entry.clone());
        self.save().await?;
        Ok(entry)
    }

    /// Merge a batch of credentials, skipping `(origin_host_or_url, username)` duplicates.
    pub async fn merge_bulk(&self, incoming: Vec<SavedPasswordEntry>) -> CrateResult<(usize, usize)> {
        let mut seen: HashSet<(String, String)> = self
            .entries
            .iter()
            .map(|e| {
                let v = e.value();
                (normalize_key_url(&v.origin_url), v.username.to_lowercase())
            })
            .collect();

        let now = now_ms();
        let mut added = 0usize;
        let mut skipped = 0usize;

        for mut item in incoming {
            if item.origin_url.trim().is_empty() && item.name.trim().is_empty() {
                continue;
            }
            if item.origin_url.trim().is_empty() {
                item.origin_url = item.name.clone();
            }
            let key = (
                normalize_key_url(&item.origin_url),
                item.username.to_lowercase(),
            );
            if seen.contains(&key) {
                skipped += 1;
                continue;
            }
            seen.insert(key);
            if item.id.trim().is_empty() {
                item.id = uuid::Uuid::new_v4().to_string();
            }
            if item.name.trim().is_empty() {
                item.name = domain_from_url(&item.origin_url);
            }
            if item.created_at == 0 {
                item.created_at = now;
            }
            item.updated_at = now;
            self.entries.insert(item.id.clone(), item);
            added += 1;
        }

        if added > 0 {
            self.save().await?;
        }
        Ok((added, skipped))
    }

    /// Delete a credential by ID.
    pub async fn remove(&self, id: &str) -> CrateResult<bool> {
        let existed = self.entries.remove(id).is_some();
        if existed {
            self.save().await?;
        }
        Ok(existed)
    }

    /// Remove all stored credentials.
    pub async fn clear(&self) -> CrateResult<()> {
        self.entries.clear();
        self.save().await?;
        Ok(())
    }

    /// Export all credentials in standard Chrome/Edge/Opera/Firefox CSV format.
    pub fn export_csv(&self) -> String {
        let mut out = String::from("name,url,username,password,note\n");
        for entry in self.list() {
            out.push_str(&format!(
                "{},{},{},{},{}\n",
                csv_escape(&entry.name),
                csv_escape(&entry.origin_url),
                csv_escape(&entry.username),
                csv_escape(&entry.password),
                csv_escape(&entry.note),
            ));
        }
        out
    }

    /// Import credentials from Chrome/Edge/Opera/Firefox CSV text.
    pub async fn import_csv(
        &self,
        csv_text: &str,
        source_browser: &str,
    ) -> CrateResult<(usize, usize)> {
        let parsed = parse_passwords_csv(csv_text, source_browser);
        self.merge_bulk(parsed).await
    }

    async fn save(&self) -> CrateResult<()> {
        if let Some(parent) = self.vault_path.parent() {
            fs::create_dir_all(parent).await?;
        }
        let json = serde_json::to_vec(&self.list())?;
        let protected = dpapi_protect(&json)?;
        fs::write(&self.vault_path, protected).await?;
        Ok(())
    }
}

/// Parse Chrome/Edge/Opera/Firefox/Bitwarden CSV passwords export cleanly.
pub fn parse_passwords_csv(csv_text: &str, source_browser: &str) -> Vec<SavedPasswordEntry> {
    let rows = parse_csv_rows(csv_text.trim_start_matches('\u{feff}'));
    if rows.is_empty() {
        return Vec::new();
    }

    let headers: Vec<String> = rows[0]
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let find_col = |names: &[&str]| -> Option<usize> {
        headers
            .iter()
            .position(|h| names.iter().any(|cand| h == cand))
    };

    let idx_name = find_col(&["name", "title", "site"]);
    let idx_url = find_col(&["url", "origin", "origin_url", "login_uri", "website", "hostname"]);
    let idx_user = find_col(&["username", "user", "login", "email", "login_username"]);
    let idx_pass = find_col(&["password", "pass", "login_password"]);
    let idx_note = find_col(&["note", "notes", "comment"]);

    let has_header = idx_url.is_some() || idx_pass.is_some() || idx_user.is_some();
    let start_row = if has_header { 1 } else { 0 };

    let now = now_ms();
    let mut entries = Vec::new();
    for row in rows.iter().skip(start_row) {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let get = |idx: Option<usize>, fallback: usize| -> String {
            idx.or(if !has_header { Some(fallback) } else { None })
                .and_then(|i| row.get(i))
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };

        let name = get(idx_name, 0);
        let url = get(idx_url, 1);
        let username = get(idx_user, 2);
        let password = get(idx_pass, 3);
        let note = get(idx_note, 4);

        if url.is_empty() && name.is_empty() && password.is_empty() {
            continue;
        }

        entries.push(SavedPasswordEntry {
            id: uuid::Uuid::new_v4().to_string(),
            origin_url: if url.is_empty() { name.clone() } else { url.clone() },
            name: if name.is_empty() {
                domain_from_url(&url)
            } else {
                name
            },
            username,
            password,
            note,
            source_browser: source_browser.to_string(),
            created_at: now,
            updated_at: now,
        });
    }
    entries
}

fn parse_csv_rows(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' => in_quotes = true,
                ',' => {
                    row.push(std::mem::take(&mut field));
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                _ => field.push(ch),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn normalize_key_url(url: &str) -> String {
    if let Ok(u) = url::Url::parse(url) {
        if let Some(host) = u.host_str() {
            return format!("{}://{}", u.scheme(), host.to_ascii_lowercase());
        }
    }
    url.trim().to_ascii_lowercase()
}

fn domain_from_url(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| url.to_string())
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
    fn test_csv_roundtrip_with_quotes_and_commas() {
        let csv = "\u{feff}name,url,username,password,note\nGitHub,https://github.com/login,user@mail.com,\"p@ss,word\"\"123\",\"line 1\"\n";
        let entries = parse_passwords_csv(csv, "chrome");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "GitHub");
        assert_eq!(entries[0].password, "p@ss,word\"123");
        assert_eq!(entries[0].source_browser, "chrome");
    }
}
