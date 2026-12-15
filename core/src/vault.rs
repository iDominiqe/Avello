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

    /// Return credentials matching `page_url`'s origin/registrable domain (HTTPS/localhost safe).
    pub fn credentials_for_url(&self, page_url: &str) -> Vec<SavedPasswordEntry> {
        let Ok(parsed) = url::Url::parse(page_url) else {
            return Vec::new();
        };
        let scheme = parsed.scheme();
        let Some(page_host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
            return Vec::new();
        };
        let is_local = matches!(page_host.as_str(), "localhost" | "127.0.0.1" | "::1" | "[::1]");
        if scheme != "https" && scheme != "http" {
            return Vec::new();
        }
        let page_base = registrable_host(&page_host);

        let mut scored: Vec<(u8, SavedPasswordEntry)> = self
            .entries
            .iter()
            .filter_map(|e| {
                let entry = e.value();
                if entry.password.is_empty() && entry.username.is_empty() {
                    return None;
                }
                let entry_parsed = url::Url::parse(&entry.origin_url).ok();
                let entry_scheme = entry_parsed.as_ref().map(|u| u.scheme()).unwrap_or("https");
                let entry_host = entry_parsed
                    .as_ref()
                    .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
                    .unwrap_or_else(|| entry.origin_url.trim().to_ascii_lowercase());

                // Only fill over plain HTTP if local or if saved credential explicitly targets same HTTP host
                if scheme == "http" && !is_local && !(entry_scheme == "http" && entry_host == page_host) {
                    return None;
                }

                let page_no_www = page_host.strip_prefix("www.").unwrap_or(&page_host);
                let entry_no_www = entry_host.strip_prefix("www.").unwrap_or(&entry_host);

                let rank = if entry_no_www == page_no_www {
                    2
                } else if registrable_host(&entry_host) == page_base && !page_base.is_empty() {
                    1
                } else {
                    return None;
                };
                Some((rank, entry.clone()))
            })
            .collect();

        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.updated_at.cmp(&a.1.updated_at))
        });

        let mut seen = HashSet::new();
        scored
            .into_iter()
            .filter_map(|(_, entry)| {
                let key = (entry.username.to_lowercase(), entry.password.clone());
                if seen.insert(key) {
                    Some(entry)
                } else {
                    None
                }
            })
            .collect()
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

fn registrable_host(host: &str) -> String {
    let clean = host.trim_start_matches("www.").to_ascii_lowercase();
    if clean.is_empty() {
        return clean;
    }
    if let Some(d) = psl::domain(clean.as_bytes()) {
        if let Ok(s) = std::str::from_utf8(d.as_bytes()) {
            return s.to_string();
        }
    }
    clean
}

fn normalize_key_url(url: &str) -> String {
    if let Ok(u) = url::Url::parse(url) {
        if let Some(host) = u.host_str() {
            let h = host.to_ascii_lowercase();
            let clean = h.strip_prefix("www.").unwrap_or(&h);
            return format!("{}://{}", u.scheme(), clean);
        }
    }
    url.trim().to_ascii_lowercase()
}

