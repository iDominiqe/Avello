# Avello — Spatial Glass Desktop Browser

**Avello** is a minimalist, Apple Vision Pro-inspired desktop web browser built with **Rust** (`browser-core` + Tauri 2) and **React + TypeScript + SCSS**, featuring Frosted/Clear/Blur liquid glass materials, a floating pill navigation dock, Chrome-style adaptive tabs, built-in ad blocking, Font Awesome 6 Free icons, tuned Chromium/WebView2 performance profiles, and a strict zero-telemetry-by-default privacy architecture.

## 🏗️ Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                      Browser App                            │
├─────────────────────────────────────────────────────────────┤
│  Frontend (React + TypeScript + SCSS)                       │
│  ├── UI Shell (tabs, toolbar, sidebar, settings)            │
│  ├── Theme Engine (CSS variables, reduced motion)           │
│  ├── Privacy Settings (consent, inspector log viewer)       │
│  └── Tauri IPC (invoke, listen)                             │
├─────────────────────────────────────────────────────────────┤
│  Backend (Rust + Tauri)                                     │
│  ├── Config Manager (TOML, live reload, import/export)      │
│  ├── Engine Abstraction (BrowserEngine trait)               │
│  │   └── WRY Engine (WebView2 on Windows)                  │
│  ├── Profiles (SQLite library and session snapshots)        │
│  ├── Privacy Guard (TelemetryGuard, OutgoingInspector)      │
│  ├── Sandbox Executor (secure process execution)            │
│  └── Auto-Updater (SHA-256 integrity check)                │
└─────────────────────────────────────────────────────────────┘
```

## ✨ Features

### 🎨 Deep UI Customization & Spatial Glass
- **Vision Pro Spatial Mode (Default)**: Detached floating pill dock with glowing `+` orb quick menu, minimalist top capsule bar, and theme-adaptive SVG brand logo
- **Liquid Glass Materials**: Switch live between **Frosted** (visionOS satin), **Clear** (iOS liquid refraction), and **Blur** (One UI depth blur) with adjustable opacity, blur, and accent glow
- **Tab Layouts**: Vision Pro Spatial pill tabs, Top Fluent tabs, Left vertical sidebar tabs, and Compact mode — all with pointer-drag reordering and Chrome-style shrinking
- **Built-in AdBlocker**: Intercepts ad navigations, popups, trackers, fetch/XHR/script requests, and strips YouTube ad payloads + auto-skips fallback ads
- **Real Tab Muting & Loading UI**: Per-tab multi-frame `<audio>`/`<video>`/`AudioContext` muting and 6 theme-styled loading animations + smooth zoom entrance
- **Tuned Performance Profiles**: Optimal, Maximum FPS, and Eco modes with configurable V8 RAM heap limit, raster threads, smooth scrolling, and background tab sleeping

### 🔒 Privacy & Telemetry Guard
- **Zero Telemetry by Default**: `telemetry_enabled = false` out of the box
- **Explicit Opt-In**: Clear consent dialog explaining what data is shared
- **Crash Reports**: Separate opt-in, requires telemetry enabled
- **Outgoing Inspector** records diagnostic attempts reported to the privacy guard.
  - Timestamp, target URL, purpose, method, headers (sanitized), body size
  - Status: Allowed | Blocked | Redacted | Failed
  - Block/allow reason
- **Live Inspector UI**: Filter by status/purpose, search, export audit log (JSON)
- **Background traffic** can include update checks, favicon requests and requests from websites.

### 🏗️ Engine Abstraction
- **BrowserEngine Trait**: Clean interface for rendering backends
- **WRY Engine** (Default): System-native WebViews via Tauri
  - Windows: WebView2 (Chromium-based)
  - macOS: WKWebView (WebKit)
  - Linux: WebKitGTK
- Windows builds use WebView2. The CEF backend is experimental and unavailable in the packaged browser.
- Each profile has a separate library and saved session. Incognito tabs are excluded from session restore and the download log. Downloads still leave files in the selected folder.

### Changes in 0.2.0
- History and bookmarks migrate from the default profile’s local storage to SQLite. A new visit preserves imported history beyond the previous 200-entry limit.
- Split View restores both panes. Session files omit inline favicon data.
- The tab sleep policy checks for editing, media playback and calls. The performance panel samples process memory and CPU on demand.
- The updater checks the exact installer filename against `SHA256SUMS.txt`. A checksum detects corrupted downloads. Verifying the publisher requires a separate code signature.

### ⚙️ Configuration System
- **TOML Config**: Human-readable `config.toml` with live reload
- **Schema**: Layout, Theme, Profile, Privacy, Startup, Advanced sections
- **Environment Overrides**: `BROWSER__SECTION__KEY=value`
- **Import/Export**: JSON and TOML snapshots
- **Validation**: Type-safe with defaults

### 🛡️ Sandboxed Execution
- **Command Validation**: Allow/block lists, argument sanitization
- **Resource Limits**: CPU time, memory, output size, file descriptors
- **Working Directory Restriction**: Chroot-like path validation
- **Environment Filtering**: Allowlist for safe env vars
- **Privilege Dropping**: Unix `setrlimit`, user switching
- **Git Sandbox**: Safe `git clone/pull/commit/push` for config sync

## 📁 Project Structure

```
browser/
├── Cargo.toml                 # Workspace root
├── config.toml                # Default configuration
├── .gitignore
├── README.md
│
├── core/                      # Rust backend
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs             # Public API, AppState
│       ├── main.rs            # Tauri entry point
│       ├── config.rs          # Config loading/saving/watching
│       ├── engine.rs          # BrowserEngine trait + WRY/CEF impls
│       ├── privacy.rs         # TelemetryGuard, OutgoingInspector
│       ├── profile.rs         # ProfileManager, isolated storage
│       ├── commands.rs        # Tauri IPC commands
│       ├── sandbox.rs         # SandboxExecutor, GitSandbox
│       └── updater.rs         # Auto-updater with verification
│
├── ui/                        # Frontend (React + TypeScript + Vite)
│   ├── package.json
│   ├── tsconfig.json
│   ├── tsconfig.node.json
│   ├── vite.config.ts
│   ├── index.html
│   ├── public/
│   │   └── favicon.svg
│   ├── src/
│   │   ├── main.tsx           # React entry point
│   │   ├── App.tsx            # Main browser UI shell
│   │   ├── types/
│   │   │   └── browser.ts     # Shared TypeScript types
│   │   ├── styles/
│   │   │   └── browser.scss   # Complete SCSS design system
│   │   └── components/
│   │       ├── PrivacySettings.tsx  # Privacy UI with inspector
│   │       └── PrivacySettings.scss
│   └── src-tauri/
│       └── tauri.conf.json    # Tauri configuration
```

## 🚀 Getting Started

### Prerequisites
- **Rust** stable
- **Node.js** 22
- **System Dependencies**:
  - **Windows**: WebView2 Runtime (included in Windows 11, installable on 10)
  - **macOS**: Xcode Command Line Tools
  - **Linux**: `webkit2gtk-4.1`, `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`

### Development

```bash
# Run from the repository root
npm --prefix ui ci
npm --prefix ui run build
cargo run -p browser-app
```

### Building for Windows x64

```bash
npm --prefix ui run tauri -- build --no-bundle
```

Run `./installer/Package-Windows.ps1 -Force` in PowerShell after a successful build to collect the single installer (`AvelloSetup.exe`), ZIP package (`Avello_<version>_x64.zip`), and `SHA256SUMS.txt` in `dist/Avello-<version>/`. Use `-OutputDirectory` for another build of the same version.

To rebuild only the lightweight cloud installer ([`installer/AvelloSetup.exe`](installer/AvelloSetup.exe)) that checks Windows OS, local drivers, WebView2, and VC++ x64 dependencies before downloading the latest release from GitHub:

```powershell
./installer/Build-SetupExe.ps1
```

## 🔧 Configuration

### Config File Location
- **Windows** uses `%APPDATA%\avello\Avello\config\config.toml`. The default library is in `%APPDATA%\avello\Avello\data\profiles\default\avello.sqlite`.

### Environment Variable Overrides
```bash
# Enable telemetry
export BROWSER__PRIVACY__TELEMETRY_ENABLED=true

