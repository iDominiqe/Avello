# Avello Native 1.1.0

**English** | [Русский](README.ru.md)

[Download Installer (AvelloSetup.exe)](https://github.com/iDominiqe/Avello/releases/latest/download/AvelloSetup.exe) · [Portable ZIP (Avello-Native-x64.zip)](https://github.com/iDominiqe/Avello/releases/latest/download/Avello-Native-x64.zip) · [Changelog](CHANGELOG.md)

**Avello Native** is a fast, lightweight desktop browser for **Windows 10 / 11 x64** written in **Rust** on top of native **Win32 GDI / DWM** and **Microsoft Edge WebView2** (`wry`). It combines a low-overhead native UI shell with built-in ad/tracker blocking, encrypted password management, Chromium extension support, isolated user profiles, 60 FPS glass animations, and verified automatic updates.

---

## Screenshots

### Dark Theme & Procedural Home Screen (`Аврора` Wallpaper)
![Avello Native Dark Home Screen](docs/screenshots/home-dark.png)

### Light Theme & Settings Drawer (`Лагуна` Wallpaper)
![Avello Native Light Theme with Settings Drawer](docs/screenshots/home-light-panel.png)

### Live Web Browsing & Avello Shield
![Avello Native Web Browsing](docs/screenshots/browsing-web.png)

---

## Key Features

- **🛡️ Avello Shield & YouTube Optimization**
  - Built-in ad & tracker blocker with **Basic** (blocks ads including YouTube ad networks & endpoints), **Balanced** (default, caching EasyList & EasyPrivacy rules locally in `shield-v1.json`), and **Strict** (blocks third-party scripts/XHR/pings while preserving first-party companion CDNs on GitHub and major platforms).
  - Per-host exceptions, third-party cookie controls (`Network.setCookieControls`), 256-entry domain decision cache per page, and YouTube ad-blocking / `/videoplayback` fast-path on `googlevideo.com`.
- **🔐 Password Manager & Autofill**
  - Local credential storage (`vault.dat`) encrypted per Windows user via **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`).
  - Non-blocking save/update offer banner, exact `origin` (`scheme://host[:port]`) autofill and multi-account picker, 18-character `BCryptGenRandom` password generator, clipboard copy with 30-second auto-clear, and WebView2 general form autofill toggle (`Ctrl+Shift+P`).
- **🧩 Chromium Extensions Support**
  - Real-time extension management powered by native WebView2 APIs (`ICoreWebView2Profile7` / `ICoreWebView2BrowserExtension`).
  - Install from the **Chrome Web Store** (by URL or 32-character extension ID), unpacked directories (`manifest.json` MV2/MV3 + `_locales`), or `.crx` / `.zip` packages with pre-extraction ZIP path validation.
  - One-click import from **Chrome, Edge, Brave, Vivaldi, and Yandex Browser**, plus `chrome-extension://` popup and options pages (`Ctrl+Shift+E`).
- **🎨 Design & 60–240 Hz Animations**
  - Light and Dark themes, **6 color accents** (`Mint`, `Lilac`, `Sky`, `Peach`, `Emerald`, `Rose`), **5 procedural wallpapers**, and Windows 11 DWM rounded corners + accent borders.
  - High-refresh `Motion` engine auto-detecting monitor Hz (`60` / `120` / `144` / `240 Hz`) backed by cached GDI fonts, stock brushes, and a persistent `BackBuffer` — halting timers completely when idle or minimized for 0% idle CPU usage.
- **👤 User Profiles & Guest Mode**
  - Complete per-profile data isolation under `%LOCALAPPDATA%\AvelloNative\Profiles\<id>` (WebView2 storage, tabs, preferences, bookmarks, DPAPI vault, extensions).
  - Run multiple profiles simultaneously in separate windows (`instance.lock` per profile), switch profiles from the avatar panel (`Ctrl+Shift+U`), launch directly with `--profile <id>`, or start a temporary auto-cleaned session via `--guest`.
- **🔄 Automatic Browser Updates**
  - Background GitHub Releases check (`native-vX.Y.Z`, 24-hour cooldown) with non-blocking update banner and dedicated Updates panel (`… → Обновление браузера`).
  - Strict FIPS 180-4 SHA-256 checksum verification against GitHub asset digests, ZIP validation, transactional replacement with `.bak` rollback, and automatic relaunch into the active profile.
- **⚡ Memory Management, Multi-Threaded Downloads & Task Manager**
  - Segmented HTTP/HTTPS multi-threaded downloader (`4`/`6`/`8` parallel WinHTTP range threads for files `>= 2 MiB` with automatic WebView2 fallback, Pause/Resume/Cancel, speed & progress bar).
  - Three sleep policies (**Balanced**, **Economy**, **Maximum**) with Windows low-memory adaptation (`85%+` memory load or `< 1 GiB` free), form/media/camera/mic protection, and one-click **Освободить RAM** working-set trim in **Task Manager** (`Shift+Esc`).
- **🧭 Customizable Dock & Smart Address Bar**
  - Move the dock to the left, right, top, or bottom edge; drag buttons to reorder; enable compact or auto-hide mode; switch between horizontal and vertical tabs (`Ctrl+Shift+Y`); and hover tabs for live in-memory previews.
  - Search open tabs, bookmarks, and local history (`500` unique URLs) directly from `Ctrl+L`, with optional opt-in Google Search suggestions.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+L` | Focus address bar |
| `Ctrl+T` / `Ctrl+W` | New tab / Close tab |
| `Ctrl+Shift+T` | Reopen recently closed tab (up to 25) |
| `Ctrl+Tab` / `Ctrl+1…9` | Switch tabs |
| `Ctrl+Shift+Y` | Toggle horizontal / vertical tabs |
| `Ctrl+Shift+B` | Toggle dock toolbar |
| `Ctrl+D` / `Ctrl+H` / `Ctrl+J` | Toggle bookmark / History / Downloads |
| `Ctrl+Shift+P` | Open Passwords & Forms |
| `Ctrl+Shift+E` | Open Extensions |
| `Ctrl+Shift+U` | Open User Profiles |
| `Ctrl+,` | Open Settings |
| `Shift+Esc` | Open Task Manager |
| `Ctrl` + `+` / `-` / `0` | Zoom in / out / reset |
| `Alt+←` / `Alt+→` / `F5` | Back / Forward / Reload |

---

## Installation & Requirements

- **OS**: Windows 10 or Windows 11 (x64).
- **Installer (`AvelloSetup.exe`)**: Requires .NET Framework 4.8 (built into Windows). Downloads the latest `Avello-Native-x64.zip` from GitHub Releases, verifies its SHA-256 digest, installs Microsoft Edge WebView2 Runtime if missing, and installs Avello per user into `%LOCALAPPDATA%\Programs\AvelloNative` (uninstalling preserves your profile).
- **Portable (`Avello-Native-x64.zip`)**: Extract `AvelloNative.exe`, `WebView2Loader.dll`, and `README.md` into the same folder and launch `AvelloNative.exe` (requires WebView2 Runtime).
- **Note**: Binaries are currently unsigned (no publisher code-signing certificate). Close running Avello windows before manual upgrades.

---

## Privacy & Local Data

All browser state is stored locally under `%LOCALAPPDATA%\AvelloNative` (with additional profiles in `Profiles\<id>`):
- `profiles.json` — profile registry
- `profile.json` — settings, open tabs, and up to 500 history entries
- `bookmarks.json` — saved bookmarks
- `vault.dat` — Windows DPAPI-encrypted passwords
- `extensions.json` & `Extensions\` — installed extension metadata and files
- `shield-v1.json` — cached EasyList / EasyPrivacy domain rules (refreshed weekly)
- `WebView\` — isolated WebView2 runtime data

No telemetry is collected. Optional background connections go only to `easylist.to` (filter list cache), `api.github.com` (update checks), and `suggestqueries.google.com` (only if opt-in Google suggestions are enabled).

---

## Building from Source

Requires Rust x64 toolchain (`x86_64-pc-windows-gnu`), Windows resource compiler (`windres`), and PowerShell (with .NET 4.8 `csc.exe` for the installer).

```powershell
# Run release build, unit tests (48 tests), and create Avello-Native-x64.zip
.\package.ps1

# Build the online installer AvelloSetup.exe
.\installer\build.ps1

# Run the live WebView2 runtime integration test
cargo test --release --locked runtime_test::sleep_and_resume -- --ignored --nocapture
```

See [PERFORMANCE.md](PERFORMANCE.md) for memory/latency benchmarks and [CHANGELOG.md](CHANGELOG.md) for the full 1.0.0 release notes.
