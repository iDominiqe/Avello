# Changelog

## 2.6.6 · Updater 301 Redirect Fix, Translator Reliability & Overlay Polish

- Fixed `"GitHub вернул код 301"` during update checks (`src/updater.rs`, `fetch_latest_release`) and GitHub raw asset fetches (`src/themes/catalog.rs`, `src/themes.rs`, `src/shield/feed.rs`) by enabling WinHTTP redirect following (`allow_redirects = true`) so `api.github.com` repository ID redirects resolve transparently.
- Fixed a permanent retry lock in the offline `DE → RU` Bergamot worker (`src/translate.rs`, `src/translate/local.rs`) so transient initialization or download failures recover cleanly on subsequent translation attempts, and increased WASM initialization timeout to 60s.
- Added short-phrase duplicate-word cleanup (`local::clean_short`, e.g., `"Цена цены"` → `"Цена"`), an upfront `"Downloading offline translator (48 MB)…"` progress notice, and explicit HTTP 429 rate-limit feedback when Google Translate throttles requests (`src/actions.rs`, `src/i18n/dict.rs`).
- Polished `AvelloUpdateOverlay` to omit `/ 0.0 MB` when the server omits `Content-Length` (`src/updater/overlay.rs`).

## 2.6.5 · Page translation

- Fixed delivery of translation results from background workers to the browser window. Navigation and cancellation invalidate outstanding results.
- Use the page language as a hint for short phrases, translate search placeholders and track text changes in dynamically updated listings.
- Limit translation work to three concurrent workers across all tabs. Report partial translations and avoid splitting requests repeatedly on network errors.

## 2.6.4 · Permissions, theme preferences and download reliability

- Avello stores decisions for camera, microphone, location, notifications, clipboard reads and multiple downloads. Before the first navigation, Avello clears legacy WebView2 overrides for these HTTP(S) permissions. Guest decisions remain in memory.
- Website context menus accept keyboard navigation and return focus to the page on dismissal.
- Installed themes remember individual accent, font, radius and glass preferences. Swatches use the same palette as the interface. Switching back to Native restores the previous choices or the default Sky accent.
- Flat wallpapers stay stationary and no longer trigger full-page redraws on pointer movement. Ambient effects remain available.
- Parallel downloads coordinate tool installation across processes. Verified tools are staged separately and become visible only after installation completes.

## 2.6.3 · Antigravity / Codex Dark Theme & Anti-Aliased D2D UI

- Redesigned the default **Avello Dark** theme (`src/design.rs`, `src/profile.rs`) into a deep obsidian-graphite palette (`#0d0f14` base, `#161922` elevated surfaces, `#222633` hover, `#f3f5f9` / `#8f97a8` typography, crisp `#73b7ff` default accent, and restrained neutral dark accents).
- Upgraded `Canvas::card` and `Canvas::fill` (`src/paint.rs`, `src/paint/studio.rs`) to render rounded rectangles and 1px hairline borders with anti-aliased **Direct2D** surfaces (`solid_panel`), plus explicit `NULL_PEN` in GDI fallback to eliminate jagged corner staircases and mismatched inner/outer arcs.
- Fixed Settings sidebar visual bugs (`page_navigation` in `src/paint.rs`, `settings_frame` in `src/paint/appearance_ui.rs`): symmetric horizontal padding around navigation items, removed overflowing concentric halos on active pills, added a crisp `3px` left accent indicator bar with high-contrast text, and toned down toggle/swatch/selector halos (`src/paint/utility.rs`, `src/paint/header.rs`).

## 2.6.2 · One-Click Auto-Updater & Branded Progress Overlay

- Added **1-click automatic installation** from both the in-browser update banner (`"Установить"`) and `avello://updates`: clicking install now immediately downloads, verifies SHA-256, unpacks, swaps binaries, and restarts Avello without extra confirmation prompts (`src/updater.rs`).
- Added a theme-aware floating layered progress window (`src/updater/overlay.rs`) painted with `UpdateLayeredWindow` (`AvelloUpdateOverlay`) so real-time download progress (MB & %), SHA-256 check, unpacking, and restart steps stay clearly visible above live WebView2 pages, with **Minimize to background** and **Cancel** actions.
- Added inline progress percentage/bar and **Show update window** restore action on `avello://updates` and the update banner (`src/paint.rs`, `src/main.rs`).
- Upgraded `src/updater/apply.ps1` with a centered theme-matched progress splash window during the brief browser close-and-relaunch swap (`--no-splash` preserved for automated headless tests).
- Localized all new updater strings across `RU / EN / DE / ES / FR` (`src/i18n/dict.rs`) and bumped application metadata to `2.6.2` (`Cargo.toml`, `icon.rc`).

