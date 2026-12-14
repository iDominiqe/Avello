//! Built-in AdBlocker, cosmetic CSS filter, and tab media-mute script builder.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use url::Url;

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
    blocked_count: AtomicU64,
    whitelist: RwLock<HashSet<String>>,
    ad_hosts: Vec<&'static str>,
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
            blocked_count: AtomicU64::new(0),
            whitelist: RwLock::new(set),
            ad_hosts: AD_HOST_LIST.to_vec(),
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

    /// Return the current blocked request counter.
    pub fn blocked_count(&self) -> u64 {
        self.blocked_count.load(Ordering::Relaxed)
    }

    /// Increment blocked counter and return the updated total.
    pub fn increment_blocked(&self, delta: u64) -> u64 {
        self.blocked_count.fetch_add(delta, Ordering::Relaxed) + delta
    }

    /// Check if a hostname is whitelisted.
    pub fn is_whitelisted(&self, host: &str) -> bool {
        let lower = host.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        let guard = self.whitelist.read();
        if guard.contains(&lower) {
            return true;
        }
        // Match subdomains of whitelisted root domains (e.g. sub.example.com when example.com whitelisted)
        guard
            .iter()
            .any(|w| lower == *w || lower.ends_with(&format!(".{w}")))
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
        if !self.is_enabled() {
            return false;
        }
        let Ok(parsed) = Url::parse(raw_url) else {
            return false;
        };
        let Some(host) = parsed.host_str() else {
            return false;
        };
        let lower_host = host.to_ascii_lowercase();
        if self.is_whitelisted(&lower_host) {
            return false;
        }
        if self
            .ad_hosts
            .iter()
            .any(|ad| lower_host == *ad || lower_host.ends_with(&format!(".{ad}")))
        {
            return true;
        }
        let lower_url = raw_url.to_ascii_lowercase();
        AD_URL_SUBSTRINGS.iter().any(|tok| lower_url.contains(tok))
    }

    /// Build a JS initialization script injected into every frame of a child WebView2 tab.
    ///
    /// Handles:
    /// 1. Real per-tab audio muting (`window.__BROWSER_SET_MUTED__(bool)`) across `<audio>`, `<video>`,
    ///    newly added DOM nodes, and `AudioContext` / `webkitAudioContext` output.
    /// 2. In-page AdBlocker (`fetch`, `XMLHttpRequest`, `navigator.sendBeacon`, `window.open`,
    ///    cosmetic CSS selectors, and YouTube ad-skip / player overlay dismissal).
    /// 3. Smooth top-frame page zoom-in entrance transition (`scale(0.975)` -> `scale(1)`).
    pub fn tab_init_script(
        adblock_enabled: bool,
        page_zoom_enabled: bool,
        initially_muted: bool,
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
        }} else {{
          el.muted = false;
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

  if (document.documentElement) {{
    mediaObserver.observe(document.documentElement, {{ childList: true, subtree: true }});
  }} else {{
    window.addEventListener('DOMContentLoaded', () => {{
      if (document.documentElement) {{
        mediaObserver.observe(document.documentElement, {{ childList: true, subtree: true }});
      }}
      if (__muted) scanMedia(document);
    }}, {{ once: true }});
  }}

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

      const ytObserver = new MutationObserver(skipYtAds);
      const startYtObserver = () => {{
        if (document.body) {{
          ytObserver.observe(document.body, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['class'] }});
        }}
        skipYtAds();
      }};
      if (document.body) startYtObserver();
      else window.addEventListener('DOMContentLoaded', startYtObserver, {{ once: true }});
      setInterval(skipYtAds, 350);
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
        const prevTransform = root.style.transform;
        const prevOrigin = root.style.transformOrigin;
        const prevTransition = root.style.transition;
        const prevOpacity = root.style.opacity;
        root.style.transformOrigin = '50% 24%';
        root.style.transform = 'scale(0.992)';
        root.style.opacity = '0.96';
        root.style.transition = 'transform 180ms cubic-bezier(0.16, 1, 0.3, 1), opacity 160ms ease-out';
        requestAnimationFrame(() => {{
          requestAnimationFrame(() => {{
            root.style.transform = 'scale(1)';
            root.style.opacity = '1';
          }});
        }});
        setTimeout(() => {{
          root.style.transform = prevTransform;
          root.style.transformOrigin = prevOrigin;
          root.style.transition = prevTransition;
          root.style.opacity = prevOpacity;
        }}, 220);
      }} catch (_) {{}}
    }};
    if (document.documentElement) {{
      runZoomEntrance();
    }} else {{
      window.addEventListener('DOMContentLoaded', runZoomEntrance, {{ once: true }});
    }}
  }}
}})();"#,
            initially_muted = if initially_muted { "true" } else { "false" },
            adblock_enabled = if adblock_enabled { "true" } else { "false" },
            page_zoom_enabled = if page_zoom_enabled { "true" } else { "false" },
            whitelist_json = whitelist_json,
            hosts_json = hosts_json,
        )
    }
}
