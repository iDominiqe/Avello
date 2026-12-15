//! Built-in AdBlocker, cosmetic CSS filter, and tab media-mute script builder.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use dashmap::DashMap;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use url::Url;

/// Known pure-analytics & behavioral tracking hosts blocked when tracker blocking is enabled.
const TRACKER_HOST_LIST: &[&str] = &[
    "google-analytics.com",
    "googletagmanager.com",
    "mc.yandex.ru",
    "top-fwz100.mail.ru",
    "connect.facebook.net",
    "bat.bing.com",
    "clarity.ms",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "fullstory.com",
    "heapanalytics.com",
    "scorecardresearch.com",
    "quantserve.com",
    "mouseflow.com",
    "luckyorange.com",
    "crazyegg.com",
    "chartbeat.com",
    "newrelic.com",
    "bam.nr-data.net",
];

#[derive(Debug, Clone)]
struct ParsedFilterRule {
    raw: String,
    is_exception: bool,
    domain: Option<String>,
    substring: Option<String>,
    third_party_only: bool,
}

impl ParsedFilterRule {
    fn parse(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('[') || trimmed.contains("##") {
            return None;
        }
        let (is_exception, mut pattern) = if let Some(rest) = trimmed.strip_prefix("@@") {
            (true, rest)
        } else {
            (false, trimmed)
        };
        let mut third_party_only = false;
        if let Some((pat_part, opts_part)) = pattern.split_once('$') {
            pattern = pat_part;
            for opt in opts_part.split(',').map(|s| s.trim().to_ascii_lowercase()) {
                if opt == "third-party" || opt == "3p" {
                    third_party_only = true;
                }
            }
        }
        let pattern = pattern.trim();
        if pattern.is_empty() {
            return None;
        }
        if let Some(rest) = pattern.strip_prefix("||") {
            let domain_raw = rest
                .trim_end_matches('^')
                .trim_end_matches('/')
                .split('/')
                .next()
                .unwrap_or("")
                .trim_end_matches('^')
                .to_ascii_lowercase();
            if domain_raw.is_empty() {
                return None;
            }
            return Some(Self {
                raw: trimmed.to_string(),
                is_exception,
                domain: Some(domain_raw),
                substring: None,
                third_party_only,
            });
        }
        let clean = pattern.trim_matches('|').trim_matches('^').to_ascii_lowercase();
        if clean.len() < 3 {
            return None;
        }
        Some(Self {
            raw: trimmed.to_string(),
            is_exception,
            domain: None,
            substring: Some(clean),
            third_party_only,
        })
    }

}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|s| s.ends_with('.'))
}

fn registrable_root(host: &str) -> &str {
    if host.parse::<std::net::IpAddr>().is_ok() { return host; }
    psl::domain_str(host).unwrap_or(host)
}

fn domain_hit(mut host: &str, set: &HashSet<String>) -> bool {
    if set.is_empty() { return false; }
    loop {
        if set.contains(host) { return true; }
        let Some((_, parent)) = host.split_once('.') else { return false };
        host = parent;
    }
}

// Keep exceptions separate so rule order never changes the allow-list precedence.
#[derive(Default, Debug)]
struct Matcher {
    domains: HashSet<String>,
    patterns: Vec<String>,
    machine: Option<aho_corasick::AhoCorasick>,
}

impl Matcher {
    fn matches(&self, url: &str, host: &str) -> bool {
        domain_hit(host, &self.domains) || match &self.machine {
            Some(ac) => ac.is_match(url),
            None => self.patterns.iter().any(|p| url.contains(p)),
        }
    }
}

#[derive(Default, Debug)]
struct Rules {
    raw: Vec<String>,
    block: [Matcher; 2],
    allow: [Matcher; 2],
}