## 2.6.1 · Streaming downloads

- Added automatic FFmpeg installation and updated format selection for Pinterest and YouTube.

## 2.6.0 · Browsing and site controls

- Added incognito windows with Ctrl+Shift+N, print and save commands, site permission controls and improvements to video detection on Reddit and feed pages.

## 2.5.0 · Living Themes

- Added ambient particles, pointer lighting and motion for imported wallpapers. Version 2.6.4 removes the motion of flat backgrounds.

## 2.4.0 · Studio Visuals: UI Shapes, Glow & Atmospheric Gradients

- Extended Studio `Style` tokens (`src/themes/style.rs`) with backward-compatible optional `shape` (`Rounded`, `Pill`, `Chamfer`, `Sharp`), `backdrop` (`Solid`, `Aurora`, `Mesh`), and `glow` (`0..=100`).
- Added cached 320×180 GPU/DIB gradient backdrops (`Aurora` and `Mesh`) on the New Tab page (`src/paint/skin.rs`, `src/paint.rs`) so themes without custom image wallpapers still render rich atmospheric backgrounds.
- Applied custom `Shape` silhouettes and accent `glow` across tabs, active tab indicator stripes, address bar, toolbar buttons (`src/paint/header.rs`), Start Page search/shortcuts, and layered popup menus including anti-aliased 45° chamfered corners (`src/menu/surface.rs`).
- Upgraded the interactive Theme Editor (`src/themes/editor.rs`) with **Shape**, **Backdrop**, **Accent Glow** controls, DPI/screen-aware adaptive scaling, a larger live preview, and **6 one-click designer presets** (`Cyber`, `Sakura`, `Aurora`, `Sunset`, `Emerald`, `Nordic`).

## 2.3.1 · Feed post & HLS/DASH fallback for yt-dlp downloads

- Fixed `Unsupported URL` when downloading videos directly from social feeds (e.g. Reddit `https://www.reddit.com/`): `src/media.js` now walks Shadow DOM hosts and post containers (`shreddit-player`, `shreddit-post`, `article`, `[data-testid="tweet"]`) to extract the specific post permalink, post title, embedded iframe URL, or HLS/DASH manifest (`.m3u8` / `.mpd`).
- Added automatic fallback in `src/ytdlp.rs` so if `yt-dlp` reports `Unsupported URL` on the page URL, it automatically retries using the extracted HLS/DASH manifest URL.

## 2.3.0 · Built-in yt-dlp Integration for Streaming Video & Audio

- Added `src/ytdlp.rs` to automatically handle MSE/HLS and streaming media (YouTube, Twitch, SoundCloud, etc.) when clicking the **Download** button in the Media panel or Mini player.
- Automatically detects system `yt-dlp.exe` / `ffmpeg.exe`, or downloads official `yt-dlp.exe` from GitHub Releases over HTTPS with SHA-256 verification into `%LOCALAPPDATA%\Avello\Tools\yt-dlp.exe` on first use.
- Added `DownloadKind::Stream` in `src/web.rs`, `src/downloads/manager.rs`, and `src/paint/download_ui.rs` with live percentage/speed progress, cancellation (`child.kill()`), and seamless completion into the Download Manager (`Ctrl+J`).

## 2.2.2 · Download Button in Video & Audio Players

- Added a **Download** button (`\u{e896}`) to both the **Media panel** popup (`src/paint/media_ui.rs`) and the floating **Mini player** titlebar (`src/media/mini.rs`).
- Extracts active `<video>` / `<audio>` or `<source>` URLs across main frames and iframes on demand (`src/media.js`), derives sanitized filenames from the URL or page title, attaches tab cookies and `Referer`, and dispatches directly into Avello's Download Manager (`src/media.rs`, `src/downloads.rs`).
- Added Range + single-stream `200 OK` fallback in `src/downloads.rs` (`start_media_download`, `prepare_single_stream`) plus direct `blob:`/`data:` Blob downloads and clear notifications when encountering segmented MSE/HLS streams.

