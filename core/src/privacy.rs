//! Privacy Guard & Telemetry Blocking
//!
//! Implements zero-telemetry-by-default policy with explicit opt-in consent,
//! request inspection, and audit logging.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::Result;

/// Maximum number of inspector log entries
const MAX_INSPECTOR_ENTRIES: usize = 1000;

struct EventSink(Arc<dyn Fn(&InspectorEntry) + Send + Sync>);

impl std::fmt::Debug for EventSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventSink(..)")
    }
}

/// Telemetry guard - central gatekeeper for all outgoing diagnostic data
#[derive(Debug)]
pub struct TelemetryGuard {
    /// Whether telemetry is enabled (explicit opt-in required)
    enabled: RwLock<bool>,
    /// Whether crash reporting is enabled
    crash_reports_enabled: RwLock<bool>,
    /// Consent timestamp (when user opted in)
    consent_timestamp: RwLock<Option<u64>>,
    /// Consent version (for future migrations)
    consent_version: RwLock<u32>,
    /// Outgoing request inspector
    inspector: Arc<OutgoingInspector>,
    /// Blocked request counter
    blocked_count: Mutex<u64>,
    /// Allowed request counter
    allowed_count: Mutex<u64>,
    /// Optional real-time listener (e.g. Tauri event emitter)
    event_sink: RwLock<Option<EventSink>>,
}

/// Outgoing request inspector - logs all network/diagnostic attempts
#[derive(Debug)]
pub struct OutgoingInspector {
    /// Ring buffer of inspection entries
    entries: Mutex<VecDeque<InspectorEntry>>,
    /// Maximum entries to keep
    max_entries: usize,
}

/// Single inspection log entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectorEntry {
    /// Unique entry ID
    pub id: String,
    /// Timestamp (Unix milliseconds)
    pub timestamp: u64,
    /// Target URL/endpoint
    pub target: String,
    /// Purpose of the request
    pub purpose: InspectorPurpose,
    /// HTTP method
    pub method: String,
    /// Request headers (sanitized)
    pub headers: Vec<(String, String)>,
    /// Request body size (bytes)
    pub body_size: usize,
    /// Result status
    pub status: InspectorStatus,
    /// Block/allow reason
    pub reason: String,
    /// Stack trace (if available)
    pub stack_trace: Option<String>,
}

/// Purpose of outgoing request
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectorPurpose {
    Telemetry,
    UsageStats,
    CrashReport,
    UpdateCheck,
    ExtensionUpdate,
    SafeBrowsing,
    CertificateTransparency,
    Ocsp,
    DoH,
    Ntp,
    Favicon,
    Other,
}

/// Inspection result status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InspectorStatus {
    Allowed,
    Blocked,
    Redacted,
    Failed,
}