impl Rules {
    fn compile(lines: &[String]) -> Self {
        let mut index = Self::default();
        for rule in lines.iter().filter_map(|line| ParsedFilterRule::parse(line)) {
            let group = if rule.is_exception { &mut index.allow } else { &mut index.block };
            let m = &mut group[usize::from(rule.third_party_only)];
            if let Some(domain) = rule.domain { m.domains.insert(domain); }
            if let Some(pattern) = rule.substring { m.patterns.push(pattern); }
            index.raw.push(rule.raw);
        }
        for m in index.allow.iter_mut().chain(&mut index.block) {
            if !m.patterns.is_empty() {
                m.machine = aho_corasick::AhoCorasick::new(&m.patterns).ok();
                if m.machine.is_some() { m.patterns = Vec::new(); }
            }
        }
        index
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Known advertising, tracking, popup, and analytics hostnames / substrings.
const AD_HOST_LIST: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "googletagservices.com",
    "googletagmanager.com",
    "google-analytics.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "tpc.googlesyndication.com",
    "adnxs.com",
    "adsrvr.org",
    "advertising.com",
    "adform.net",
    "adroll.com",
    "ads-twitter.com",
    "analytics.twitter.com",
    "ads.yahoo.com",
    "analytics.yahoo.com",
    "amazon-adsystem.com",
    "criteo.com",
    "criteo.net",
    "outbrain.com",
    "taboola.com",
    "pubmatic.com",
    "rubiconproject.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "bidswitch.net",
    "moatads.com",
    "scorecardresearch.com",
    "quantserve.com",
    "chartbeat.com",
    "hotjar.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "fullstory.com",
    "clarity.ms",
    "mc.yandex.ru",
    "an.yandex.ru",
    "yandexadexchange.net",
    "adfox.ru",
    "top-fwz10.mail.ru",
    "ad.mail.ru",
    "r.mradx.net",
    "mgid.com",
    "revcontent.com",
    "propellerads.com",
    "popads.net",
    "popcash.net",
    "adsterra.com",
    "exoclick.com",
    "trafficjunky.net",
    "juicyads.com",
    "ero-advertising.com",
    "zeusads.com",
    "connect.facebook.net",
    "pixel.facebook.com",
    "ads.tiktok.com",
    "analytics.tiktok.com",
    "ads.pinterest.com",
    "ads.linkedin.com",
    "snap.licdn.com",
    "bat.bing.com",
    "mediavine.com",
    "adthrive.com",
    "ezoic.net",
    "sharethrough.com",
    "teads.tv",
    "triplelift.com",
    "indexexchange.com",
    "spotxchange.com",
    "innovid.com",
    "doubleverify.com",
    "iasds01.com",
    "adsafeprotected.com",
    "krxd.net",
    "bluekai.com",
    "demdex.net",
    "omtrdc.net",
    "2mdn.net",
    "imrworldwide.com",
    "branch.io",
    "app-measurement.com",
    "adjust.com",
    "appsflyer.com",
    "kochava.com",
    "bugsnag.com",
    "sentry-cdn.com",
    "newrelic.com",
    "nr-data.net",
    "zergnet.com",
    "nativeads.com",
    "buysellads.com",
    "carbonads.com",
    "flashtalking.com",
    "sizmek.com",
    "serving-sys.com",
    "zedo.com",
    "admob.com",
    "unityads.unity3d.com",
    "applovin.com",
    "vungle.com",
    "ironsrc.com",
    "chartboost.com",
    "inmobi.com",
    "smaato.net",
    "33across.com",
    "undertone.com",
    "kargo.com",
    "sovrn.com",
    "lijit.com",
    "gumgum.com",
    "contextweb.com",
    "yieldmo.com",
    "sonobi.com",
    "emxdgt.com",
    "rlcdn.com",
    "tapad.com",
    "liadm.com",
    "crwdcntrl.net",
    "exelator.com",
    "agkn.com",
    "turn.com",
    "mathtag.com",
    "mediamath.com",
    "eyeota.net",
    "lotame.com",
    "mxptint.net",
    "everesttech.net",
    "fundingchoicesmessages.google.com",
    "awaps.yandex.net",
    "bs.yandex.ru",
    "yabs.yandex.ru",
    "ads.vk.com",
    "trg.mail.ru",
    "betweendigital.com",
    "adhigh.net",
    "buzzoola.com",
    "hybrid.ai",
    "otm-r.com",
    "getintent.com",
    "yandexadexchange.ru",
    "rtbsystem.com",
    "admixer.net",
    "relap.io",
    "smi2.ru",
    "marketgid.com",
    "directadvert.ru",
    "tizerbank.com",
    "teaser.net",
];

/// Path/query tokens strongly associated with ad servers when on third-party/tracking hosts.
const AD_URL_SUBSTRINGS: &[&str] = &[
    "/pagead/",
    "/adsid/",
    "/adview?",
    "/adclick",
    "/popunder",
    "/vast?",
    "/vpaid",
    "googlesyndication.com/pagead",
    "doubleclick.net/",
    "youtube.com/api/stats/ads",
    "youtube.com/pagead/",
    "youtube.com/ptracking",
    "youtube.com/get_midroll_",
    "youtube.com/youtubei/v1/log_event",
    "yandex.ru/ads/",
    "yastatic.net/pcode/adfox",
];

/// Snapshot of AdBlocker statistics exposed to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdBlockStats {
    /// Whether the built-in AdBlocker is enabled.
    pub enabled: bool,
    /// Total requests, popups, and telemetry calls blocked in the current session.
    pub blocked_count: u64,
    /// Hostnames exempted from ad blocking.
    pub whitelist: Vec<String>,
}

/// Built-in network/navigation/cosmetic ad blocker state.
#[derive(Debug)]
pub struct AdBlocker {
    enabled: AtomicBool,
    trackers_enabled: AtomicBool,
    blocked_count: AtomicU64,
    last_emit_ms: AtomicU64,
    tab_blocked: DashMap<String, u64>,
    whitelist: RwLock<HashSet<String>>,
    custom_rules: RwLock<Rules>,
    ad_hosts: HashSet<String>,
}