## 2.2.1 · Complete UI localization coverage & WebView2 language sync

- Fixed remaining untranslated UI strings across all 5 languages (`RU / EN / DE / ES / FR`), including the Settings navigation header (**My Avello** / **Мой Avello**), Appearance designer options, Media and Download popups, Shield block reasons and filter statuses, Resource Manager hints, Updater status banners, and Theme Editor custom draft titles (`src/i18n.rs`, `src/i18n/dict.rs`).
- Added duplicate-key dictionary checks and dynamic formatting pattern tests covering `MB/s` units, multi-segment `·` captions, update verification notices, and password save prompts.
- Synchronized WebView2 `--lang=<bcp47>` browser environment arguments with the selected UI language at startup (`src/main.rs`, `src/turbo.rs`).

## 2.2.0 · Built-in Webpage Translator

- Added an address-bar **Translate** button (`src/paint/header.rs`, `src/chrome.rs`), a right-click website context menu entry (`src/menu/web.rs`), and a **Tools → Translate page…** entry (`src/actions.rs`).
- Built an on-demand, zero-startup-overhead DOM translator (`src/translate.js`, `src/translate.rs`) that traverses visible text nodes, page title, and UI attributes (`placeholder`, `title`, `alt`, `aria-label`, button `value`), skipping `<code>`, `<pre>`, `<script>`, `<style>`, `<svg>`, editable fields, and `.notranslate` blocks.
- Added parallel WinHTTP Google Translate batching with string deduplication, automatic bisect fallback for exact node alignment, progressive DOM application, `MutationObserver` support for dynamic pages, instant **Show original** restoration, and 12 target languages (`ru`, `en`, `de`, `es`, `fr`, `uk`, `pl`, `pt`, `it`, `tr`, `ja`, `zh-CN`).

## 2.1.0 · Multi-language localization (RU / EN / DE / ES / FR)

- Added a 5-language localization system (`src/i18n.rs`, `src/i18n/dict.rs`) supporting **Русский**, **English**, **Deutsch**, **Español**, and **Français**.
- Added persistent `lang` preference in `Prefs` and an **Interface language** picker (`52`) under **Settings → General**, indexed in Settings search across all 5 languages.
- Localized menus (while keeping icon mapping intact), system fallback menus, New Tab dates, address/search placeholders, notifications, downloads, media, Shield, Theme Gallery, Theme Preview, and Theme Editor.

## 2.0.0 · Final polish and full verification

- Added Theme Editor (`51`) to Settings groups, search aliases, and setting hints so users can find it directly from Settings search.
- Resolved `clippy::while_immutable_condition` and clean-lint issues across theme dialogs, menu font loading, actions, and page routing.
- Verified full offline unit suite, local WebView2 runtime integration tests, updater transaction rollback test, and multi-theme release profile runs at version `2.0.0`.

## 1.19.0 · Full Theme Editor

- Added an interactive Avello Studio **Theme Editor** (`src/themes/editor.rs`) accessible from **Settings → Appearance** and **My themes**, with real-time live preview for both New Tab and Settings pages.
- Added full visual token editing: dark/light base, layout style (`Classic`, `Glass`, `Arcade`, `Sakura`), typography (`System`, `Rounded`, `Mono`), 6-swatch RGB color picker (`ChooseColorW`) with live WCAG contrast diagnostics, one-click auto-contrast (`Swatches::ensure_contrast`) and accent harmony generation (`Swatches::from_accent`), plus corner radius, clock size, search width, glass opacity, wallpaper JPEG/PNG selection and dim steppers.
- Added direct Save & Apply into local Studio packages (`save_and_apply_bundle`) and portable `.json` + sidecar image export (`Экспорт в .json…`).

## 1.18.5 · Faster cold startup

- Parallelized password vault, download history (DPAPI) and updater rollback loading with native window creation and deferred completion until right after `ShowWindow`/`UpdateWindow` (with guards before page/view access and shutdown).
- Removed intermediate `serde_json::Value` AST allocation from `Recovery::decode` and avoided synchronous `sync_all()` (`FlushFileBuffers`) on the ephemeral `session.running` startup marker.
- Deferred Shield background cache/feed threads until after the first frame, started Studio wallpaper pre-decoding in parallel when launching to the Start Page, and started WebView2 environment warm-up immediately after startup paint.
- Painted the Start Page on the initial frame when no web URL is queued at launch.