impl TelemetryGuard {
    /// Create new telemetry guard with default disabled state
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled: RwLock::new(enabled),
            crash_reports_enabled: RwLock::new(false),
            consent_timestamp: RwLock::new(None),
            consent_version: RwLock::new(1),
            inspector: Arc::new(OutgoingInspector::new()),
            blocked_count: Mutex::new(0),
            allowed_count: Mutex::new(0),
            event_sink: RwLock::new(None),
        }
    }

    /// Attach a real-time sink called whenever an inspector entry is recorded.
    pub fn set_event_sink<F>(&self, sink: F)
    where
        F: Fn(&InspectorEntry) + Send + Sync + 'static,
    {
        *self.event_sink.write() = Some(EventSink(Arc::new(sink)));
    }

    fn emit_entry(&self, entry: &InspectorEntry) {
        if let Some(ref sink) = *self.event_sink.read() {
            (sink.0)(entry);
        }
    }

    /// Check if telemetry is enabled
    pub fn is_enabled(&self) -> bool {
        *self.enabled.read()
    }

    /// Check if crash reports are enabled
    pub fn crash_reports_enabled(&self) -> bool {
        *self.crash_reports_enabled.read()
    }

    /// Get consent status
    pub fn consent_status(&self) -> ConsentStatus {
        ConsentStatus {
            enabled: self.is_enabled(),
            crash_reports_enabled: self.crash_reports_enabled(),
            consent_timestamp: *self.consent_timestamp.read(),
            consent_version: *self.consent_version.read(),
        }
    }

    /// Enable telemetry with explicit consent
    /// Returns true if consent was newly given
    pub fn enable_telemetry(&self, user_consent: bool) -> bool {
        if !user_consent {
            return false;
        }

        let mut enabled = self.enabled.write();
        let mut timestamp = self.consent_timestamp.write();
        let mut version = self.consent_version.write();

        if !*enabled {
            *enabled = true;
            *timestamp = Some(current_timestamp_ms());
            *version += 1;
            info!("Telemetry enabled by user consent (version {})", *version);
            true
        } else {
            false
        }
    }

    /// Disable telemetry (user revoked consent)
    pub fn disable_telemetry(&self) {
        let mut enabled = self.enabled.write();
        let mut crash_enabled = self.crash_reports_enabled.write();
        *enabled = false;
        *crash_enabled = false;
        info!("Telemetry disabled by user");
    }

    /// Enable crash reporting (requires telemetry enabled)
    pub fn enable_crash_reports(&self) -> Result<bool> {
        let enabled = self.enabled.read();
        if !*enabled {
            return Err(anyhow::anyhow!("Cannot enable crash reports: telemetry is disabled"));
        }
        drop(enabled);

        let mut crash_enabled = self.crash_reports_enabled.write();
        if !*crash_enabled {
            *crash_enabled = true;
            info!("Crash reporting enabled");
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Disable crash reporting
    pub fn disable_crash_reports(&self) {
        let mut crash_enabled = self.crash_reports_enabled.write();
        *crash_enabled = false;
        info!("Crash reporting disabled");
    }

    /// Inspect and potentially block an outgoing request
    /// Returns (allowed, entry_id)
    pub fn inspect_request(
        &self,
        target: &str,
        purpose: InspectorPurpose,
        method: &str,
        headers: &[(String, String)],
        body: Option<&[u8]>,
    ) -> (bool, String) {
        let enabled = self.is_enabled();
        let crash_enabled = self.crash_reports_enabled();

        // Determine if request should be allowed
        let (allowed, reason) = match purpose {
            InspectorPurpose::Telemetry | InspectorPurpose::UsageStats => {
                if enabled {
                    (true, "Telemetry enabled".to_string())
                } else {
                    (false, "Telemetry disabled (opt-in required)".to_string())
                }
            }
            InspectorPurpose::CrashReport => {
                if crash_enabled {
                    (true, "Crash reporting enabled".to_string())
                } else {
                    (false, "Crash reporting disabled".to_string())
                }
            }
            InspectorPurpose::UpdateCheck => {
                (true, "Update check allowed".to_string())
            }
            InspectorPurpose::SafeBrowsing => {
                (true, "Safe browsing allowed".to_string())
            }
            InspectorPurpose::DoH => {
                (true, "DNS over HTTPS allowed".to_string())
            }
            InspectorPurpose::Favicon => {
                (true, "Direct-origin favicon fetch allowed".to_string())
            }
            InspectorPurpose::Other => {
                // Unknown purpose - block by default
                (false, "Unknown purpose - blocked by default".to_string())
            }
            _ => {
                (true, "Allowed by default".to_string())
            }
        };

        // Create inspection entry
        let entry = InspectorEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: current_timestamp_ms(),
            target: target.to_string(),
            purpose,
            method: method.to_string(),
            headers: sanitize_headers(headers),
            body_size: body.map(|b| b.len()).unwrap_or(0),
            status: if allowed { InspectorStatus::Allowed } else { InspectorStatus::Blocked },
            reason: reason.clone(),
            stack_trace: None, // Could capture with backtrace crate
        };

        // Log to inspector and notify listeners
        self.inspector.log(entry.clone());
        self.emit_entry(&entry);

        // Update counters
        if allowed {
            *self.allowed_count.lock() += 1;
            debug!("Allowed request to {}: {}", target, reason);
        } else {
            *self.blocked_count.lock() += 1;
            warn!("Blocked request to {}: {}", target, reason);
        }

        (allowed, entry.id)
    }

    /// Wrapper for HTTP client that enforces telemetry policy
    pub async fn guarded_request<F, Fut, T>(&self, purpose: InspectorPurpose, request_fn: F) -> Result<Option<T>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        self.guarded_request_with_target("internal", purpose, "INTERNAL", request_fn)
            .await
    }

    /// Wrapper for HTTP client with explicit target URL and HTTP method logging
    pub async fn guarded_request_with_target<F, Fut, T>(
        &self,
        target: &str,
        purpose: InspectorPurpose,
        method: &str,
        request_fn: F,
    ) -> Result<Option<T>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        // Pre-flight check
        let (allowed, entry_id) = self.inspect_request(
            target,
            purpose,
            method,
            &[],
            None,
        );

        if !allowed {
            return Ok(None);
        }

        // Execute request
        match request_fn().await {
            Ok(result) => {
                // Update entry status
                self.inspector.update_status(&entry_id, InspectorStatus::Allowed, "Request completed");
                Ok(Some(result))
            }
            Err(e) => {
                self.inspector.update_status(&entry_id, InspectorStatus::Failed, &e.to_string());
                Err(e)
            }
        }
    }

    /// Get inspector for UI display
    pub fn inspector(&self) -> Arc<OutgoingInspector> {
        self.inspector.clone()
    }

    /// Get blocked request count
    pub fn blocked_count(&self) -> u64 {
        *self.blocked_count.lock()
    }

    /// Get allowed request count
    pub fn allowed_count(&self) -> u64 {
        *self.allowed_count.lock()
    }

    /// Reset counters
    pub fn reset_counters(&self) {
        *self.blocked_count.lock() = 0;
        *self.allowed_count.lock() = 0;
    }

    /// Export audit log
    pub fn export_audit_log(&self) -> AuditLog {
        AuditLog {
            consent_status: self.consent_status(),
            blocked_count: self.blocked_count(),
            allowed_count: self.allowed_count(),
            entries: self.inspector.entries(),
            exported_at: current_timestamp_ms(),
        }
    }
}