# Set theme
export BROWSER__THEME__MODE=dark

# Custom accent
export BROWSER__THEME__ACCENT_HEX="#ff6b6b"
```

### Key Configuration Sections

| Section | Keys |
|---------|------|
| `layout` | tab_position, show_bookmarks_bar, zen_mode, toolbar_items, sidebar_width, tab_bar_height, window_controls |
| `theme` | mode, accent_hex, border_radius_px, ui_scale, font_family, font_size_base, animations, reduced_motion |
| `profile` | active_profile, isolated_storage, profile_dir, auto_create |
| `privacy` | telemetry_enabled, crash_reports_enabled, block_third_party_cookies, block_trackers, block_fingerprinting, https_only, doh_enabled |
| `startup` | behavior, homepage, startup_tabs, devtools, maximized, fullscreen |
| `advanced` | hardware_acceleration, webrtc_enabled, default_zoom, javascript_enabled, wasm_enabled, proxy |

## 🎯 Privacy Model

### Data Collection
| Feature | Default | Opt-In Required | Data Sent |
|---------|---------|-----------------|-----------|
| Telemetry | ❌ Disabled | ✅ Yes | Anonymous usage stats |
| Crash Reports | ❌ Disabled | ✅ Yes | Crash dumps (minidump) |
| Update Checks | ✅ Enabled | ❌ No | GitHub release request |
| DoH | ❌ Disabled | ✅ Yes | DNS queries (encrypted) |

### Inspector Log
The **Outgoing Inspector** shows events recorded by the Rust privacy guard. Individual web page requests may be absent.

```json
{
  "id": "uuid",
  "timestamp": 1699999999999,
  "target": "https://updates.example.com/check",
  "purpose": "update_check",
  "method": "GET",
  "headers": [["User-Agent", "Browser/0.1.0"]],
  "body_size": 0,
  "status": "allowed",
  "reason": "Update check allowed"
}
```

Access via: Settings → Privacy → Request Inspector

### Audit Export
Export complete audit log as JSON:
```json
{
  "consent_status": { "enabled": false, "crash_reports_enabled": false, ... },
  "blocked_count": 42,
  "allowed_count": 15,
  "entries": [...],
  "exported_at": 1699999999999
}
```

## 🧪 Testing

```powershell
cargo test --workspace --lib
npm --prefix ui run lint
npm --prefix ui test
npm --prefix ui run build

