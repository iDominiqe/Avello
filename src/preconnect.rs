//! Privacy-preserving navigation-commit DNS warm-up and phase timing trace.
//! Never preconnects or prefetches on arbitrary web-page hover or keystrokes.
use super::*;
use std::collections::HashMap;
use std::net::ToSocketAddrs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

const CACHE_CAP: usize = 32;
const COOLDOWN: Duration = Duration::from_secs(60);

#[derive(Default)]
struct TraceData {
    native_show_us: AtomicU64,
    first_view_us: AtomicU64,
    second_view_us: AtomicU64,
    warm_env_us: AtomicU64,
    load_url_us: AtomicU64,
    first_busy_start_us: AtomicU64,
    first_busy_done_us: AtomicU64,
    warm_env_used: AtomicU64,
}

static TRACE_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
static TRACE: OnceLock<TraceData> = OnceLock::new();
static DNS_TX: OnceLock<Mutex<Option<mpsc::SyncSender<(String, u16)>>>> = OnceLock::new();

pub fn trace_enabled() -> bool {
    TRACE_PATH
        .get_or_init(|| std::env::var_os("AVELLO_OPEN_TRACE").map(PathBuf::from))
        .is_some()
}

fn trace() -> &'static TraceData {
    TRACE.get_or_init(TraceData::default)
}

pub fn record_native_show(elapsed: Duration) {
    if trace_enabled() {
        trace()
            .native_show_us
            .store(elapsed.as_micros() as u64, Ordering::Relaxed);
    }
}

pub fn record_view_build(elapsed: Duration, reused_env: bool) {
    if !trace_enabled() {
        return;
    }
    let us = elapsed.as_micros() as u64;
    let t = trace();
    if t.first_view_us.load(Ordering::Relaxed) == 0 {
        t.first_view_us.store(us, Ordering::Relaxed);
        if reused_env {
            t.warm_env_used.store(1, Ordering::Relaxed);
        }
    } else if t.second_view_us.load(Ordering::Relaxed) == 0 {
        t.second_view_us.store(us, Ordering::Relaxed);
    }
}

pub fn record_warm_env(elapsed: Duration) {
    if trace_enabled() {
        trace()
            .warm_env_us
            .store(elapsed.as_micros() as u64, Ordering::Relaxed);
    }
}

pub fn record_load_url(elapsed: Duration) {
    if trace_enabled() {
        let t = trace();
        if t.load_url_us.load(Ordering::Relaxed) == 0 {
            t.load_url_us.store(elapsed.as_micros() as u64, Ordering::Relaxed);
        }
    }
}

pub fn record_first_busy(elapsed: Duration, busy: bool) {
    if !trace_enabled() {
        return;
    }
    let t = trace();
    let us = elapsed.as_micros() as u64;
    if busy {
        let _ = t
            .first_busy_start_us
            .compare_exchange(0, us, Ordering::Relaxed, Ordering::Relaxed);
    } else {
        let _ = t
            .first_busy_done_us
            .compare_exchange(0, us, Ordering::Relaxed, Ordering::Relaxed);
    }
}

pub fn write_trace_if_requested() {
    let Some(path) = TRACE_PATH
        .get_or_init(|| std::env::var_os("AVELLO_OPEN_TRACE").map(PathBuf::from))
        .as_ref()
    else {
        return;
    };
    let t = trace();
    let ms = |a: &AtomicU64| format!("{:.2}", a.load(Ordering::Relaxed) as f64 / 1000.0);
    let _ = std::fs::write(
        path,
        format!(
            "native_show_ms={}\nwarm_env_ms={}\nwarm_env_used={}\nfirst_view_ms={}\nsecond_view_ms={}\nload_url_ms={}\nfirst_busy_start_ms={}\nfirst_busy_done_ms={}\n",
            ms(&t.native_show_us),
            ms(&t.warm_env_us),
            t.warm_env_used.load(Ordering::Relaxed),
            ms(&t.first_view_us),
            ms(&t.second_view_us),
            ms(&t.load_url_us),
            ms(&t.first_busy_start_us),
            ms(&t.first_busy_done_us),
        ),
    );
}

/// Extracts `(host, port)` only for public `http`/`https` URLs without credentials or raw IPs.
pub fn dns_target(raw: &str) -> Option<(String, u16)> {
    if !crate::allowed(raw) {
        return None;
    }
    let u = url::Url::parse(raw).ok()?;
    if !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    let host = u.host_str()?.trim_end_matches('.');
    if host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".local")
        || host.ends_with(".localhost")
        || matches!(u.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_)))
    {
        return None;
    }
    let port = u.port_or_known_default()?;
    Some((host.to_ascii_lowercase(), port))
}

fn should_query_cached(seen: &mut HashMap<String, Instant>, host: &str, now: Instant) -> bool {
    if let Some(&prev) = seen.get(host) {
        if now.saturating_duration_since(prev) < COOLDOWN {
            return false;
        }
    }
    if seen.len() >= CACHE_CAP {
        seen.retain(|_, ts| now.saturating_duration_since(*ts) < COOLDOWN);
        if seen.len() >= CACHE_CAP {
            seen.clear();
        }
    }
    seen.insert(host.to_owned(), now);
    true
}

/// Starts non-blocking OS DNS warm-up for a URL already committed by the user for navigation.
pub fn warm_dns_on_commit(url: &str) {
    let Some((host, port)) = dns_target(url) else {
        return;
    };
    let cell = DNS_TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<(String, u16)>(8);
        std::thread::spawn(move || {
            let mut seen: HashMap<String, Instant> = HashMap::new();
            while let Ok((h, p)) = rx.recv() {
                if should_query_cached(&mut seen, &h, Instant::now()) {
                    let _ = (h.as_str(), p).to_socket_addrs();
                }
            }
        });
        Mutex::new(Some(tx))
    });
    if let Ok(guard) = cell.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.try_send((host, port));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_private_local_ips_and_credentials() {
        assert_eq!(
            dns_target("https://Example.COM:8443/path?q=1"),
            Some(("example.com".into(), 8443))
        );
        assert_eq!(
            dns_target("http://docs.rs/wry"),
            Some(("docs.rs".into(), 80))
        );
        assert_eq!(dns_target("http://127.0.0.1:8080/0"), None);
        assert_eq!(dns_target("http://localhost:3000/"), None);
        assert_eq!(dns_target("https://[::1]/test"), None);
        assert_eq!(dns_target("https://user:pass@example.com/"), None);
        assert_eq!(dns_target("javascript:alert(1)"), None);
        assert_eq!(dns_target("file:///C:/test.html"), None);
    }

    #[test]
    fn cooldown_and_cap_limit_dns_queries() {
        let mut cache = HashMap::new();
        let t0 = Instant::now();
        assert!(should_query_cached(&mut cache, "github.com", t0));
        assert!(!should_query_cached(&mut cache, "github.com", t0 + Duration::from_secs(10)));
        assert!(should_query_cached(&mut cache, "github.com", t0 + Duration::from_secs(61)));
        for i in 0..40 {
            should_query_cached(&mut cache, &format!("site{i}.example.org"), t0 + Duration::from_secs(62));
        }
        assert!(cache.len() <= CACHE_CAP);
    }
}