impl AdBlocker {
    /// Create a new [`AdBlocker`] initialized from saved config values.
    pub fn new(enabled: bool, whitelist: &[String]) -> Self {
        let mut set = HashSet::new();
        for host in whitelist {
            let trimmed = host.trim().to_ascii_lowercase();
            if !trimmed.is_empty() {
                set.insert(trimmed);
            }
        }
        Self {
            enabled: AtomicBool::new(enabled),
            trackers_enabled: AtomicBool::new(true),
            blocked_count: AtomicU64::new(0),
            last_emit_ms: AtomicU64::new(0),
            tab_blocked: DashMap::new(),
            whitelist: RwLock::new(set),
            custom_rules: RwLock::new(Rules::default()),
            ad_hosts: AD_HOST_LIST.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Return whether ad blocking is currently enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Enable or disable ad blocking globally.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Return whether tracker blocking is currently enabled.
    pub fn trackers_enabled(&self) -> bool {
        self.trackers_enabled.load(Ordering::Relaxed)
    }

    /// Enable or disable tracker blocking globally.
    pub fn set_trackers_enabled(&self, enabled: bool) {
        self.trackers_enabled.store(enabled, Ordering::Relaxed);
    }

    /// Return the current blocked request counter.
    pub fn blocked_count(&self) -> u64 {
        self.blocked_count.load(Ordering::Relaxed)
    }

    /// Increment blocked counter and return the updated total.
    pub fn increment_blocked(&self, delta: u64) -> u64 {
        self.blocked_count.fetch_add(delta, Ordering::Relaxed) + delta
    }

    /// Increment both global and per-tab blocked counters, returning the tab total.
    pub fn increment_tab_blocked(&self, tab_id: &str, delta: u64) -> u64 {
        self.increment_blocked(delta);
        let mut entry = self.tab_blocked.entry(tab_id.to_string()).or_insert(0);
        *entry += delta;
        *entry
    }

    /// Return blocked count recorded for a specific tab ID.
    pub fn tab_blocked_count(&self, tab_id: &str) -> u64 {
        self.tab_blocked.get(tab_id).map(|v| *v.value()).unwrap_or(0)
    }

    /// Reset/remove stored stats for a closed tab.
    pub fn clear_tab(&self, tab_id: &str) {
        self.tab_blocked.remove(tab_id);
    }

    /// Throttle `"adblock-stats"` UI event emissions during bursts.
    pub fn should_emit_stats(&self, tab_count: u64) -> bool {
        if tab_count <= 3 {
            return true;
        }
        let now = now_ms();
        let prev = self.last_emit_ms.load(Ordering::Relaxed);
        if now.saturating_sub(prev) >= 150 {
            self.last_emit_ms.store(now, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Replace custom ABP / EasyList filter rules.
    pub fn set_custom_rules(&self, rules: &[String]) {
        let next = Rules::compile(rules);
        *self.custom_rules.write() = next;
    }

    /// Return currently active custom filter rule lines.
    pub fn custom_rules(&self) -> Vec<String> {
        self.custom_rules.read().raw.clone()
    }

    /// Check if a hostname is whitelisted.
    pub fn is_whitelisted(&self, host: &str) -> bool {
        let lower = host.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        let guard = self.whitelist.read();
        domain_hit(&lower, &guard)
    }

    /// Toggle whitelist status for a hostname and return its new state (`true` = whitelisted).
    pub fn toggle_whitelist(&self, host: &str) -> bool {
        let lower = host.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        let mut guard = self.whitelist.write();
        if guard.remove(&lower) {
            false
        } else {
            guard.insert(lower);
            true
        }
    }

    /// Return a sorted list of currently whitelisted hostnames.
    pub fn whitelist_list(&self) -> Vec<String> {
        let mut items: Vec<String> = self.whitelist.read().iter().cloned().collect();
        items.sort();
        items
    }

    /// Return a serializable [`AdBlockStats`] snapshot.
    pub fn stats(&self) -> AdBlockStats {
        AdBlockStats {
            enabled: self.is_enabled(),
            blocked_count: self.blocked_count(),
            whitelist: self.whitelist_list(),
        }
    }

    /// Determine whether a navigation URL should be blocked before loading.
    pub fn is_ad_navigation(&self, raw_url: &str) -> bool {
        self.should_block_subresource(raw_url, None, true)
    }

    /// Determine whether an HTTP/HTTPS navigation or subresource request should be blocked
    /// at the native WebView2 network layer.
    pub fn should_block_subresource(
        &self,
        raw_url: &str,
        page_host: Option<&str>,
        is_document: bool,
    ) -> bool {
        let ads_on = self.is_enabled();
        let trackers_on = self.trackers_enabled();
        if !ads_on && !trackers_on {
            return false;
        }
        let Ok(parsed) = Url::parse(raw_url) else {
            return false;
        };
        let Some(host) = parsed.host_str() else {
            return false;
        };
        let lower_host = host.to_ascii_lowercase();
        let lower_page_host = page_host.map(str::to_ascii_lowercase);

        if self.is_whitelisted(&lower_host)
            || lower_page_host
                .as_deref()
                .is_some_and(|p| self.is_whitelisted(p))
        {
            return false;
        }

        let is_third_party = lower_page_host
            .as_deref()
            .is_some_and(|p| registrable_root(p) != registrable_root(&lower_host));
        let lower_url = raw_url.to_ascii_lowercase();

        // Explicit @@ exception rules override all built-in and custom block rules.
        {
            let rules = self.custom_rules.read();
            let hits = |group: &[Matcher; 2]| group[0].matches(&lower_url, &lower_host)
                || (is_third_party && group[1].matches(&lower_url, &lower_host));
            if hits(&rules.allow) { return false; }
            if ads_on && hits(&rules.block) { return true; }
        }

        if ads_on {
            if domain_hit(&lower_host, &self.ad_hosts) {
                return true;
            }
            if AD_URL_SUBSTRINGS.iter().any(|tok| lower_url.contains(tok)) {
                return true;
            }
        }

        if trackers_on && (!is_document || is_third_party) {
            if TRACKER_HOST_LIST
                .iter()
                .any(|tr| host_matches_domain(&lower_host, tr))
            {
                return true;
            }
        }

        false
    }

    /// Build a JS initialization script injected into every frame of a child WebView2 tab.
    pub fn tab_init_script(
        adblock_enabled: bool,
        page_zoom_enabled: bool,
        initially_muted: bool,
        whitelist: &[String],
    ) -> String {
        Self::tab_init_script_with_privacy(
            adblock_enabled,
            page_zoom_enabled,
            initially_muted,
            false,
            whitelist,
        )
    }

    /// Build a JS initialization script including fingerprint noise protection when enabled.
    pub fn tab_init_script_with_privacy(
        adblock_enabled: bool,
        page_zoom_enabled: bool,
        initially_muted: bool,
        block_fingerprinting: bool,
        whitelist: &[String],
    ) -> String {
        let hosts_json = serde_json::to_string(AD_HOST_LIST).unwrap_or_else(|_| "[]".into());
        let whitelist_json = serde_json::to_string(whitelist).unwrap_or_else(|_| "[]".into());
        format!(
            r#"(() => {{
  if (window.__BROWSER_CORE_INIT__) return;
  window.__BROWSER_CORE_INIT__ = true;

  // =========================================================================
  // 1. REAL PER-TAB AUDIO MUTE CONTROLLER (ALL FRAMES + AudioContext)
  // =========================================================================
  let __muted = {initially_muted};
  const __contexts = new Set();
  // Remember only a dirty bit, never the contents of forms.
  let dirty = false;
  document.addEventListener('input', () => {{ dirty = true; }}, true);
  document.addEventListener('change', () => {{ dirty = true; }}, true);
  const calls = new Set();
  if (window.RTCPeerConnection) {{
    window.RTCPeerConnection = new Proxy(window.RTCPeerConnection, {{
      construct(target, args, receiver) {{
        const peer = Reflect.construct(target, args, receiver);
        calls.add(peer);
        peer.addEventListener('connectionstatechange', () => {{
          if (['closed','failed'].includes(peer.connectionState)) calls.delete(peer);
        }});
        return peer;
      }}
    }});
  }}
  window.__avelloSleepPoint = () => {{
    if (dirty || calls.size || document.readyState !== 'complete' ||
        document.pictureInPictureElement || document.fullscreenElement ||
        document.querySelector('iframe,frame') ||
        [...__contexts].some(c => c.state === 'running') ||
        [...document.querySelectorAll('audio,video')].some(el => !el.paused && !el.ended)) return null;
    return [window.scrollX, window.scrollY];
  }};

  function applyMediaMute(el) {{
    if (!el || el.nodeType !== 1) return;
    if (el.tagName === 'AUDIO' || el.tagName === 'VIDEO') {{
      try {{
        if (__muted) {{
          if (el.dataset.__origMuted === undefined) {{
            el.dataset.__origMuted = el.muted ? '1' : '0';
          }}
          el.muted = true;
        }} else if (el.dataset.__origMuted !== undefined) {{
          el.muted = el.dataset.__origMuted === '1';
          delete el.dataset.__origMuted;
        }}
      }} catch (_) {{}}
    }}
  }}

  function scanMedia(root) {{
    try {{
      const nodes = (root || document).querySelectorAll('audio, video');
      for (let i = 0; i < nodes.length; i++) applyMediaMute(nodes[i]);
    }} catch (_) {{}}
  }}

  function syncAudioContexts() {{
    __contexts.forEach(ctx => {{
      try {{
        if (__muted && ctx.state === 'running' && typeof ctx.suspend === 'function') {{
          ctx.suspend().catch(() => {{}});
        }} else if (!__muted && ctx.state === 'suspended' && typeof ctx.resume === 'function') {{
          ctx.resume().catch(() => {{}});
        }}
      }} catch (_) {{}}
    }});
  }}

  // Patch HTMLMediaElement.prototype.play & muted property behavior
  try {{
    const origPlay = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function(...args) {{
      if (__muted) applyMediaMute(this);
      return origPlay.apply(this, args);
    }};
  }} catch (_) {{}}

  // Wrap AudioContext / webkitAudioContext to allow suspending/resuming Web Audio API
  for (const ctxName of ['AudioContext', 'webkitAudioContext']) {{
    try {{
      const OrigCtx = window[ctxName];
      if (typeof OrigCtx === 'function' && !OrigCtx.__patched) {{
        const PatchedCtx = function(...args) {{
          const instance = new OrigCtx(...args);
          __contexts.add(instance);
          if (__muted && typeof instance.suspend === 'function') {{
            setTimeout(() => {{
              if (__muted) instance.suspend().catch(() => {{}});
            }}, 0);
          }}
          return instance;
        }};
        PatchedCtx.prototype = OrigCtx.prototype;
        PatchedCtx.__patched = true;
        window[ctxName] = PatchedCtx;
      }}
    }} catch (_) {{}}
  }}

  window.__BROWSER_SET_MUTED__ = function(nextMuted) {{
    __muted = !!nextMuted;
    observeMedia();
    scanMedia(document);
    syncAudioContexts();
    try {{
      for (let i = 0; i < window.frames.length; i++) {{
        window.frames[i].postMessage({{ __browserSetMuted: __muted }}, '*');
      }}
    }} catch (_) {{}}
  }};

  window.addEventListener('message', (ev) => {{
    if (ev && ev.data && typeof ev.data === 'object' && typeof ev.data.__browserSetMuted === 'boolean') {{
      window.__BROWSER_SET_MUTED__(ev.data.__browserSetMuted);
    }}
  }});

  const mediaObserver = new MutationObserver(mutations => {{
    for (const m of mutations) {{
      if (m.addedNodes) {{
        for (const node of m.addedNodes) {{
          if (node.nodeType === 1) {{
            applyMediaMute(node);
            if (node.querySelectorAll) scanMedia(node);
          }}
        }}
      }}
    }}
  }});

  function observeMedia() {{
    mediaObserver.disconnect();
    if (__muted && document.documentElement) {{
      mediaObserver.observe(document.documentElement, {{ childList: true, subtree: true }});
    }}
  }}
  observeMedia();
  window.addEventListener('DOMContentLoaded', () => {{
    observeMedia();
    if (__muted) scanMedia(document);
  }}, {{ once: true }});

  if (__muted) {{
    window.addEventListener('DOMContentLoaded', () => scanMedia(document));
    window.addEventListener('load', () => scanMedia(document));
  }}

  // =========================================================================
  // 2. BUILT-IN ADBLOCKER (NETWORK + COSMETIC + POPUP + YOUTUBE AD SKIP)
  // =========================================================================
  const __adblockActive = {adblock_enabled};
  const __whitelist = {whitelist_json};
  const __currentHost = (location.hostname || '').toLowerCase();
  const __isWhitelisted = __whitelist.some(w => {{
    const wl = String(w || '').toLowerCase();
    return wl && (__currentHost === wl || __currentHost.endsWith('.' + wl));
  }});

  if (__adblockActive && !__isWhitelisted) {{
    const __adHosts = {hosts_json};
    const __adPathTokens = [
      '/pagead/', '/adsid/', '/adview?', '/adclick', '/popunder',
      '/vast?', '/vpaid', '/api/stats/ads', '/get_midroll_',
      '/ptracking', '/youtubei/v1/log_event', 'yandex.ru/ads/',
      'yastatic.net/pcode/adfox'
    ];

    function isAdUrl(raw) {{
      if (!raw || typeof raw !== 'string') return false;
      try {{
        const u = new URL(raw, location.href);
        const h = (u.hostname || '').toLowerCase();
        if (__adHosts.some(ad => h === ad || h.endsWith('.' + ad))) return true;
        const full = u.href.toLowerCase();
        return __adPathTokens.some(tok => full.includes(tok));
      }} catch (_) {{
        return false;
      }}
    }}

    // Strip YouTube ad payloads from JSON/player responses before player initialization
    const __isYouTube = __currentHost.includes('youtube.com');
    function stripYtAdKeys(obj) {{
      if (!obj || typeof obj !== 'object') return obj;
      try {{
        delete obj.adPlacements;
        delete obj.playerAds;
        delete obj.adSlots;
        delete obj.adBreakParams;
        delete obj.adBreakHeartbeatParams;
        if (obj.playerResponse && typeof obj.playerResponse === 'object') {{
          delete obj.playerResponse.adPlacements;
          delete obj.playerResponse.playerAds;
          delete obj.playerResponse.adSlots;
          delete obj.playerResponse.adBreakParams;
        }}
        if (obj.auxiliaryUi && obj.auxiliaryUi.messageRenderers) {{
          delete obj.auxiliaryUi.messageRenderers.bkaEnforcementMessageViewModel;
        }}
      }} catch (_) {{}}
      return obj;
    }}

    if (__isYouTube) {{
      try {{
        for (const prop of ['ytInitialPlayerResponse', 'ytInitialData']) {{
          let cached = stripYtAdKeys(window[prop]);
          const desc = Object.getOwnPropertyDescriptor(window, prop);
          if (!desc || desc.configurable) {{
            Object.defineProperty(window, prop, {{
              configurable: true,
              enumerable: true,
              get() {{ return cached; }},
              set(val) {{ cached = stripYtAdKeys(val); }},
            }});
          }}
        }}
      }} catch (_) {{}}

      try {{
        const origParse = JSON.parse;
        JSON.parse = function(text, reviver) {{
          const parsed = origParse.call(this, text, reviver);
          if (parsed && typeof parsed === 'object' && ('adPlacements' in parsed || 'playerAds' in parsed || 'adSlots' in parsed || 'playerResponse' in parsed)) {{
            stripYtAdKeys(parsed);
          }}
          return parsed;
        }};
      }} catch (_) {{}}

      try {{
        const origJson = Response.prototype.json;
        Response.prototype.json = function() {{
          return origJson.apply(this, arguments).then(data => stripYtAdKeys(data));
        }};
        const origText = Response.prototype.text;
        Response.prototype.text = function() {{
          return origText.apply(this, arguments).then(txt => {{
            if (typeof txt === 'string' && (txt.includes('"adPlacements"') || txt.includes('"playerAds"') || txt.includes('"adSlots"'))) {{
              try {{
                const stripped = stripYtAdKeys(JSON.parse(txt));
                return JSON.stringify(stripped);
              }} catch (_) {{}}
            }}
            return txt;
          }});
        }};
      }} catch (_) {{}}
    }}

    // Intercept fetch
    try {{
      const origFetch = window.fetch;
      if (typeof origFetch === 'function') {{
        window.fetch = function(input, init) {{
          const url = typeof input === 'string' ? input : (input && input.url) || '';
          if (isAdUrl(url)) {{
            return Promise.resolve(new Response('{{}}', {{ status: 200, headers: {{ 'Content-Type': 'application/json' }} }}));
          }}
          return origFetch.apply(this, arguments);
        }};
      }}
    }} catch (_) {{}}

    // Intercept XMLHttpRequest
    try {{
      const origOpen = XMLHttpRequest.prototype.open;
      const origSend = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.open = function(method, url) {{
        this.__adBlocked = isAdUrl(String(url || ''));
        return origOpen.apply(this, arguments);
      }};
      XMLHttpRequest.prototype.send = function() {{
        if (this.__adBlocked) {{
          try {{ Object.defineProperty(this, 'status', {{ value: 204 }}); }} catch (_) {{}}
          try {{ Object.defineProperty(this, 'readyState', {{ value: 4 }}); }} catch (_) {{}}
          return;
        }}
        return origSend.apply(this, arguments);
      }};
    }} catch (_) {{}}

    // Block dynamic <script>, <iframe>, and tracking <img> src before dispatch
    try {{
      for (const Ctor of [window.HTMLScriptElement, window.HTMLIFrameElement, window.HTMLImageElement]) {{
        if (!Ctor || !Ctor.prototype) continue;
        const desc = Object.getOwnPropertyDescriptor(Ctor.prototype, 'src');
        if (desc && desc.set && desc.configurable) {{
          Object.defineProperty(Ctor.prototype, 'src', {{
            configurable: true,
            enumerable: true,
            get: desc.get,
            set(val) {{
              if (isAdUrl(String(val || ''))) {{
                this.setAttribute('data-adblocked-src', String(val || ''));
                return;
              }}
              return desc.set.call(this, val);
            }},
          }});
        }}
      }}
      const origSetAttr = Element.prototype.setAttribute;
      Element.prototype.setAttribute = function(name, value) {{
        if (
          typeof name === 'string' &&
          name.toLowerCase() === 'src' &&
          (this.tagName === 'SCRIPT' || this.tagName === 'IFRAME' || this.tagName === 'IMG') &&
          isAdUrl(String(value || ''))
        ) {{
          return;
        }}
        return origSetAttr.apply(this, arguments);
      }};
    }} catch (_) {{}}

    // Intercept navigator.sendBeacon
    try {{
      if (navigator && typeof navigator.sendBeacon === 'function') {{
        const origBeacon = navigator.sendBeacon.bind(navigator);
        navigator.sendBeacon = function(url, data) {{
          if (isAdUrl(String(url || ''))) return true;
          return origBeacon(url, data);
        }};
      }}
    }} catch (_) {{}}

    // Intercept popup window.open targeting ad hosts
    try {{
      const origWinOpen = window.open;
      window.open = function(url) {{
        if (isAdUrl(String(url || ''))) return null;
        return origWinOpen.apply(this, arguments);
      }};
    }} catch (_) {{}}

    // Inject cosmetic hiding stylesheet in top/sub frames
    const cosmeticCss = `
      ins.adsbygoogle,
      iframe[src*="doubleclick.net"],
      iframe[src*="googlesyndication.com"],
      iframe[src*="yandex"],
      iframe[id^="google_ads_iframe"],
      div[id^="div-gpt-ad"],
      div[id^="google_ads_iframe"],
      div[id^="yandex_rtb"],
      div[class*="yandex-rtb"],
      [class*="ad-banner"],
      [class*="ad-container"]:not(html):not(body),
      [class*="sponsored-post"],
      [class*="promo-banner"],
      [data-ad-slot],
      [data-google-query-id],
      .adsbygoogle,
      .ytd-ad-slot-renderer,
      ytd-ad-slot-renderer,
      .ytd-in-feed-ad-layout-renderer,
      ytd-in-feed-ad-layout-renderer,
      .ytd-banner-promo-renderer,
      ytd-statement-banner-renderer,
      ytd-enforcement-message-view-model,
      tp-yt-paper-dialog:has(ytd-enforcement-message-view-model),
      .ytp-ad-overlay-container,
      .ytp-ad-image-overlay,
      .ytp-ad-player-overlay,
      .ytp-ad-player-overlay-layout,
      .ytp-ad-action-interstitial,
      #player-ads,
      #masthead-ad,
      ytd-promoted-sparkles-web-renderer,
      ytd-promoted-sparkles-text-search-renderer,
      ytd-display-ad-renderer,
      ytd-companion-slot-renderer,
      ytd-action-companion-ad-renderer,
      [id*="MarketGid"],
      [id*="mgid"] {{
        display: none !important;
        visibility: hidden !important;
        height: 0 !important;
        min-height: 0 !important;
        pointer-events: none !important;
      }}
    `;

    function injectCosmeticStyle() {{
      if (document.getElementById('__browser-adblock-css')) return;
      const target = document.head || document.documentElement;
      if (!target) return;
      const style = document.createElement('style');
      style.id = '__browser-adblock-css';
      style.textContent = cosmeticCss;
      target.appendChild(style);
    }}

    if (document.head || document.documentElement) {{
      injectCosmeticStyle();
    }} else {{
      window.addEventListener('DOMContentLoaded', injectCosmeticStyle, {{ once: true }});
    }}

    // YouTube fast MutationObserver + periodic ad skipper when fallback ads appear
    if (__isYouTube && window.top === window) {{
      let __mutedByYtAd = false;
      const skipYtAds = () => {{
        try {{
          const skipBtn = document.querySelector(
            '.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-skip-ad-button__text, button[id^="skip-button"]'
          );
          if (skipBtn && typeof skipBtn.click === 'function') skipBtn.click();

          const player = document.querySelector('.html5-video-player');
          const video = document.querySelector('video.html5-main-video');
          const isAdPlaying = Boolean(
            player && (player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting'))
          );
          if (isAdPlaying && video) {{
            if (!video.muted) {{
              __mutedByYtAd = true;
              video.muted = true;
            }}
            if (isFinite(video.duration) && video.duration > 0.3) {{
              video.currentTime = Math.max(0, video.duration - 0.05);
            }}
          }} else if (__mutedByYtAd && video) {{
            __mutedByYtAd = false;
            if (!__muted) video.muted = false;
          }}

          const modalDismiss = document.querySelector('tp-yt-paper-dialog ytd-enforcement-message-view-model #dismiss-button button');
          if (modalDismiss && typeof modalDismiss.click === 'function') modalDismiss.click();
        }} catch (_) {{}}
      }};

      let pending = 0;
      const schedule = () => {{
        if (pending || document.hidden) return;
        pending = setTimeout(() => {{ pending = 0; skipYtAds(); }}, 100);
      }};
      const ytObserver = new MutationObserver(schedule);
      const startYtObserver = () => {{
        ytObserver.disconnect();
        if (document.hidden || !document.body) return;
        ytObserver.observe(document.body, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['class'] }});
        schedule();
      }};
      if (document.body) startYtObserver();
      else document.addEventListener('DOMContentLoaded', startYtObserver, {{ once: true }});
      document.addEventListener('visibilitychange', startYtObserver);
    }}
  }}

  // =========================================================================
  // 3. TOP-FRAME SMOOTH ZOOM-IN PAGE ENTRANCE ANIMATION
  // =========================================================================
  if ({page_zoom_enabled} && window.top === window) {{
    const runZoomEntrance = () => {{
      const root = document.documentElement;
      if (!root || root.dataset.__zoomEntered) return;
      root.dataset.__zoomEntered = '1';
      try {{
        const reduce = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        if (reduce) return;
        const prevTransition = root.style.transition;
        const prevOpacity = root.style.opacity;
        root.style.opacity = '0.94';
        root.style.transition = 'opacity 140ms ease-out';
        requestAnimationFrame(() => {{
          root.style.opacity = '1';
        }});
        setTimeout(() => {{
          root.style.transition = prevTransition;
          root.style.opacity = prevOpacity;
        }}, 170);
      }} catch (_) {{}}
    }};
    if (document.documentElement) {{
      runZoomEntrance();
    }} else {{
      window.addEventListener('DOMContentLoaded', runZoomEntrance, {{ once: true }});
    }}
  }}

  // =========================================================================
  // 4. ANTI-FINGERPRINTING FARBLING (CANVAS / AUDIO / HARDWARE NORMALIZATION)
  // =========================================================================
  if ({block_fingerprinting}) {{
    try {{
      const __seed = Math.floor(Math.random() * 7) + 1;
      const origToDataURL = HTMLCanvasElement.prototype.toDataURL;
      HTMLCanvasElement.prototype.toDataURL = function (...args) {{
        try {{
          const ctx = this.getContext && this.getContext('2d');
          if (ctx && this.width > 0 && this.height > 0) {{
            const img = ctx.getImageData(0, 0, 1, 1);
            img.data[0] = (img.data[0] ^ (__seed & 1));
            ctx.putImageData(img, 0, 0);
          }}
        }} catch (_) {{}}
        return origToDataURL.apply(this, args);
      }};
      if (typeof WebGLRenderingContext !== 'undefined') {{
        const origGetParam = WebGLRenderingContext.prototype.getParameter;
        WebGLRenderingContext.prototype.getParameter = function (pname) {{
          if (pname === 37445) return 'Google Inc. (Avello)';
          if (pname === 37446) return 'ANGLE (Generic GPU)';
          return origGetParam.call(this, pname);
        }};
      }}
      if (navigator.hardwareConcurrency && navigator.hardwareConcurrency > 4) {{
        Object.defineProperty(navigator, 'hardwareConcurrency', {{ get: () => 4 }});
      }}
    }} catch (_) {{}}
  }}
}})();"#,
            initially_muted = if initially_muted { "true" } else { "false" },
            adblock_enabled = if adblock_enabled { "true" } else { "false" },
            page_zoom_enabled = if page_zoom_enabled { "true" } else { "false" },
            block_fingerprinting = if block_fingerprinting { "true" } else { "false" },
            whitelist_json = whitelist_json,
            hosts_json = hosts_json,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexed_rules_keep_exceptions_and_site_boundaries() {
        let b = AdBlocker::new(true, &[]);
        b.set_custom_rules(&["||unrelated.co.uk^$third-party".into(), "@@/allowed".into(), "/sponsor.gif".into()]);
        let check = |url| b.should_block_subresource(url, Some("shop.example.co.uk"), false);
        assert!(check("https://cdn.unrelated.co.uk/x"));
        assert!(!check("https://cdn.unrelated.co.uk/allowed"));
        assert!(!check("https://notunrelated.co.uk/x"));
        assert!(check("https://example.org/sponsor.gif"));
        b.set_custom_rules(&[]);
        assert!(!check("https://cdn.unrelated.co.uk/x"));
    }

    #[test]
    fn test_subresource_blocking_and_whitelist() {
        let blocker = AdBlocker::new(true, &["example.com".to_string()]);
        assert!(blocker.should_block_subresource(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            Some("news.site"),
            false
        ));
        assert!(!blocker.should_block_subresource(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            Some("sub.example.com"),
            false
        ));
    }

    #[test]
    fn test_easylist_custom_rules() {
        let blocker = AdBlocker::new(true, &[]);
        blocker.set_custom_rules(&[
            "||tracker.badsite.org^$third-party".to_string(),
            "@@||allowed.tracker.badsite.org^".to_string(),
        ]);
        assert!(blocker.should_block_subresource(
            "https://tracker.badsite.org/collect.js",
            Some("blog.org"),
            false
        ));
        assert!(!blocker.should_block_subresource(
            "https://tracker.badsite.org/collect.js",
            Some("badsite.org"),
            false
        ));
        assert!(!blocker.should_block_subresource(
            "https://allowed.tracker.badsite.org/ok.js",
            Some("blog.org"),
            false
        ));
    }
}