## 1.18.4 · Graphics and GPU optimization

- Reused thread-local Direct2D factories, DirectWrite factories and `ID2D1DCRenderTarget` instances in Studio rendering, preferring hardware-capable `D2D1_RENDER_TARGET_TYPE_DEFAULT` with automatic software fallback and target recovery.
- Cached pre-scaled Start Page wallpapers with `HALFTONE` filtering and dirty-rectangle `BitBlt`, avoiding repeated full-frame `StretchDIBits` during hover, clock ticks, resource widget updates and focus animations.
- Cached the glass header gradient strip, culled off-dirty home page drawing while preserving hit targets, and reused offscreen `BackBuffer` surfaces for address suggestions, media controls, mini-player and download popups.

## 1.18.3 · Unified menu design

- Replaced owner-drawn popup menus with a unified layered Rust menu component for the main browser menu, submenus, utility controls and right-click context menus across tabs, bookmarks, downloads, split view and web pages.
- Adapted menu panel borders, hover highlights, density and corner radius to the active Native or Studio theme layout, with ease-out reveal animation and single-row dirty hover repaints.
- Measured row widths from text labels, shortcut hints and active DPI, clamped menus within screen work areas, and kept standard Windows menus when a screen reader or High Contrast mode is active.

## 1.18.2 · Turbo and page preloading

- Added opt-in Standard, Extended and Turbo modes with a 320 ms hover delay, network cost and memory checks, and an expiring blank WebView2 controller.
- Added optional foreground navigation and video priority for multi-part transfers. Manual bandwidth limits remain in effect.
- Removed a duplicate Shield exception and pause lookup from the WebView2 request handler.

## 1.18.1 · Tabs and address bar

- Added smooth tab opening, closing and rearrangement. Tab controls follow their visible positions during transitions.
- Kept the overflow position stable when switching between visible tabs. Added an All tabs button and overflow indicator.
- Grouped toolbar actions outside the address field, aligned suggestions with the field and added a themed focus ring and an empty-field hint.
- Added first-click address selection while preserving native text editing, range selection and keyboard shortcuts.
- Reused rounded panel edges and limited header animation repaints to the top of the window.

## 1.18.0 · Avello Studio and bookmark recovery

- Added Studio alongside plain Native modes. The new Neon wallpaper is a separate gallery download.
- Reused the new tab renderer for the Appearance thumbnail, including the wallpaper, real shortcuts and clock. Fixed shortcut contrast and the Ctrl+L hint.
- Added cached Direct2D glass surfaces and DirectWrite clock text for compatible themes with a GDI fallback. Theme authors can set the optional `style.glass_opacity` percentage.
- Show the exact theme radius and identify the active package among installed variants. Keep the wallpaper preference if the image is temporarily unavailable.

- Added a five-second Undo action to the removal toast for bookmarks and history entries.
- A failed backup copy no longer rolls back an edit saved in bookmarks.json. Startup repairs the copy from the primary file.
- Restored removed entries at their prior list position when Undo succeeds.

## 1.17.0 · Bookmark, history and tab controls

- Added edit and delete buttons to bookmarks and a delete button to every history entry. Right-click opens a menu with open in a new tab, copy link, edit bookmark and delete.
- Bookmark edits and removals update both `bookmarks.json` copies. Removing a history entry immediately saves the profile and refreshes its backup; the removed entry no longer appears in local search.
- Added search by title and URL to the **All tabs** page. **Ctrl+F** focuses the field, and each page keeps its own query.

## 1.16.1 · Consistent native menus

- Unified navigation, headers and selection feedback across the 12 internal pages. Reused switch styling in settings, passwords, updates, extensions and media controls.
- Added icons and value controls to the rest of Settings, including search results. Added empty states for bookmarks, history and searches.
- Applied density and corner preferences to native popup menus, with separate areas for icons, command labels and shortcut hints.
- Shared list geometry between rendering, scrolling and tab selection.

## 1.16.0 · Native appearance editor

- Added a responsive appearance panel with a live window sample, highlighted accent swatches, font selection and draggable density and corner controls.
- Added automatic light and dark switching with Windows, optional stronger focus outlines, setting separators and compact navigation.
- Preserved the automatic website preference, solid start pages, gallery and searchable settings.