/// Consent status for UI display
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsentStatus {
    pub enabled: bool,
    pub crash_reports_enabled: bool,
    pub consent_timestamp: Option<u64>,
    pub consent_version: u32,
}

/// Audit log export
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLog {
    pub consent_status: ConsentStatus,
    pub blocked_count: u64,
    pub allowed_count: u64,
    pub entries: Vec<InspectorEntry>,
    pub exported_at: u64,
}

impl OutgoingInspector {
    /// Create new inspector
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(VecDeque::with_capacity(MAX_INSPECTOR_ENTRIES)),
            max_entries: MAX_INSPECTOR_ENTRIES,
        }
    }

    /// Log an inspection entry
    pub fn log(&self, entry: InspectorEntry) {
        let mut entries = self.entries.lock();
        if entries.len() >= self.max_entries {
            entries.pop_front();
        }
        entries.push_back(entry);
    }

    /// Update entry status
    pub fn update_status(&self, entry_id: &str, status: InspectorStatus, reason: &str) {
        let mut entries = self.entries.lock();
        if let Some(entry) = entries.iter_mut().find(|e| e.id == entry_id) {
            entry.status = status;
            entry.reason = reason.to_string();
        }
    }

    /// Get all entries (newest first)
    pub fn entries(&self) -> Vec<InspectorEntry> {
        let entries = self.entries.lock();
        entries.iter().rev().cloned().collect()
    }

    /// Get entries filtered by status
    pub fn entries_by_status(&self, status: InspectorStatus) -> Vec<InspectorEntry> {
        let entries = self.entries.lock();
        entries.iter()
            .filter(|e| e.status == status)
            .rev()
            .cloned()
            .collect()
    }

    /// Get entries filtered by purpose
    pub fn entries_by_purpose(&self, purpose: InspectorPurpose) -> Vec<InspectorEntry> {
        let entries = self.entries.lock();
        entries.iter()
            .filter(|e| e.purpose == purpose)
            .rev()
            .cloned()
            .collect()
    }

    /// Clear all entries
    pub fn clear(&self) {
        self.entries.lock().clear();
    }

    /// Get entry count
    pub fn len(&self) -> usize {
        self.entries.lock().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.entries.lock().is_empty()
    }
}

