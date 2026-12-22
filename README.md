# Avello Native — Fast Native Windows Web Browser (v2.6.5 · x64)

**Avello Native** is a fast, lightweight, native Windows browser built in **Rust**, **Win32 / Direct2D**, and **Microsoft Edge WebView2**. It pairs an obsidian-graphite native shell with hardware-accelerated rendering, low memory overhead, built-in ad & tracker blocking, DPAPI password vault, Chromium extension support, and an integrated media & page translation suite.

> **Language / Язык:** English | [Русская версия (README.ru.md)](README.ru.md) · [Changelog (CHANGELOG.md)](CHANGELOG.md) · [Benchmarks (PERFORMANCE.md)](PERFORMANCE.md)

**Download Latest (`v2.6.5`):**
- Installer: [AvelloSetup.exe](https://github.com/iDominiqe/Avello/releases/latest/download/AvelloSetup.exe) (verifies SHA-256 and installs WebView2 Runtime if missing)
- Portable Archive: [Avello-Native-x64.zip](https://github.com/iDominiqe/Avello/releases/latest/download/Avello-Native-x64.zip)
- All Releases: [GitHub Releases](https://github.com/iDominiqe/Avello/releases)

---

## Screenshots

### Start Page — Antigravity / Codex Dark Theme (`v2.6.5`)
![Avello Native Dark Home Screen](docs/screenshots/home-dark.png)

### Live Web Browsing & Avello Shield
![Avello Native Web Browsing](docs/screenshots/browsing-web.png)

### Multi-Threaded Download Manager (`Ctrl+J`)
![Avello Native Multi-Threaded Downloads](docs/screenshots/downloads-dark.png)

---

## Why Rust?

Most modern browsers bundle an extra Chromium/Node.js UI layer (Electron/CEF) on top of the web engine, costing hundreds of megabytes before you even open a tab. **Avello Native** takes a different approach:

- **Pure Native Shell (`Rust + Win32 + Direct2D + WebView2`)**: The browser UI, tab strip, layered menus, DPAPI password vault, ad blocker, and multi-threaded downloader are compiled directly to native x64 machine code — resulting in a **~70 KB** installer, **~3.9 MB** portable zip, and zero garbage-collector pauses.
- **Zero-Idle Overhead**: When idle or minimized, animation and polling timers stop completely (`0.000%` idle CPU usage), while Direct2D / DirectWrite caches keep 60–240 Hz interactions crisp.
- **Memory Safety & Concurrency**: Background workers (DPAPI decryption on startup, page translation pool, parallel HTTP range downloads, and SHA-256 transactional updates) run cleanly without data races.

---

## Speed & Memory vs. Chrome and Edge

![Avello Native Performance Benchmarks](docs/screenshots/benchmark-chart.png)

Measured on Windows x64 in isolated temporary profiles against local 300-card test pages (full methodology and raw runs in [PERFORMANCE.md](PERFORMANCE.md)):

| Scenario | Browser | First Contentful Paint (FCP) | Working Set RAM | Idle CPU |
|---|---|---:|---:|---:|
| **10 Tabs** (`Avello 1.6.9`) | **Avello Native** | **1479 ms** | **646.7 MiB** | **0.000%** |
| 10 Tabs | Google Chrome | 1598 ms | 1134.1 MiB | 0.000% |
| 10 Tabs | Microsoft Edge | 3095 ms | 1211.9 MiB | 0.000% |
| **5 Heavy Tabs** (`Avello 1.5.0`) | **Avello Native** | **486 ms** (median) | **480.0 MiB** | **0.000%** |
| 5 Heavy Tabs | Google Chrome | 2789 ms | 821.2 MiB | 0.451% |
| 5 Heavy Tabs | Microsoft Edge | 6183 ms | 727.1 MiB | 0.258% |
| **30 Heavy Tabs** (`Avello 1.5.0`) | **Avello Native** | **489 ms** (median) | **1447.7 MiB** | **0.258%** |
| 30 Heavy Tabs | Google Chrome | — | 2061.2 MiB | 0.773% |
| 30 Heavy Tabs | Microsoft Edge | — | 1963.4 MiB | 0.578% |

> *Note: Benchmarks use reproducible local HTTP test pages and clean temporary profiles (see [PERFORMANCE.md](PERFORMANCE.md) for caveats and scripts).*

---

## Turbo Boost, Streaming Connections & Downloads

![Turbo 2.0 & Multi-Threaded Download Architecture](docs/screenshots/streaming-architecture.png)

- **🚀 Turbo 2.0 & Streaming Site Connections (`Settings → Performance`)**
  - **Preconnect & DNS Warm-up**: **Standard** mode resolves eligible HTTPS shortcut hosts on hover (320 ms) and hints connections to related hosts; **Extended** adds preconnect hints for articles, docs, blogs, and wiki links.
  - **Turbo Mode**: Pre-warms a hidden WebView2 controller on an empty start tab so the first website opens instantaneously without cold engine startup latency.
  - **Page & Video Bandwidth Priority**: Temporarily throttles background multi-part downloads during active page navigation or active tab video playback so browsing and video streams stay responsive.
- **⚡ Multi-Threaded Streaming Downloads (`Ctrl+J`)**
  - Splits files (`>= 2 MiB`) into **`4` / `6` / `8` parallel WinHTTP Range streams** for maximum download speed, with automatic single-stream fallback when servers do not support byte ranges.
  - Full queue controls: Pause, Resume, Cancel, per-session download history, concurrent download caps, and speed limits.
- **🎬 Built-in Video & Audio Player + Stream Downloader (`Ctrl+Shift+M`)**
  - Unified **Media** popup panel and floating always-on-top **Mini Player** across tabs: play/pause, `±10s` seek, volume slider, per-tab mute (`Ctrl+M`), and quick switching between tabs playing media.
  - One-click **Download** button inside both the Media panel and Mini Player: direct files download natively via multi-threaded WinHTTP, while MSE/HLS/DASH streams (YouTube, Pinterest, Reddit feeds, Twitch, etc.) automatically use SHA-256 verified **`yt-dlp.exe`** + **`ffmpeg.exe`**.

---

## What's New (`v2.6.0 – v2.6.5`)

- **Page Translation & Offline DE → RU Pack (`2.6.5`)**:
  - In-place webpage translation across **12 languages** (`RU`, `EN`, `DE`, `ES`, `FR`, `UK`, `PL`, `PT`, `IT`, `TR`, `JA`, `ZH-CN`) via the address bar **Translate** icon, right-click menu, or **Tools → Translate page…**, with instant **Show original** restoration.
  - Bounded 3-worker pipeline with language hints (`source_hint`), search input placeholder translation, dynamic listing tracking (`MutationObserver`), and stale-reply cancellation.
  - Optional on-demand **offline German → Russian translator** (`48 MB`, Bergamot `0.4.9` in an isolated WebView2 worker, SHA-256 verified) when translating German pages without hitting online rate limits.
- **Permissions, Theme Memory & Download Reliability (`2.6.4`)**:
  - Per-site permissions manager (**Avello Shield → Site permissions**) for camera, microphone, location, notifications, clipboard, and multiple downloads (guest decisions expire with the session).
  - Keyboard navigation (`↑`/`↓`/`Esc`) in website context menus; installed Studio themes preserve individual accent, font, radius, and glass choices; parallel media downloads coordinate single `yt-dlp` / `ffmpeg` installation across processes.
- **Antigravity / Codex Dark Theme & Anti-Aliased Direct2D UI (`2.6.3`)**:
  - Redesigned default **Avello Dark** theme (`#0d0f14` base, `#161922` elevated surfaces, `#222633` hover, `#f3f5f9` / `#8f97a8` typography, `#73b7ff` default accent).
  - Smooth Direct2D anti-aliased rounded cards and 1px hairline borders (`solid_panel`), symmetric sidebar navigation layout, and clean `3px` active indicator bars.
- **One-Click Auto-Updater & Floating Progress Overlay (`2.6.2`)**:
  - Clicking **Install** in the update banner or `avello://updates` immediately downloads, verifies SHA-256, unpacks, swaps binaries, and restarts Avello cleanly.
  - Theme-aware layered progress card (`AvelloUpdateOverlay`) stays visible over WebView2 pages with MB/% progress, verification steps, **Minimize to background**, **Cancel**, and a themed restart splash.
- **Video/Audio Downloads with `yt-dlp` & FFmpeg (`2.2.2 – 2.6.1`)**:
  - **Download** button inside both the **Media** panel and floating **Mini player** (`Ctrl+Shift+M`), supporting direct WinHTTP multi-thread downloads as well as streaming sites (YouTube, Pinterest, Reddit feeds, Twitch, MSE/HLS) via auto-verified `yt-dlp.exe` and `ffmpeg.exe`.
- **Incognito Mode (`2.6.0`) & Living Themes (`2.5.0`)**:
  - Private **Incognito** windows (`Ctrl+Shift+N`) with isolated temporary profile storage (`--guest` / incognito session) that leave no history, cookies, or form data behind.
  - **Avello Studio** living themes with ambient particles (`Sakura`, `Rain`, `Fireflies`, `Snow`, `Sparks`), subtle cursor parallax, header spotlight, **Aurora/Mesh** backdrops, and **Theme Editor** (`Settings → Appearance → Theme Editor`).

---

## Core Features

- **🛡️ Avello Shield (Ad & Tracker Blocker + Site Permissions)**
  - **Basic**, **Balanced** (default, local `shield-v1.json` EasyList/EasyPrivacy domain rules), and **Strict** filtering modes, plus dedicated **YouTube** ad-request & cosmetic filtering and automatic exclusions for Cloudflare Turnstile, reCAPTCHA, and hCaptcha.
  - Up to 64 recent block entries in memory per page, per-host exceptions, third-party cookie controls, and saved site permission management.
- **🔐 Password Manager & Autofill**
  - Local `vault.dat` encrypted per Windows user via **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`).
  - Save/update offer bar, exact-origin autofill, multi-account picker, `BCryptGenRandom` password generator, 30-second clipboard auto-clear, and Chrome/Firefox/Bitwarden CSV import & export.
- **🧩 Chromium Extensions Support**
  - Native WebView2 extension APIs (`ICoreWebView2Profile7` / `ICoreWebView2BrowserExtension`).
  - Install from **Chrome Web Store** (URL or 32-char ID), unpacked directories (`manifest.json` MV2/MV3 + `_locales`), `.crx` / `.zip` packages, or one-click import from **Chrome, Edge, Brave, Vivaldi, and Yandex Browser**.
- **🎨 Native UI, Studio Themes & 60–240 Hz Animations**
  - Auto-detects monitor refresh rate (`60` / `120` / `144` / `240 Hz`) and pauses timers completely when idle or minimized (`0%` idle CPU).
  - Supports **Rounded**, **Pill**, **Chamfer** (45° angled), and **Sharp** UI silhouettes, custom fonts, corner radius, density, and `RU / EN / DE / ES / FR` interface languages.
- **⚡ Performance, Tab Sleep & Multi-Threaded Downloader**
  - Segmented WinHTTP downloader (`4` / `6` / `8` parallel range threads) with Pause / Resume / Cancel, queue limits, and speed throttling (`Ctrl+J`).
  - **Balanced**, **Economy**, and **Maximum** memory policies with low-RAM adaptation, media/call sleep protection, optional **Turbo 2.0** preloading, optional CPU/RAM job caps, and **Task Manager** (`Shift+Esc`) with one-click RAM trim.
- **👤 Profiles, Split View & Bookmarks**
  - Isolated profiles under `%LOCALAPPDATA%\AvelloNative\Profiles\<id>` (`Ctrl+Shift+U`), side-by-side **Split View**, draggable shortcuts (up to 48), and bookmark import/export from major browsers.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+L` | Focus address bar |
| `Ctrl+T` / `Ctrl+W` | New tab / Close tab |
| `Ctrl+Shift+N` | Open Incognito window |
| `Ctrl+Shift+T` | Reopen recently closed tab (up to 25) |
| `Ctrl+Tab` / `Ctrl+1…9` | Switch tabs |
| `Ctrl+Shift+Y` | Open All tabs |
| `Ctrl+F` / `F3` | Find on page (`Enter` / `Shift+Enter`) |
| `Ctrl+D` / `Ctrl+H` / `Ctrl+J` | Toggle bookmark / History / Downloads |
| `Ctrl+M` / `Ctrl+Shift+M` | Mute tab / Open Media panel |
| `Ctrl+Shift+P` / `Ctrl+Shift+E` / `Ctrl+Shift+U` | Passwords / Extensions / Profiles |
| `Ctrl+,` / `Shift+Esc` | Settings / Task Manager |
| `Ctrl` + `+` / `-` / `0` | Zoom in / out / reset |
| `Alt+←` / `Alt+→` / `F5` | Back / Forward / Reload |

---

## Installation & Privacy

- **Requirements**: Windows 10 or Windows 11 (x64). `AvelloSetup.exe` uses .NET Framework 4.8 (built into Windows) and installs Microsoft Edge WebView2 Runtime if missing.
- **Local Data**: All state is stored locally in `%LOCALAPPDATA%\AvelloNative` (`profile.json`, `bookmarks.json`, `vault.dat`, `extensions.json`, `shield-v1.json`, `WebView\`). No telemetry is collected.
- **Recovery Flags**: `--no-limits` (reset CPU/RAM limits), `--guest` (temporary guest window), `--profile <id>`, `--test-profile` (isolated test root).

---

## Building from Source

Requires Rust x64 (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`), Windows resource compiler, and PowerShell (.NET 4.8 `csc.exe` for the installer).

```powershell
# Run release build, unit tests, and create Avello-Native-x64.zip
.\package.ps1

# Build the online installer AvelloSetup.exe
.\installer\build.ps1

# Run unit tests offline
cargo test --offline
```

See [PERFORMANCE.md](PERFORMANCE.md) for memory/latency benchmarks and [CHANGELOG.md](CHANGELOG.md) for the full release history.
