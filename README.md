# Avello Native 2.6.5 · Windows x64

### Page translation in 2.6.5

On a German page, open the translation menu in the address bar and choose **Русский**. Use **Show original** to undo the translation. Avello sends page text to the online Google translation service on request. Form values and editable fields are excluded.

### Changes in 2.6.4

- In **Settings → Appearance**, each installed theme remembers its accent, font, corner radius and glass setting. Native light and dark modes share these preferences. Single-image wallpapers stay still.
- Arrow keys and Escape work in website context menus. Closing a menu returns keyboard input to the page.
- Manage saved decisions under **Avello Shield → Site permissions**. Press F5 to reload an open page after changing access. Guest decisions expire when the session ends.
- Concurrent video downloads share one installation per tool. Other tasks wait until yt-dlp or FFmpeg is ready.

Open **Settings → Updates** to update Avello or download [AvelloSetup.exe](https://github.com/iDominiqe/Avello/releases/latest/download/AvelloSetup.exe) for a new installation.

### Studio Visuals: Shapes, Glow & Atmospheric Gradients

Avello Studio themes now customize UI geometry and lighting across tabs, toolbar buttons, the address bar, popup menus, and the New Tab page. Choose between **Rounded**, **Pill**, **Chamfer** (45° angled cyberpunk edges), and **Sharp** silhouettes, adjust **Accent glow**, pick wallpaper-free **Aurora** or **Mesh** gradient backdrops, or try **6 one-click designer presets** directly inside the **Theme Editor**.

### Media Player Download Button & yt-dlp Support

Both the **Media** popup panel and floating **Mini player** include a **Download** button for `<video>` and `<audio>` players. Direct files download natively via WinHTTP (`Range` multi-thread or `200 OK` single-stream), while streaming players (YouTube, MSE/HLS, Twitch, etc.) automatically use **`yt-dlp.exe`** (found on `PATH` or auto-downloaded once from GitHub Releases with SHA-256 verification into `%LOCALAPPDATA%\Avello\Tools\yt-dlp.exe`), showing live progress and speed right inside the Download Manager.

### Built-in Webpage Translator

Click the **Translate** icon inside the address bar (next to the bookmark star), right-click anywhere on a webpage and choose **Translate page…**, or use **Tools → Translate page…** to translate web pages in-place across 12 languages (**Русский**, **English**, **Deutsch**, **Español**, **Français**, **Українська**, **Polski**, **Português**, **Italiano**, **Türkçe**, **日本語**, **中文**). Avello translates visible page text, attributes, and newly rendered SPA content in parallel via WinHTTP while preserving original nodes for instant **Show original** restoration without reloading.

### Multi-language UI (RU / EN / DE / ES / FR)

Open **Settings → General → Interface language** to switch Avello Native between **Русский**, **English**, **Deutsch**, **Español**, and **Français**. Menus (preserving shortcut hints and icons), New Tab dates, Settings and Settings search, Theme Gallery, Theme Editor, Downloads, Media, Shield, Profiles, and notifications adapt immediately and persist in your profile.

### Avello Native 2.0.0 milestone

Avello Native 2.0.0 completes the Studio & performance architecture: Avello Studio themes and live previews (`1.18.0`), smooth stabilized tab strip and address bar (`1.18.1`), Turbo 2.0 page warm-up and foreground priority (`1.18.2`), unified layered Rust menus (`1.18.3`), Direct2D hardware-preferred rendering and wallpaper/offscreen caches (`1.18.4`), parallelized cold startup (`1.18.5`), full interactive Theme Editor (`1.19.0`), plus full Settings search coverage, Clippy lint hardening, and end-to-end Win32/WebView2 verification.

### Theme Editor

Open **Settings → Appearance → Theme Editor** (or **Theme Gallery → My themes**) to create or customize Avello Studio themes with live preview. Configure dark/light base mode, layout style (`Classic`, `Glass`, `Arcade`, `Sakura`), typography (`System`, `Rounded`, `Mono`), RGB palette colors via the native picker with WCAG contrast validation and one-click harmony/auto-contrast, corner radius, clock size, search bar width, glass opacity, and Start Page JPEG/PNG wallpapers with dim control. Save and apply packages directly or export shareable `.json` bundles.

### Faster cold startup

Non-visual startup disk reads and Windows DPAPI decryption (credential vault, download history and updater rollback metadata) now load on a parallel background worker overlapped with window creation instead of blocking `ShowWindow`. Ephemeral startup lock writes avoid synchronous `FlushFileBuffers` stalls, profile decoding validates required sections without building a full intermediate JSON AST, Shield cache/feed threads and WebView2 environment warm-up launch right after the first paint, and opening to the Start Page renders the home screen on the very first frame.

### Graphics and GPU optimization

Studio rounded surfaces and the gallery clock now reuse thread-local Direct2D and DirectWrite factories and render targets, preferring hardware-capable `DEFAULT` targets with clean fallback and device-reset recovery. Start page wallpapers are pre-scaled once with `HALFTONE` filtering and blitted strictly by dirty rectangle, home page elements outside the invalidated area skip redundant drawing while keeping hit boxes intact, and glass header gradients plus popup surfaces (suggestions, media and downloads) reuse cached offscreen buffers released on minimize and memory trim.

### Page preloading

Open **Settings → Performance**. Page preloading is off by default, including in the Turbo performance profile. Opting in may use data and reveal interest in a link before you click it.

- **Standard** resolves eligible HTTPS shortcut hosts after a 320 ms hover and hints connections to selected related hosts on web pages.
- **Extended** also hints at same-origin articles, guides, wiki, blog and documentation links. WebView2 decides whether to prefetch. Links with query strings, fragments and selected sensitive paths are excluded.
- **Turbo** also starts one hidden blank WebView2 controller on an empty home tab when no web tabs are loaded. This uses additional memory until the first view opens, you switch tabs or about 20 seconds elapse.

Requires an active window, Balanced or Turbo, normal memory pressure and a known unmetered connection without roaming. Guest windows are excluded. Websites retain their own preloading behavior.

**Page and video priority** is independent and off by default. It temporarily caps native multi-part transfers at half their observed throughput during foreground navigation (up to 10 seconds) or 75% while the active tab is playing video. The automatic floor is 64 KiB/s. A lower manual cap always wins. WebView2-managed downloads are unaffected.

### Tabs and address bar

The chevron next to the window controls opens **All tabs** (Ctrl+Shift+Y). A dot marks tabs outside the visible row. Hover over a narrow background tab to reveal its close button. Use the middle mouse button to close a tab by its title.

Click the address once to select it, click again to place the caret or drag to select a range. Ctrl+L still selects the address. Bookmark controls stay inside the field, with media, downloads, extensions and passwords grouped on the right. The motion setting under **Appearance** also controls tab animations.

### Avello Studio and Native

Open **Settings → Appearance → Studio** to preview a gallery theme. Select **Refresh**, open **Игры · Неон** and click **Apply** for the updated violet theme. Its cityscape downloads on demand. Older packages remain in **My themes**. Light, Dark and Auto return to the plain Native start page.

The Appearance thumbnail uses the new tab painter with your clock, shortcuts and wallpaper. The radius slider includes the exact value from the theme. You can change the accent, font and radius without editing the package.

### Bookmarks, history and tab search

Bookmarks and history entries now have their own buttons. Use the pencil to edit a bookmark, or the cross to delete an entry. After deleting one, use the five-second toast to undo. Right-click a row to open it in a new tab, copy its link, edit a bookmark or remove it. Avello saves the primary bookmark file first and repairs its backup on startup if needed.

Open **All tabs** (Ctrl+Shift+Y) and type to filter open tabs by title or address. **Ctrl+F** focuses the search field, and each page remembers its own query.

### Unified menu design

The browser main menu, tab, bookmark, download and split-view context menus, and website context menus use a single layered menu renderer with rounded corners, soft shadows, icons, shortcut alignment and screen edge clamping. Popup menus adapt their panel outline, highlight tint, density and corner radius to the active Native or Avello Studio theme. Hover redraws only changed rows, and standard Windows menus remain active when a screen reader or High Contrast mode is enabled.

### Appearance controls

Open **Settings → Appearance** to preview changes immediately. Choose Auto to follow Windows app colors or select Light or Dark for a solid start page. Applying a gallery package restores its own font and corner style. The website preference remains independent.

- Choose from nine accent swatches with separate light and dark shades.
- Drag or click the density and corner radius sliders. Density affects settings rows and shortcut spacing.
- Choose a UI font and adjust motion, focus outlines, separators and navigation spacing. On narrow windows the sample browser appears below the controls.

### Plain start pages and website colors

Choose **Avello Dark** or **Avello Light** in Settings → Appearance. Both use a solid start page. After upgrading, previous backgrounds are turned off and personal files are left in place. Installed themes can still include a static illustration.

- Open the gallery and try Avello Vision. Compare the native start page and appearance settings with the arrow keys. Apply or press Esc. This preview is static.
- Refresh the gallery to check for new versions. Manage previous copies under My themes and import. The gallery only downloads full artwork when requested.

### Media controls

Press **Ctrl+Shift+M** or select the music button by the address bar. Use the arrows to switch between tabs with players. Pause, resume, skip ten seconds or adjust the selected player's volume. **Ctrl+M** mutes the current tab.

- **Мини** moves the playing page into an always-on-top window. If it was the active tab, Avello opens a new tab. Select the original tab to return the video. Closing the floating window can leave audio playing in the background.
- Enable **Мини-плеер при смене вкладки** in the panel or under general settings to float a visible, playing video automatically on tab switches. This is off by default.
- Floating video supports standard HTML video in the top document or a direct child frame. It is unavailable in split view, fullscreen or when prohibited by the player or page policy. Custom players may support only tab muting.
- The panel reports resolution, dropped frames and playback errors. Avello protects playing tabs from suspension even when muted. **Esc** restores the window after fullscreen playback.

### Download Manager 2.0

Open **Ctrl+J** for the full list, then press **Ctrl+F** to search by filename. Combine the search with file type and status filters. The toolbar arrow shows the four most recent downloads. You can pause, resume or reveal a finished file from that panel.

- The graph shows combined throughput. The individual bars in a segmented download track its ranges. An ETA appears when both size and speed are known.
- Choose 1, 2, 3, 4 or 6 simultaneous files. The default is three. Lower limits apply to new starts. Pause all and resume all include filtered items.
- Optional rate limits from 256 KiB/s to 10 MiB/s apply to all Avello range workers combined. WebView2 handles smaller files, servers without range support and single-connection mode. WebView2 controls which operations are available for these transfers and the Avello rate limit does not apply.
- After restarting Avello, select ▶ to resume an eligible segmented file. This requires at least 2 MiB, the original `.avpart` file, a valid cookie-independent URL, matching byte ranges and a matching ETag or Last-Modified value. Restart other interrupted downloads from the website.
- Each regular profile stores up to 200 finished entries and its unfinished transfers in a Windows DPAPI-protected `downloads.dat` file. Guest sessions skip this file. Clearing past entries keeps downloaded files on disk. The × button cancels an active transfer or removes a finished entry from the list.

### Stability and recovery

- Each regular profile keeps local copies of settings, saved tabs, history and bookmarks. Invalid files fall back to the validated copy. Passwords, extensions, themes and WebView2 data are outside this backup.
- After an early crash, the native tab list lets you choose which saved site to load first. Session restore respects the profile preferences. Unsaved form input and scroll positions are not restored.
- **Ctrl+Shift+T** reopens up to 25 closed tabs across launches when both history and session restore are enabled. Clearing history also clears this list. Guest sessions never persist it.
- **Shift+Esc** distinguishes a page loading for over 30 seconds from a renderer reported as unresponsive by WebView2.

### Avello Shield 2.0

Click the shield beside the URL to review blocked requests. Open **Сайт работает неправильно** to try compatibility mode or pause filtering for the exact host until exit. Save any edits and press F5 to reload the original tab. Resume protection from the same panel at any time.

### History, bookmarks and tab search

Open History, Bookmarks or All tabs and search by title or URL. Ctrl+F focuses the search field. Each page remembers its own query.

### Performance manager

The performance manager now explains why each loaded background tab is staying awake, including audio, screen capture, pinned or protected tabs, active downloads and the selected performance mode. It does not poll WebView2 while drawing the explanation.

### Scrolling and tabs

In Balanced mode, switching between sites hides the previous tab immediately. With enough memory, one recently hidden tab keeps its normal memory target for about five seconds. Memory pressure, including pressure against the configured budget, ends the grace period early.

Avello uses the window palette while waiting for the first frame of a new WebView. Native lists respond faster to fine wheel movements. WebView2 continues to handle scrolling on websites.

### AV-06 cyberpunk skins

Open Settings → Appearance → Theme gallery and choose Arctic or Volt. Apply and press Ctrl+T. The bottom right opens the gallery. Choose a regular theme to return to the standard layout.


By default, websites receive the light or dark preference of the active Avello theme, including after an upgrade. Settings → Appearance → Site appearance also offers Light, Dark and the Windows setting. Websites can override this preference. Select automatic appearance on the site to follow Avello. Some open pages need a refresh (F5).

### Theme gallery

Use Settings → Appearance or the gallery button on the new tab page to preview and apply a theme. The GitHub gallery loads thumbnails on demand and caches them for six hours. Only the selected wallpaper is downloaded. My themes and import provides offline access to installed themes. Open a local manifest or paste a public GitHub blob or raw URL for the JSON. The optional sibling JPG or PNG is limited to 8 MiB. Themes contain data only. See Themes for examples. Menu icons use Font Awesome Free 6.7.2 (FontAwesome-LICENSE.txt).


### Appearance and navigation

Press Ctrl+, and select Appearance to choose the theme and accent color. Utility pages reuse one tab. Previously opened tabs are preserved. Turn off animations to disable easing in native lists.

### Developer tools and extensions

- Press F12 or Ctrl+Shift+I for DevTools. Select Network → Img and reload to inspect images.
- Ctrl+U opens the original page HTML or a labeled DOM snapshot if unavailable. Ctrl+F searches the code. Enter or F3 advances.
- Use the Avello menu on a Chrome Web Store or Microsoft Edge Add-ons listing or paste its link under Ctrl+Shift+E. Bare IDs target Chrome. Import supports Default and Profile N directories.
- Only install trusted extensions. Packages are unpacked for WebView2. Avello does not independently verify CRX signatures. API support and automatic updates are not guaranteed.

## What's new in 1.9.0

- The performance manager explains why background tabs are staying awake without adding WebView2 calls during painting.

## Earlier performance features

- Switch between tabs with fewer calls to WebView2 and less repainting.
- Choose Eco, Balanced, Turbo or Gaming mode and set CPU and memory limits.
- Use faster Shield filtering and stricter checks for segmented downloads.

See the [performance measurements and limitations](PERFORMANCE.md) and [release history](CHANGELOG.md).

## Two pages in one window

Open two websites and press **Ctrl+Shift+S**, or right-click the second tab and choose **Открыть рядом**. Drag the divider to resize. Right-click it to swap, stack, equalize or end the split. Narrow windows stack automatically. Both pages stay awake. Selecting a third tab or restarting ends the pairing.

**Копировать чистую ссылку** in the main or tab menu removes common tracking tags from the copied URL only. Recognized signature and authorization parameters preserve the original URL.

Inspired by [Floorp](https://docs.floorp.app/docs/features/split-view/), [Zen](https://docs.zen-browser.app/user-manual/split-view), [Brave](https://brave.com/glossary/utm/).

**English** | [Русский](README.ru.md)

[Download Installer (AvelloSetup.exe)](https://github.com/iDominiqe/Avello/releases/latest/download/AvelloSetup.exe) · [Portable ZIP (Avello-Native-x64.zip)](https://github.com/iDominiqe/Avello/releases/latest/download/Avello-Native-x64.zip) · [Changelog](CHANGELOG.md)

**Avello Native** is a fast, lightweight desktop browser for **Windows 10 / 11 x64** written in **Rust** on top of native **Win32 GDI / DWM** and **Microsoft Edge WebView2** (`wry`). It combines a low-overhead native UI shell with built-in ad/tracker blocking, encrypted password management, Chromium extension support, isolated user profiles, 60 FPS glass animations, and verified automatic updates.

---

## Native settings and start page

Open `avello://settings` with Ctrl+, and press Ctrl+F to search across categories. The sidebar has been removed. Internal pages open as native tabs. GitHub download links refer to the published release.

Drag shortcuts to reorder them. Icons are cached locally after visiting matching sites. Enable the CPU and RAM widget or automatic game mode in Settings. Game mode applies a shorter idle timeout to eligible background tabs while Avello is minimized or Windows reports a full-screen Direct3D game.

## Start page and resource limits

Use Add to create shortcuts. Right-click to edit, move or delete them. Each profile stores up to 48 shortcuts.

The CPU and RAM options in Performance control logical processors and committed memory for the Avello process tree after restart. Both limits are optional. Child processes may inherit them. A low memory cap can cause allocation failures and data loss. Start AvelloNative.exe with `--no-limits` to recover and reset both settings. GitHub download links point to the latest published release.

## Screenshots

### Earlier version of the start page
![Avello Native Dark Home Screen](docs/screenshots/home-dark.png)

### Live Web Browsing & Avello Shield
![Avello Native Web Browsing](docs/screenshots/browsing-web.png)

---

## Key Features

- **🛡️ Avello Shield & YouTube Optimization**
  - Built-in ad & tracker blocker with **Basic** (blocks ads including YouTube ad networks & endpoints), **Balanced** (default, caching EasyList & EasyPrivacy rules locally in `shield-v1.json`), and **Strict** (filters cross-site pings and additional session trackers while allowing unlisted scripts and APIs).
  - Each page keeps the latest 64 blocks in memory with time, hostname, resource type and reason. Paths and query strings are omitted. Clearing the log keeps aggregate counts. Navigation resets both.
  - Compatibility persists for the exact host. It keeps ad network and automatic pop-up blocking, allows trackers and the IMA player bootstrap script, and disables cosmetic filtering. Dedicated exceptions cover Turnstile, reCAPTCHA and hCaptcha assets.
  - [Additional Shield rules](https://github.com/iDominiqe/Avello/blob/main/filters/shield-v1.json) ship with the app and refresh daily from GitHub or on demand. The update request contains no browsing addresses or log entries. Avello checks the JSON format, size and revision before replacing the cached copy in `shield-extra-v1.json`. On failure it retains the last working rules and retries in one hour while running.
  - Per-host exceptions, third-party cookie controls (`Network.setCookieControls`), 256-entry domain decision cache per page, and scoped playback rules for embedded YouTube videos.
- **🔐 Password Manager & Autofill**
  - Local credential storage (`vault.dat`) encrypted per Windows user via **Windows DPAPI** (`CryptProtectData` / `CryptUnprotectData`).
  - Non-blocking save/update offer banner, exact `origin` (`scheme://host[:port]`) autofill and multi-account picker, 18-character `BCryptGenRandom` password generator, clipboard copy with 30-second auto-clear, WebView2 general form autofill toggle (`Ctrl+Shift+P`), and RFC 4180 CSV credential import/export (Chrome/Firefox/Bitwarden compatible).
- **🔖 Bookmarks Import & Export**
  - One-click import from **Chrome, Edge, Brave, Vivaldi, and Yandex Browser**, plus Netscape HTML bookmark file import and export directly from the Bookmarks page.
- **🧩 Chromium Extensions Support**
  - Real-time extension management powered by native WebView2 APIs (`ICoreWebView2Profile7` / `ICoreWebView2BrowserExtension`).
  - Install from the **Chrome Web Store** (by URL or 32-character extension ID), unpacked directories (`manifest.json` MV2/MV3 + `_locales`), or `.crx` / `.zip` packages with pre-extraction ZIP path validation.
  - One-click import from **Chrome, Edge, Brave, Vivaldi, and Yandex Browser**, plus `chrome-extension://` popup and options pages (`Ctrl+Shift+E`).
- **🎨 Design & 60–240 Hz Animations**
  - Light and Dark themes, customizable accents, Windows 11 DWM rounded corners and accent borders.
  - High-refresh `Motion` engine auto-detecting monitor Hz (`60` / `120` / `144` / `240 Hz`) backed by cached GDI fonts, stock brushes, and a persistent `BackBuffer` — halting timers completely when idle or minimized for 0% idle CPU usage.
- **👤 User Profiles & Guest Mode**
  - Complete per-profile data isolation under `%LOCALAPPDATA%\AvelloNative\Profiles\<id>` (WebView2 storage, tabs, preferences, bookmarks, DPAPI vault, extensions).
  - Run multiple profiles simultaneously in separate windows (`instance.lock` per profile), switch profiles from the Profiles page (`Ctrl+Shift+U`), launch directly with `--profile <id>`, or start a temporary auto-cleaned session via `--guest`.
- **🔄 Automatic Browser Updates**
  - Background GitHub Releases check (`native-vX.Y.Z`, 24-hour cooldown) with non-blocking update banner and dedicated Updates page (`… → Обновление браузера`).
  - SHA-256 verification against GitHub asset digests, ZIP validation, transactional replacement and relaunch into the active profile. The built-in updater restores the previous binaries on replacement or launch failure, including a nonzero exit within ten seconds. The Updates page offers manual rollback when the installer or updater has saved a previous version in `.avello-previous`. The current profile stays in place.
- **⚡ Memory Management, Multi-Threaded Downloads & Task Manager**
  - Segmented HTTP/HTTPS multi-threaded downloader (`4`/`6`/`8` parallel WinHTTP range threads for files `>= 2 MiB` with automatic WebView2 fallback, Pause/Resume/Cancel, speed & progress bar).
  - Three sleep policies (**Balanced**, **Economy**, **Maximum**) with Windows low-memory adaptation (`85%+` memory load or `< 1 GiB` free), form/media/camera/mic protection, and one-click **Освободить RAM** working-set trim in **Task Manager** (`Shift+Esc`).
- **Native settings and address bar**
  - Enable tab previews in Appearance. New profiles start with previews off.
  - Search open tabs, bookmarks, and local history (`500` unique URLs) directly from `Ctrl+L`, with optional opt-in Google Search suggestions.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+L` | Focus address bar |
| `Ctrl+F` / `F3` | Find on page (next / previous with `Enter` / `Shift+Enter`) |
| `Ctrl+T` / `Ctrl+W` | New tab / Close tab |
| `Ctrl+M` | Mute / unmute tab audio |
| `Ctrl+Shift+T` | Reopen recently closed tab (up to 25) |
| `Ctrl+Tab` / `Ctrl+1…9` | Switch tabs |
| `Ctrl+Shift+Y` | Open all tabs |
| `Ctrl+Shift+B` | Open bookmarks |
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
# Run release build, unit tests, and create Avello-Native-x64.zip
.\package.ps1

# Build the online installer AvelloSetup.exe
.\installer\build.ps1

# Run the live WebView2 runtime integration test
cargo test --release --locked runtime_test::sleep_and_resume -- --ignored --nocapture
```

See [PERFORMANCE.md](PERFORMANCE.md) for memory/latency benchmarks and [CHANGELOG.md](CHANGELOG.md) for the release history.