# After a Windows release build
$check = Start-Process .\target\release\browser-app.exe -ArgumentList '--self-test' -WindowStyle Hidden -Wait -PassThru
if ($check.ExitCode -ne 0) { throw "Startup check failed ($($check.ExitCode))" }
```

The startup check uses a fresh temporary profile and hidden WebView2 window. It waits for the React shell, profile library and native commands to initialize.

## 📦 Distribution

### Platform Targets
Releases ship a single Windows x64 installer (`AvelloSetup.exe`) backed by the verified ZIP payload (`Avello_<version>_x64.zip`). For manual standalone extraction, keep `WebView2Loader.dll` alongside `Avello.exe`. Both installation methods share the same Windows user profile.

### Signing
Configure in `ui/src-tauri/tauri.conf.json`:
```json
{
  "bundle": {
    "windows": { "certificateThumbprint": "...", "digestAlgorithm": "sha256" },
    "macOS": { "signingIdentity": "Developer ID Application: ...", "providerShortName": "..." }
  }
}
```

## 🤝 Contributing

1. Fork the repository
2. Create feature branch: `git checkout -b feature/amazing-feature`
3. Commit changes: `git commit -m 'Add amazing feature'`
4. Push to branch: `git push origin feature/amazing-feature`
5. Open Pull Request

### Code Style
- **Rust** uses rustfmt and Clippy.
- **TypeScript** uses ESLint and Prettier.

## 📄 License

MIT OR Apache-2.0

## 🙏 Acknowledgments

- [Tauri](https://tauri.app/) - Secure, lightweight app framework
- [WRY](https://github.com/tauri-apps/wry) - Cross-platform WebView library
- [React](https://react.dev/) - UI library
- [Lucide](https://lucide.dev/) - Beautiful icons
- [DuckDuckGo](https://duckduckgo.com/) - Default search engine

---

**Built with ❤️ for privacy, performance, and customization.**