## 1.15.1 · Plain start pages and matching website colors

- Avello Light and Avello Dark now use solid white and dark start pages. Removed the five bundled landscapes, local wallpaper and video controls, and pointer parallax. Optional gallery art stays still.
- Existing and new profiles now default to following Avello for website colors. WebView2 receives the preference before navigation and when the theme changes. Light, dark and Windows overrides remain available.
- Previously selected local files remain untouched. Existing theme packages and their previews still work.

## 1.15.0 · Themes 2.0 and live backgrounds

- Added plain Avello Light and Dark presets, a versioned GitHub gallery, optional style tokens and a native preview of both the start page and appearance settings.
- Added Avello Vision, updated six gallery themes, and kept older manifests and the original catalog available. Users can remove installed packages and check for updated designs.
- Added pointer parallax with a settling timer and optional local muted MP4 loops. The native decoder loads on demand and stops when leaving the start page. Static themes remain usable without Media Foundation.

## 1.14.0 · Media controls and video

- Added a toolbar panel and Ctrl+Shift+M for selecting media tabs, playback controls, ten-second skips, volume and diagnostics.
- Added a resizable floating player for compatible videos, including direct child frames. The same WebView moves between windows. Automatic floating on tab switches is opt-in.
- Protected playing tabs and floating players from suspension and discard. The task manager explains why each tab stays awake.
- Added fullscreen window handling with a brief site indicator, Esc to exit and restoration of the previous window placement.

## 1.13.0 · Download Manager 2.0

- Added a four-item toolbar panel, filename search, file and status filters, combined speed history, per-range progress, and remaining time estimates.
- Added a first-in, first-out queue with configurable concurrency and group controls. The optional live speed cap is shared by Avello workers. WebView2 retains control of fallback transfer rates.
- Saved up to 200 past entries per regular profile with Windows DPAPI. Guest sessions skip persistence. Removing history keeps completed files.
- Added manual restart recovery for eligible segmented downloads. File data is flushed before saving range offsets. Resume checks the partial file, byte ranges, total size and server validator. Completion never overwrites an existing destination.