impl Default for OutgoingInspector {
    fn default() -> Self {
        Self::new()
    }
}

/// Sanitize headers for logging (remove sensitive values)
fn sanitize_headers(headers: &[(String, String)]) -> Vec<(String, String)> {
    const SENSITIVE_HEADERS: &[&str] = &[
        "authorization",
        "cookie",
        "set-cookie",
        "x-api-key",
        "x-auth-token",
        "proxy-authorization",
        "www-authenticate",
    ];

    headers.iter().map(|(k, v)| {
        let key_lower = k.to_lowercase();
        if SENSITIVE_HEADERS.iter().any(|h| key_lower == *h || key_lower.starts_with(&format!("{}-", h))) {
            (k.clone(), "[REDACTED]".to_string())
        } else {
            (k.clone(), v.clone())
        }
    }).collect()
}

/// Get current timestamp in milliseconds
fn current_timestamp_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::from_secs(0))
        .as_millis() as u64
}

/// HTTP client wrapper that enforces telemetry policy
#[cfg(feature = "telemetry")]
pub mod http {
    use super::*;
    use reqwest::{Client, RequestBuilder, Response};
    use std::sync::Arc;

    /// Privacy-aware HTTP client
    pub struct GuardedClient {
        client: Client,
        guard: Arc<TelemetryGuard>,
    }

    impl GuardedClient {
        /// Create new guarded client
        pub fn new(guard: Arc<TelemetryGuard>) -> Result<Self> {
            let client = Client::builder()
                .timeout(Duration::from_secs(30))
                .build()?;
            Ok(Self { client, guard })
        }

        /// Make a GET request with telemetry guard
        pub async fn get(&self, url: &str, purpose: InspectorPurpose) -> Result<Option<Response>> {
            self.guard.guarded_request(purpose, || async {
                self.client.get(url).send().await.map_err(Into::into)
            }).await
        }

        /// Make a POST request with telemetry guard
        pub async fn post(&self, url: &str, body: Vec<u8>, purpose: InspectorPurpose) -> Result<Option<Response>> {
            let url_owned = url.to_string();
            let body_clone = body.clone();
            self.guard.guarded_request(purpose, move || async {
                self.client.post(&url_owned)
                    .body(body_clone)
                    .send()
                    .await
                    .map_err(Into::into)
            }).await
        }

        /// Execute arbitrary request with guard
        pub async fn execute<F, Fut, T>(&self, purpose: InspectorPurpose, request_fn: F) -> Result<Option<T>>
        where
            F: FnOnce() -> Fut,
            Fut: std::future::Future<Output = Result<T>>,
        {
            self.guard.guarded_request(purpose, request_fn).await
        }
    }
}

/// Crash report structure (only sent with explicit consent)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrashReport {
    pub id: String,
    pub timestamp: u64,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub message: String,
    pub stack_trace: Option<String>,
    pub context: serde_json::Value,
}

/// Crash reporter with privacy guard
pub struct CrashReporter {
    guard: Arc<TelemetryGuard>,
    #[cfg(feature = "telemetry")]
    client: Option<http::GuardedClient>,
}