/// Build an isolated DOM autofill + credential picker script for a specific page's saved accounts.
pub fn build_autofill_script(
    entries: &[SavedPasswordEntry],
    force_fill_index: Option<usize>,
) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let payload: Vec<serde_json::Value> = entries
        .iter()
        .take(12)
        .map(|e| {
            serde_json::json!({
                "username": e.username,
                "password": e.password,
                "name": if e.name.is_empty() { e.origin_url.clone() } else { e.name.clone() },
            })
        })
        .collect();
    let creds_json = serde_json::to_string(&payload).ok()?;
    let force_idx_js = match force_fill_index {
        Some(i) => i.to_string(),
        None => "null".to_string(),
    };
    Some(format!(
        r#"(() => {{
  const __AVELLO_CREDS = {creds_json};
  const __FORCE_IDX = {force_idx_js};
  if (!Array.isArray(__AVELLO_CREDS) || __AVELLO_CREDS.length === 0) return;

  function setNativeVal(el, val) {{
    if (!el || val == null) return;
    try {{
      const desc = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
      if (desc && typeof desc.set === 'function') {{
        desc.set.call(el, val);
      }} else {{
        el.value = val;
      }}
      el.dispatchEvent(new Event('input', {{ bubbles: true }}));
      el.dispatchEvent(new Event('change', {{ bubbles: true }}));
    }} catch (_) {{}}
  }}

  function isVisible(el) {{
    if (!el) return false;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) return false;
    const st = getComputedStyle(el);
    return st.display !== 'none' && st.visibility !== 'hidden' && !el.disabled && !el.readOnly;
  }}

  function findLoginPair(anchorInput) {{
    const scope = (anchorInput && anchorInput.form) || document;
    const pwInputs = Array.from(scope.querySelectorAll('input[type="password"]')).filter(isVisible);
    const pw = anchorInput && anchorInput.type === 'password' ? anchorInput : (pwInputs[0] || null);
    const userCandidates = Array.from(scope.querySelectorAll(
      'input[type="email"], input[type="text"], input[type="tel"], input:not([type])'
    )).filter(el => {{
      if (!isVisible(el) || el.type === 'password') return false;
      const ac = (el.autocomplete || '').toLowerCase();
      const hint = (el.name + ' ' + el.id + ' ' + el.placeholder + ' ' + el.getAttribute('aria-label')).toLowerCase();
      if (el === anchorInput) return true;
      if (ac.includes('user') || ac.includes('email')) return true;
      return /(user|login|email|mail|account|phone|id|логин|почт)/.test(hint) || !!pw;
    }});
    let user = null;
    if (anchorInput && anchorInput.type !== 'password' && userCandidates.includes(anchorInput)) {{
      user = anchorInput;
    }} else if (userCandidates.length > 0) {{
      user = userCandidates[userCandidates.length - 1];
    }}
    return {{ user, pw }};
  }}

  function applyCredential(cred, anchor, onlyIfEmpty) {{
    if (!cred) return false;
    const pair = findLoginPair(anchor);
    if (!pair.user && !pair.pw) return false;
    let changed = false;
    if (pair.user && cred.username && (!onlyIfEmpty || !pair.user.value)) {{
      setNativeVal(pair.user, cred.username);
      changed = true;
    }}
    if (pair.pw && cred.password && (!onlyIfEmpty || !pair.pw.value)) {{
      setNativeVal(pair.pw, cred.password);
      changed = true;
    }}
    return changed;
  }}

  if (__FORCE_IDX !== null && __AVELLO_CREDS[__FORCE_IDX]) {{
    applyCredential(__AVELLO_CREDS[__FORCE_IDX], document.activeElement, false);
    return;
  }}

  if (window.__AVELLO_AUTOFILL_INSTALLED__) {{
    if (__AVELLO_CREDS.length === 1) {{
      applyCredential(__AVELLO_CREDS[0], null, true);
    }}
    return;
  }}
  window.__AVELLO_AUTOFILL_INSTALLED__ = true;

  let host = null;
  let shadow = null;
  let activeAnchor = null;

  function removePicker() {{
    if (host) host.style.display = 'none';
  }}

  function showPickerFor(inputEl) {{
    if (!isVisible(inputEl)) return;
    activeAnchor = inputEl;
    if (!host) {{
      host = document.createElement('div');
      host.id = '__avello_autofill_host';
      host.style.cssText = 'position:fixed;z-index:2147483646;display:none;pointer-events:auto;';
      shadow = host.attachShadow({{ mode: 'closed' }});
      (document.documentElement || document.body).appendChild(host);
    }}
    const rect = inputEl.getBoundingClientRect();
    host.style.left = Math.max(8, Math.min(window.innerWidth - 280, rect.left)) + 'px';
    host.style.top = Math.min(window.innerHeight - 180, rect.bottom + 6) + 'px';
    host.style.display = 'block';

    shadow.innerHTML = '';
    const style = document.createElement('style');
    style.textContent = `
      .wrap {{ min-width:240px; max-width:300px; padding:6px; border-radius:14px; background:rgba(15,23,42,0.94); color:#f8fafc; border:1px solid rgba(255,255,255,0.18); box-shadow:0 16px 40px rgba(0,0,0,0.48); backdrop-filter:blur(18px); font-family:system-ui,-apple-system,Segoe UI,sans-serif; }}
      .hdr {{ font-size:10px; font-weight:700; letter-spacing:0.06em; text-transform:uppercase; color:#94a3b8; padding:4px 8px 6px; }}
      .btn {{ display:flex; flex-direction:column; align-items:flex-start; width:100%; border:none; background:transparent; color:#f8fafc; padding:7px 9px; border-radius:10px; cursor:pointer; text-align:left; }}
      .btn:hover {{ background:rgba(168,85,247,0.28); }}
      .usr {{ font-size:12.5px; font-weight:600; }}
      .sub {{ font-size:10.5px; color:#94a3b8; margin-top:1px; }}
    `;
    const wrap = document.createElement('div');
    wrap.className = 'wrap';
    const hdr = document.createElement('div');
    hdr.className = 'hdr';
    hdr.textContent = '🔑 Avello Vault';
    wrap.appendChild(hdr);
    __AVELLO_CREDS.forEach((c) => {{
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'btn';
      const u = document.createElement('span');
      u.className = 'usr';
      u.textContent = c.username || '(без логина)';
      const s = document.createElement('span');
      s.className = 'sub';
      s.textContent = (c.name || 'Avello') + ' • ••••••••';
      b.appendChild(u);
      b.appendChild(s);
      b.addEventListener('mousedown', (ev) => {{
        ev.preventDefault();
        applyCredential(c, activeAnchor, false);
        removePicker();
      }});
      wrap.appendChild(b);
    }});
    shadow.appendChild(style);
    shadow.appendChild(wrap);
  }}

  function isAuthField(el) {{
    if (!el || el.tagName !== 'INPUT') return false;
    if (el.type === 'password') return true;
    if (el.type === 'email') return true;
    if (el.type === 'text' || el.type === 'tel' || !el.type) {{
      const ac = (el.autocomplete || '').toLowerCase();
      const hint = (el.name + ' ' + el.id + ' ' + el.placeholder + ' ' + el.getAttribute('aria-label')).toLowerCase();
      return ac.includes('user') || ac.includes('email') || /(user|login|email|mail|account|логин|почт)/.test(hint);
    }}
    return false;
  }}

  document.addEventListener('focusin', (e) => {{
    if (isAuthField(e.target)) showPickerFor(e.target);
  }}, true);

  document.addEventListener('click', (e) => {{
    if (isAuthField(e.target)) showPickerFor(e.target);
    else if (host && e.target !== host) removePicker();
  }}, true);

  document.addEventListener('scroll', removePicker, true);

  function tryAutoSingleFill() {{
    if (__AVELLO_CREDS.length !== 1) return;
    const pair = findLoginPair(null);
    if (pair.pw && pair.pw.value === '') {{
      applyCredential(__AVELLO_CREDS[0], pair.pw, true);
    }}
  }}

  tryAutoSingleFill();
  let autoTimers = 0;
  const obs = new MutationObserver(() => {{
    if (autoTimers++ < 25) tryAutoSingleFill();
  }});
  if (document.body || document.documentElement) {{
    obs.observe(document.body || document.documentElement, {{ childList: true, subtree: true }});
  }}
}})()"#,
        creds_json = creds_json,
        force_idx_js = force_idx_js
    ))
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

    #[test]
    fn test_credentials_for_url_matches_domain_and_builds_script() {
        let vault = PasswordVault {
            entries: DashMap::new(),
            vault_path: PathBuf::from("nonexistent.dat"),
        };
        vault.entries.insert(
            "1".into(),
            SavedPasswordEntry {
                id: "1".into(),
                origin_url: "https://github.com/login".into(),
                name: "GitHub".into(),
                username: "octocat".into(),
                password: "secret".into(),
                note: String::new(),
                source_browser: "avello".into(),
                created_at: 10,
                updated_at: 20,
            },
        );
        vault.entries.insert(
            "2".into(),
            SavedPasswordEntry {
                id: "2".into(),
                origin_url: "https://evil.example.org".into(),
                name: "Evil".into(),
                username: "other".into(),
                password: "bad".into(),
                note: String::new(),
                source_browser: "avello".into(),
                created_at: 10,
                updated_at: 20,
            },
        );
        let matched = vault.credentials_for_url("https://gist.github.com/auth");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].username, "octocat");
        let js = build_autofill_script(&matched, None).unwrap();
        assert!(js.contains("octocat"));
        assert!(!js.contains("evil.example.org"));
    }
}
