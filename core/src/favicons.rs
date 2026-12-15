//! Privacy-first local favicon fetcher & disk cache.
//!
//! Fetches favicons directly from the site's own origin (never leaks visited
//! domains to third-party services such as `google.com/s2/favicons`), skips
//! network requests completely in Incognito tabs, and caches results as data URIs
//! under the local cache directory.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use dashmap::DashMap;
use tracing::debug;

use crate::config::avello_project_dirs;
use crate::privacy::{InspectorPurpose, TelemetryGuard};

const MAX_FAVICON_BYTES: usize = 128 * 1024;

/// Thread-safe in-memory and disk-backed favicon cache.
#[derive(Debug)]
pub struct FaviconCache {
    mem: DashMap<String, Option<String>>,
    cache_dir: PathBuf,
    client: reqwest::Client,
    permits: tokio::sync::Semaphore,
    telemetry: Arc<TelemetryGuard>,
}

impl FaviconCache {
    /// Initialize [`FaviconCache`] backed by the system cache directory.
    pub fn new(telemetry: Arc<TelemetryGuard>) -> Self {
        let cache_dir = avello_project_dirs()
            .map(|d| d.cache_dir().join("favicons"))
            .unwrap_or_else(|_| std::env::temp_dir().join("avello-favicons"));
        let _ = std::fs::create_dir_all(&cache_dir);

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .redirect(reqwest::redirect::Policy::limited(3))
            .user_agent(format!("Avello-Browser/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        Self {
            mem: DashMap::new(),
            cache_dir,
            client,
            permits: tokio::sync::Semaphore::new(4),
            telemetry,
        }
    }

    /// Resolve a favicon data URI for `url`. Returns `None` for internal or incognito tabs.
    pub async fn get_or_fetch(&self, raw_url: &str, incognito: bool) -> Option<String> {
        if incognito || (!raw_url.starts_with("http://") && !raw_url.starts_with("https://")) {
            return None;
        }
        let parsed = url::Url::parse(raw_url).ok()?;
        let host = parsed.host_str()?.to_ascii_lowercase();
        let scheme = parsed.scheme();

        if let Some(cached) = self.mem.get(&host) {
            return cached.clone();
        }

        let disk_path = self.disk_path(&host);
        if let Ok(cached_uri) = tokio::fs::read_to_string(&disk_path).await {
            if cached_uri.starts_with("data:image/") {
                self.remember(host, Some(cached_uri.clone()));
                return Some(cached_uri);
            }
        }

        let port_part = parsed
            .port()
            .map(|p| format!(":{p}"))
            .unwrap_or_default();
        let favicon_url = format!("{scheme}://{host}{port_part}/favicon.ico");

        let fetched = self
            .telemetry
            .guarded_request_with_target(&favicon_url, InspectorPurpose::Favicon, "GET", || {
                self.fetch_origin_icon(&favicon_url)
            })
            .await
            .ok()
            .flatten()
            .flatten();

        if let Some(ref data_uri) = fetched {
            let _ = tokio::fs::write(&disk_path, data_uri).await;
        }
        self.remember(host, fetched.clone());
        fetched
    }

    fn remember(&self, host: String, icon: Option<String>) {
        if self.mem.len() >= 256 {
            let oldest = self.mem.iter().next().map(|entry| entry.key().clone());
            if let Some(key) = oldest { self.mem.remove(&key); }
        }
        self.mem.insert(host, icon);
    }

    /// Clear both in-memory and disk favicon caches.
    pub async fn clear(&self) {
        self.mem.clear();
        if self.cache_dir.exists() {
            let _ = tokio::fs::remove_dir_all(&self.cache_dir).await;
            let _ = tokio::fs::create_dir_all(&self.cache_dir).await;
        }
    }

    fn disk_path(&self, host: &str) -> PathBuf {
        let safe: String = host
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.cache_dir.join(format!("{safe}.uri"))
    }

    async fn fetch_origin_icon(&self, favicon_url: &str) -> anyhow::Result<Option<String>> {
        let _permit = self.permits.acquire().await?;
        let mut resp = self.client.get(favicon_url).send().await?;
        if !resp.status().is_success() {
            return Ok(None);
        }

        let header_mime = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase());

        if let Some(len) = resp.content_length() {
            if len as usize > MAX_FAVICON_BYTES {
                return Ok(None);
            }
        }

        let mut bytes = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            if bytes.len() + chunk.len() > MAX_FAVICON_BYTES { return Ok(None); }
            bytes.extend_from_slice(&chunk);
        }
        if bytes.is_empty() || bytes.len() > MAX_FAVICON_BYTES {
            return Ok(None);
        }

        let mime = sniff_image_mime(&bytes, header_mime.as_deref());
        let Some(mime) = mime else {
            debug!("Ignoring non-image favicon response from {}", favicon_url);
            return Ok(None);
        };

        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(Some(format!("data:{mime};base64,{encoded}")))
    }
}

fn sniff_image_mime(bytes: &[u8], header_mime: Option<&str>) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0x02, 0x00]) {
        return Some("image/x-icon");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    let head = std::str::from_utf8(&bytes[..bytes.len().min(256)]).unwrap_or("");
    if head.contains("<svg") {
        return Some("image/svg+xml");
    }
    match header_mime {
        Some("image/x-icon") | Some("image/vnd.microsoft.icon") => Some("image/x-icon"),
        Some("image/png") => Some("image/png"),
        Some("image/svg+xml") => Some("image/svg+xml"),
        Some("image/webp") => Some("image/webp"),
        Some("image/jpeg") => Some("image/jpeg"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sniff_image_mime() {
        assert_eq!(
            sniff_image_mime(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A], None),
            Some("image/png")
        );
        assert_eq!(sniff_image_mime(&[0x00, 0x00, 0x01, 0x00], None), Some("image/x-icon"));
        assert_eq!(sniff_image_mime(b"<html><body>404</body></html>", None), None);
    }

    #[tokio::test]
    async fn test_incognito_never_fetches_favicon() {
        let guard = Arc::new(TelemetryGuard::new(false));
        let cache = FaviconCache::new(guard);
        assert_eq!(cache.get_or_fetch("https://example.com", true).await, None);
        assert_eq!(cache.get_or_fetch("about:newtab", false).await, None);
    }
}