impl CrashReporter {
    /// Create new crash reporter
    pub fn new(guard: Arc<TelemetryGuard>) -> Self {
        #[cfg(feature = "telemetry")]
        let client = http::GuardedClient::new(guard.clone()).ok();

        Self { guard, #[cfg(feature = "telemetry")] client }
    }

    /// Report a crash (only if enabled)
    pub async fn report(&self, message: &str, stack_trace: Option<String>, context: serde_json::Value) -> Result<()> {
        if !self.guard.crash_reports_enabled() {
            debug!("Crash reporting disabled, not sending report");
            return Ok(());
        }

        let report = CrashReport {
            id: Uuid::new_v4().to_string(),
            timestamp: current_timestamp_ms(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            message: message.to_string(),
            stack_trace,
            context,
        };

        #[cfg(feature = "telemetry")]
        if let Some(client) = &self.client {
            let _ = client.post(
                "https://crash.example.com/report",
                serde_json::to_vec(&report)?,
                InspectorPurpose::CrashReport,
            ).await?;
        }

        #[cfg(not(feature = "telemetry"))]
        {
            // Log locally only
            info!("Crash report generated (telemetry feature disabled): {}", report.id);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_telemetry_guard_defaults_disabled() {
        let guard = TelemetryGuard::new(false);
        assert!(!guard.is_enabled());
        assert!(!guard.crash_reports_enabled());
    }

    #[test]
    fn test_telemetry_opt_in() {
        let guard = TelemetryGuard::new(false);
        assert!(!guard.is_enabled());

        let newly_enabled = guard.enable_telemetry(true);
        assert!(newly_enabled);
        assert!(guard.is_enabled());

        // Second enable should return false
        let newly_enabled = guard.enable_telemetry(true);
        assert!(!newly_enabled);
    }

    #[test]
    fn test_telemetry_opt_out() {
        let guard = TelemetryGuard::new(true);
        assert!(guard.is_enabled());

        guard.disable_telemetry();
        assert!(!guard.is_enabled());
        assert!(!guard.crash_reports_enabled());
    }

    #[test]
    fn test_inspect_request_blocked() {
        let guard = TelemetryGuard::new(false);
        let (allowed, _) = guard.inspect_request(
            "https://telemetry.example.com",
            InspectorPurpose::Telemetry,
            "POST",
            &[],
            Some(b"data"),
        );
        assert!(!allowed);
        assert_eq!(guard.blocked_count(), 1);
    }

    #[test]
    fn test_inspect_request_allowed() {
        let guard = TelemetryGuard::new(true);
        let (allowed, _) = guard.inspect_request(
            "https://telemetry.example.com",
            InspectorPurpose::Telemetry,
            "POST",
            &[],
            Some(b"data"),
        );
        assert!(allowed);
        assert_eq!(guard.allowed_count(), 1);
    }

    #[test]
    fn test_crash_reports_require_telemetry() {
        let guard = TelemetryGuard::new(false);
        assert!(guard.enable_crash_reports().is_err());

        guard.enable_telemetry(true);
        assert!(guard.enable_crash_reports().is_ok());
    }

    #[test]
    fn test_inspector_logging() {
        let inspector = OutgoingInspector::new();
        let entry = InspectorEntry {
            id: "test-1".to_string(),
            timestamp: 1234567890,
            target: "https://example.com".to_string(),
            purpose: InspectorPurpose::Telemetry,
            method: "POST".to_string(),
            headers: vec![],
            body_size: 100,
            status: InspectorStatus::Blocked,
            reason: "Test".to_string(),
            stack_trace: None,
        };
        inspector.log(entry.clone());
        assert_eq!(inspector.len(), 1);
        let entries = inspector.entries();
        assert_eq!(entries[0].id, "test-1");
    }

    #[test]
    fn test_header_sanitization() {
        let headers = vec![
            ("Authorization".to_string(), "Bearer token".to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Cookie".to_string(), "session=abc".to_string()),
        ];
        let sanitized = sanitize_headers(&headers);
        assert_eq!(sanitized[0].1, "[REDACTED]");
        assert_eq!(sanitized[1].1, "application/json");
        assert_eq!(sanitized[2].1, "[REDACTED]");
    }

    #[test]
    fn test_audit_log_export() {
        let guard = TelemetryGuard::new(false);
        let _ = guard.inspect_request("https://example.com", InspectorPurpose::Telemetry, "GET", &[], None);
        let log = guard.export_audit_log();
        assert_eq!(log.blocked_count, 1);
        assert_eq!(log.entries.len(), 1);
    }
}