The [Prism download manager](https://github.com/FortoGraphy/prism-download-manager) inspired the progress display, queue controls and checkpoint design. Avello uses its own native Rust implementation.

## 1.12.0 · Stability and recovery

- Added per-profile recovery copies of settings, tabs, history and bookmarks. Startup checks file structure and values and can recover valid fields when a backup is unavailable.
- Added a startup crash guard and persistent Ctrl+Shift+T history for regular profiles with history and session restore enabled.
- Task Manager distinguishes a slow load from an unresponsive renderer. A stalled page stays open for the user to decide when to reload.
- The installer and in-app updater keep the previous browser binaries for manual rollback. The updater also handles launch failures and early crashes. The WebView2 test waits for each script callback separately from navigation events.

## 1.11.0 · Avello Shield 2.0

- Added a per-page in-memory log of the last 64 blocked requests and windows. Entries show the time, domain, resource type and reason.
- Added a site troubleshooting panel and a temporary pause for the exact host. Persistent site settings and global cookie controls remain separate.
- Bundled additional filters with automatic and manual GitHub updates, revision checks, cached fallback and scoped fixes for list matches.
- Extended protection against click-triggered pop-ups and same-tab redirects to known pop-under networks. Direct browser commands remain available.
- Improved CAPTCHA resource compatibility while retaining the existing embedded player rules.

## 1.10.0 · Search history and bookmarks

- History and bookmarks now have their own local search fields. Search by title or URL, or press Ctrl+F on either page.
- Search results retain their original entry indices and update when the underlying list changes. Results are cached between changes.

## 1.9.0 · Task manager sleep reasons

- The performance manager now explains why each loaded background tab remains active, including visibility, profile mode, downloads, audio, screen capture, pinned tabs, site exceptions and pending sleep checks.
- Reasons use state already maintained by Avello and do not add WebView2 polling during painting.

## 1.8.0 · Scrolling and tab switching

- The temporary cover before a WebView's first frame uses the window palette. Newly created views have a separate presentation state, including lazily restored tabs. The cover expires after at most 650 ms of scheduled waiting. Repeated selection does not reset the deadline.
- Balanced mode briefly keeps the previous hidden tab at normal memory priority when memory pressure is low. This applies to one tab for about five seconds.
- On changing pages, form detection groups updates and defers checks in hidden documents. Find checks text before asking for element geometry.
- Reduced painting behind visible web content. Fine wheel movements have a shorter easing time in native lists, and scrolling against a boundary no longer restarts the animation.

## 1.7.0 · Avello Shield

- Added an optional compatibility setting for individual hosts. It keeps network ad and automatic pop-up blocking while allowing trackers, banner elements and the IMA player bootstrap script.
- The shield panel shows separate counters for ads, trackers and pop-ups. F5 and the reload button now return to the originating tab and refresh the site.
- Narrowed cosmetic rules that could hide content around a player. Added path-specific exceptions for embedded YouTube, media requests and reCAPTCHA.
- Blocked dedicated ad servers on related publisher domains and additional pop-under scripts. Reduced repeated script injection and URL processing for media requests.

## 1.6.9 · Tab loading and background work

- Opening multiple URLs at launch now gives the first tab priority. Avello reduces concurrent background loads when the system or the browser approaches its memory limit. Selecting a queued tab opens it immediately.
- Sleeping tabs no longer trigger repeated working set trims. Avello checks audio before suspending a tab and before unloading it.
- Settings reuse the list of options while scrolling and hovering. Palette names Arctic, Volt and Sakura are searchable in Russian.
- WebView2 preparation can retry after an asynchronous initialization error.

## 1.6.8 · Anime Room

Added the Sakura palette, pixel clock, pastel shortcut windows and a new optional wallpaper in the GitHub gallery.

## 1.6.7 · Navigation

Settings and library pages share one navigation list. Downloads is accessible from every section and uses the same action as Ctrl+J.

## 1.6.6 · Embedded video

Shield blocks third-party popunder scripts from goatsbat.com that intercept play clicks. Media requests keep their normal handling.

## 1.6.5 · GitHub theme gallery

On-demand previews, cached catalog, offline installed themes and verified wallpaper downloads. Optional themes are excluded from the browser ZIP.

## [1.6.4] — Local build

- Added AV-06 Arctic and Volt with matching light and dark window palettes, beveled controls, a segmented local clock, and a responsive new tab layout.

## [1.6.3] — Local build

- Adjusted strict filtering for challenge scripts, third-party APIs and streaming. Left video controls to the player.
- Restored white page backing and editable search on the new tab.
- Shortened the main menu and added Font Awesome icons.
- Added data-only theme previews, local and GitHub imports and four bundled themes.

## [1.6.2] — Local build

- Added six window palettes and a compact palette picker.
- Reuse a single utility tab for settings and related pages.
- Preserve precision wheel input, animate native lists and enable Chromium smooth scrolling.
- Limit repeated title updates and clip desktop painting to the damaged area.

## [1.6.1] — Local build

- Enabled DevTools and searchable source viewing with a labeled DOM fallback.
- Added Microsoft Edge Add-ons links, store page menu installation and multi-profile import.
- Omit reserved store metadata when staging unpacked extensions.

## [1.6.0] — Local build

- Replaced the dock with native utility tabs and grouped settings with local search.
- Ctrl+Shift+B opens bookmarks. Ctrl+Shift+Y opens the tab list.
- Preserved the previous tab preview preference and made previews opt-in for new profiles.

## [1.5.0] — 2026-12-18

- Improved first-view rendering and reduced redundant tab activation, layout, bounds and memory-level calls.
- Reduced WebView2 Shield request costs and strengthened cache/resource evaluation.
- Improved tab startup, memory adaptation and unified Eco/Balanced/Fast/Gaming performance modes.
- Strengthened multithreaded download range boundaries and added 2 MiB four-thread SHA-256 coverage.
- Added a 3-run local benchmark against the 8130484 baseline, Chrome and Edge for 5 and 30 tabs.

## [1.4.0] — Local build

- View two web tabs together with Ctrl+Shift+S, resize the panes and keep both visible tabs awake.
- Copy links without common marketing parameters from the tab or main menu. Preserve recognized signed URLs.

## [1.3.0] — Local build

- Hide the dock in new profiles and keep explicit visibility preferences.
- Add shortcut reordering by drag and drop, cached site icons and adaptive icon contrast.
- Add wallpaper blur and dimming, an optional resource widget and automatic game mode.

## [1.2.0] — Local build

- Added custom and plain backgrounds, editable shortcuts and responsive pagination.
- Added optional Windows job limits for logical processors and committed memory, plus a --no-limits recovery switch.

## [1.1.1] — Heavy Page Performance, Flicker Fix & Compact Chrome

### Added

- **Bookmark & Password Import/Export (`src/transfer.rs`)**:
  - Bookmarks panel (`Ctrl+D` / Bookmarks header `…`): one-click import from **Chrome**, **Edge**, **Brave**, **Vivaldi**, and **Yandex Browser** (`Default\Bookmarks` JSON), Netscape HTML bookmark import (`<A HREF>`), and Netscape HTML export (`avello-bookmarks.html`).
  - Passwords & Forms panel (`Ctrl+Shift+P`): **Импорт из CSV…** supporting Chrome/Edge, Firefox, and Bitwarden RFC 4180 CSV headers, plus **Экспорт в CSV…** (`avello-passwords.csv`) guarded by a plain-text security confirmation dialog.
- **Open File & Reveal in Folder in Downloads (`Ctrl+J`)**
  - Completed downloads (both WebView2 and multi-threaded) now show **Open file** and **Show in folder** action buttons directly in the Downloads panel.
- **Tab Audio Indicator & Quick Mute (`Ctrl+M`)**
  - Displays live speaker/muted status on horizontal and vertical tabs (via `ICoreWebView2_8` audio/mute events), toggles audio with a single click, `Ctrl+M`, or tab context menu, and shows audio state in Task Manager.
- **Find on Page (`Ctrl+F` / `F3`, `src/find.rs`)**
  - Compact find bar with live match counter (`current / total`), `Enter` / `Shift+Enter` / `F3` navigation, `Esc` close, and non-destructive `CSS.highlights` page text highlighting.
- **Unique Procedural Wallpapers (`src/landscape.rs`)**
  - Redesigned all 5 built-in Start Page landscapes (*Сумерки*, *Лагуна*, *Янтарь*, *Аврора*, *Полночь*) as distinct scenes: ocean laguna, dusk desert dunes, alpine arctic fjord aurora, and deep-space crescent planet nebula.

### Improved & Fixed

- **Hardware Composition & Anti-Flicker**
  - Set `ICoreWebView2Controller2::SetDefaultBackgroundColor` to the active theme background color on creation and theme change, eliminating white flashes when opening pages in Dark mode.
  - Reordered `Browser::activate` to resize and show the target WebView before hiding the previous one, removing blank-frame flicker on tab switching.
  - Removed software `SetWindowRgn` clipping from the child WebView2 HWND (`Browser::layout`), keeping hardware DirectFlip / MPO active on heavy pages, high refresh displays, and 4K video playback.
- **Heavy Page Responsiveness**
  - Filtered `autofill.js` `MutationObserver` to added `input[type="password"]` nodes (500 ms debounce) instead of rescanning the DOM on every SPA mutation.
  - Replaced `url::Url::parse` in `shield.rs` hot request hook with zero-allocation `fast_host_path` parsing and early exit for `FONT` resources.
  - Throttled loading-only address bar shimmer to 30 FPS (keeping 60–240 Hz exclusively for interactive animations) and added a partial address-strip paint fast path in `paint.rs`.
  - Fixed `BackBuffer` full-fill initialization on fresh buffer allocation and corrected drawer viewport origin offset.
- **Compact Chrome (`98 px → 76 px`)**
  - Reduced top chrome height from `98 px` to `76 px` (`38 px` tab strip + `38 px` address bar), scaled window/nav/address icons to `28×28`, compacted the dock (`40 px` default / `32 px` compact), and reduced outer margins (`6 px`).

## [1.1.0] — High Refresh Rate, Performance, Multi-Threaded Downloads & Shield Refinement

### Added & Improved

- **High Refresh Rate Animations (60–240 Hz)**
  - Automatic monitor refresh rate detection via `EnumDisplaySettingsW` (`WM_DISPLAYCHANGE` and `WM_DPICHANGED` aware) plus a **Частота кадров** selector in Settings (`Auto`, `60 Hz`, `120 Hz`, `144 Hz`, `240 Hz`).
  - Uses temporary `timeBeginPeriod(1)` only while animations above 60 Hz are active and restores the standard Windows timer period immediately when idle or minimized.
- **GDI Rendering & RAM Optimization**
  - Added reusable `BackBuffer` and `FontCache` (`cached_font`) plus stock `DC_BRUSH` fills in `paint.rs`, eliminating per-frame bitmap, DC, brush, and font allocations during 120–240 FPS redraws.
  - Added one-click **Освободить RAM** button in Task Manager (`Shift+Esc`) to release GDI buffers, clear cached previews/wallpapers, suspend eligible background tabs, and trim the process working set (`SetProcessWorkingSetSize`).
  - Automatically releases `BackBuffer`, wallpaper memory, and trims the working set on window minimize and tab discard.
- **Multi-Threaded Segmented Downloads (`src/downloads.rs`)**
  - Intercepts HTTP/HTTPS downloads `>= 2 MiB` via `ICoreWebView2DownloadStartingEventArgs::GetDeferral`, probes `206 Partial Content` byte-range support over WinHTTP (passing WebView2 cookies), and splits supported downloads across configurable parallel worker threads (`4`, `6`, `8`, or `1` WebView2 fallback in Settings → **Потоки загрузки**).
  - Supports Pause, Resume, Cancel, live MB/s speed, thread count, progress bar rendering in the Downloads panel (`Ctrl+J`), `.avpart` cleanup on cancel, and seamless fallback to WebView2 when ranges are unsupported.
- **Avello Shield Refinement (`src/shield.rs` & `src/youtube.js`)**
  - **Basic mode** now actively blocks YouTube ad endpoints (`/pagead/`, `/ptracking`, `/pcs/activeview`, `/api/stats/ads`, `/api/stats/atr`, `/youtubei/v1/player/ad_break`), built-in ad networks, and EasyList ad domains while keeping analytics/trackers untouched.
  - **Strict mode** now preserves first-party companion CDN scripts and XHR requests (`githubassets.com`, `githubusercontent.com`, `ytimg.com`, `ggpht.com`, `wikimedia.org`, `redditstatic.com`, `twimg.com`, `ttvnw.net`, `userapi.com`, etc.) so essential UI elements on GitHub and major platforms stay functional while third-party scripts, trackers, and beacons remain blocked.
  - Enhanced YouTube script (`youtube.js`) hides updated ad overlay containers and mutes/fast-forwards unskippable `.ad-showing` / `.ad-interrupting` video slots while restoring user mute/playback rate afterward.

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

### Added

- **Open File & Reveal in Folder in Downloads (`Ctrl+J`)**
  - Completed downloads (both WebView2 and multi-threaded) now show **Open file** and **Show in folder** action buttons directly in the Downloads panel.
- **Tab Audio Indicator & Quick Mute (`Ctrl+M`)**
  - Displays live speaker/muted status on horizontal and vertical tabs (via `ICoreWebView2_8` audio/mute events), toggles audio with a single click, `Ctrl+M`, or tab context menu, and shows audio state in Task Manager.
- **Find on Page (`Ctrl+F` / `F3`, `src/find.rs`)**
  - Compact find bar with live match counter (`current / total`), `Enter` / `Shift+Enter` / `F3` navigation, `Esc` close, and non-destructive `CSS.highlights` page text highlighting.
- **Unique Procedural Wallpapers (`src/landscape.rs`)**
  - Redesigned all 5 built-in Start Page landscapes (*Сумерки*, *Лагуна*, *Янтарь*, *Аврора*, *Полночь*) as distinct scenes: ocean laguna, dusk desert dunes, alpine arctic fjord aurora, and deep-space crescent planet nebula.

### Improved & Fixed (`1.0.0` Stable Release)

- Added standard Windows `VERSIONINFO` resource to `icon.rc` (`ProductName: Avello Native`, `ProductVersion: 1.0.0`, `FileVersion: 1.0.0`, `FileDescription: Avello Native Browser`).
- Unified WinHTTP User-Agent version strings in `google.rs` and `extensions.rs` to use `CARGO_PKG_VERSION` dynamically instead of hardcoded version strings.
- Fixed keyboard focus handling in `Browser::layout` so hiding the Passwords search box returns focus cleanly to the browser window.
- Updated `README.md` for the `1.0.0` stable release and added release semver verification tests (`release_version_is_valid_semver`).
- Packaged verified portable (`Avello-Native-x64.zip`) and online installer (`AvelloSetup.exe`) binaries.
