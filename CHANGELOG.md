# Changelog

## [1.0.0] — Avello Native Stable Release (Windows x64)

Avello Native 1.0.0 completes the native Rust + Win32 + WebView2 browser roadmap, bringing built-in password management, Chromium extension support, custom user profiles, automatic updates with SHA-256 verification, a refreshed 60 FPS animated UI, and ad/tracker blocking.

### Added

- **Password Manager & Autofill (`0.8`)**
  - Encrypted local credential storage (`vault.dat`) protected with Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`), scoped to the current Windows user.
  - Non-blocking top save/update banner on login submission (`autofill.js`), origin-matched (`scheme://host[:port]`) autofill, and multi-account chooser.
  - Built-in cryptographically secure 18-character password generator (`BCryptGenRandom`).
  - Passwords & Forms panel (`Ctrl+Shift+P` or address bar key button) with live search, add/edit/delete dialogs, password visibility toggle, clipboard copy with 30-second auto-clear, and WebView2 general form autofill toggle.
- **Chromium Extensions Support (`0.9`)**
  - Native WebView2 extension lifecycle via `ICoreWebView2Profile7` and `ICoreWebView2BrowserExtension` (enable, disable, remove in real time).
  - Chrome Web Store CRX2/CRX3 installer (by store URL or 32-character extension ID) over WinHTTP, plus local installation from unpacked folders (`manifest.json` MV2/MV3 with `_locales`), `.crx`, or `.zip` packages.
  - Pure-Rust ZIP central-directory path validation (`validate_zip_entries`) prior to extraction.
  - One-click extension import from Chrome, Edge, Brave, Vivaldi, and Yandex Browser, plus Extensions management panel (`Ctrl+Shift+E` or address bar puzzle button) and `chrome-extension://` popup/options support.
- **Design & 60 FPS Animations (`0.10`)**
  - Expanded to **6 curated color accents** and **5 procedural home wallpapers** (*Сумерки*, *Лагуна*, *Янтарь*, *Аврора*, *Полночь*) with a clickable wallpaper badge on the Home screen.
  - Windows 11 DWM integration (dark title mode, rounded corners, and accent window border).
  - Multi-channel 60 FPS `Motion` engine (theme cross-fade, gliding tab indicator, address focus glow, loading shimmer, hover fade/lift, `ease_out_back` toast slide, and drawer slide) that automatically stops timers when idle or minimized for 0% idle CPU load.
- **User Profiles (`0.11`)**
  - Full per-profile data isolation under `%LOCALAPPDATA%\AvelloNative\Profiles\<id>` (`WebView/`, `profile.json`, `bookmarks.json`, `vault.dat`, `extensions.json`, `Extensions/`) while keeping legacy root data compatible as the default profile.
  - Simultaneous multi-window execution across different profiles (enforced per profile via `instance.lock`) and instant profile switching.
  - Profiles panel (`Ctrl+Shift+U` or top-right circular avatar button), themed Create/Edit dialogs, `--profile <id>` CLI launch, and isolated `--guest` mode with automatic temporary cleanup on exit.
- **Automatic Browser Updates (`0.12`)**
  - Background GitHub Releases checker (`iDominiqe/Avello`, tag format `native-vX.Y.Z`) running 4 seconds after startup with a 24-hour cooldown and toggleable `auto_update` setting.
  - Non-blocking update banner and dedicated Updates panel (`… → Обновление браузера`).
  - Verified FIPS 180-4 SHA-256 checksum validation against GitHub release asset metadata, transactional PowerShell replacement with `.bak` rollback, Uninstall registry version update, and automatic relaunch into the active profile.
- **Avello Shield, Dock & Smart Address Bar (`0.5`–`0.7.2`)**
  - **Avello Shield**: Built-in ad & tracker blocker with Basic, Balanced (EasyList + EasyPrivacy cached weekly in `shield-v1.json`), and Strict modes, per-site exceptions, third-party cookie controls, domain decision cache (256 entries per page), and YouTube ad-blocking / skip optimization (`/videoplayback` fast-path on `googlevideo.com`).
  - **Customizable Dock & Tab Previews**: Dockable toolbar (left, right, top, bottom), drag-to-reorder buttons, auto-hide mode, compact mode, horizontal/vertical tab layouts (`Ctrl+Shift+Y`), and in-memory live tab hover preview cards.
  - **Smart Address Bar**: Unified search across open tabs, bookmarks, and history (`500` unique URLs), optional opt-in Google Search suggestions, and multi-URL startup support.

### Improved & Fixed (`1.0.0` Stable Release)

- Added standard Windows `VERSIONINFO` resource to `icon.rc` (`ProductName: Avello Native`, `ProductVersion: 1.0.0`, `FileVersion: 1.0.0`, `FileDescription: Avello Native Browser`).
- Unified WinHTTP User-Agent version strings in `google.rs` and `extensions.rs` to use `CARGO_PKG_VERSION` dynamically instead of hardcoded version strings.
- Fixed keyboard focus handling in `Browser::layout` so hiding the Passwords search box returns focus cleanly to the browser window.
- Updated `README.md` for the `1.0.0` stable release and added release semver verification tests (`release_version_is_valid_semver`).
- Packaged verified portable (`Avello-Native-x64.zip`) and online installer (`AvelloSetup.exe`) binaries.
