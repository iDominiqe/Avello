# Avello — Spatial Glass Desktop Browser

**Avello** is a minimalist, Apple Vision Pro-inspired desktop web browser built with **Rust** (`browser-core` + Tauri 2) and **React + TypeScript + SCSS**, featuring Frosted/Clear/Blur liquid glass materials, a floating pill navigation dock, Chrome-style adaptive tabs, built-in ad blocking, Font Awesome 6 Free icons, tuned Chromium/WebView2 performance profiles, and a strict zero-telemetry-by-default privacy architecture.

## 🏗️ Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                      Browser App                            │
├─────────────────────────────────────────────────────────────┤
│  Frontend (React + TypeScript + SCSS)                       │
│  ├── UI Shell (tabs, toolbar, sidebar, settings)            │
│  ├── Theme Engine (CSS variables, 120 FPS transitions)      │
│  ├── Privacy Settings (consent, inspector log viewer)       │
│  └── Tauri IPC (invoke, listen)                             │
├─────────────────────────────────────────────────────────────┤
│  Backend (Rust + Tauri)                                     │
│  ├── Config Manager (TOML, live reload, import/export)      │
│  ├── Engine Abstraction (BrowserEngine trait)               │
│  │   ├── WRY Engine (WebView2/WKWebView/WebKitGTK)          │
│  │   └── CEF Engine (Chromium Embedded - feature-gated)     │
│  ├── Profile Manager (isolated storage, incognito)          │
│  ├── Privacy Guard (TelemetryGuard, OutgoingInspector)      │
│  ├── Sandbox Executor (secure process execution)            │
│  └── Auto-Updater (signature verification)                  │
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
- **Outgoing Inspector**: Ring buffer logging all network/diagnostic attempts with:
  - Timestamp, target URL, purpose, method, headers (sanitized), body size
  - Status: Allowed | Blocked | Redacted | Failed
  - Block/allow reason
- **Live Inspector UI**: Filter by status/purpose, search, export audit log (JSON)
- **Zero Background Connections**: No pings, no analytics, no tracking endpoints

### 🏗️ Engine Abstraction
- **BrowserEngine Trait**: Clean interface for rendering backends
- **WRY Engine** (Default): System-native WebViews via Tauri
  - Windows: WebView2 (Chromium-based)
  - macOS: WKWebView (WebKit)
  - Linux: WebKitGTK
- **CEF Engine** (Optional): Full Chromium Embedded Framework
  - Feature-gated: `cargo build --features cef`
  - Extensions, PWA, DevTools Protocol, Offscreen rendering
- **Profile Isolation**: Separate storage per profile (cookies, cache, localStorage, IndexedDB)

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
- **Rust**: 1.75+ (`rustup default stable`)
- **Node.js**: 20+ (`nvm use 20`)
- **System Dependencies**:
  - **Windows**: WebView2 Runtime (included in Windows 11, installable on 10)
  - **macOS**: Xcode Command Line Tools
  - **Linux**: `webkit2gtk-4.1`, `libssl-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`

### Development

```bash
# Clone and enter directory
cd browser

# Install frontend dependencies
cd ui && npm install && cd ..

# Run development server (hot reload for both Rust and React)
cd ui && npm run tauri dev

# Or run separately:
# Terminal 1: cd ui && npm run dev
# Terminal 2: cargo run --manifest-path core/Cargo.toml
```

### Building

```bash
# Debug build
cd ui && npm run tauri build

# Release build with optimizations
cd ui && npm run tauri build -- --release

# With CEF engine (requires CEF binaries)
cargo build --manifest-path core/Cargo.toml --release --features cef
cd ui && npm run tauri build -- --release
```

## 🔧 Configuration

### Config File Location
- **Linux**: `~/.config/browser/config.toml`
- **macOS**: `~/Library/Application Support/browser/config.toml`
- **Windows**: `%APPDATA%\browser\config.toml`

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
| Update Checks | ✅ Enabled | ❌ No | Version number only |
| Safe Browsing | ✅ Enabled | ❌ No | Hash prefixes (local) |
| DoH | ❌ Disabled | ✅ Yes | DNS queries (encrypted) |

### Inspector Log
The **Outgoing Inspector** captures every network request initiated by the browser for diagnostics:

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

```bash
# Rust tests
cargo test --workspace

# Frontend tests
cd ui && npm run test

# E2E tests (requires built app)
cd ui && npm run test:e2e
```

## 📦 Distribution

### Platform Targets
- **Windows**: `.msi` installer, portable `.exe`
- **macOS**: `.dmg` (universal binary), `.app` bundle
- **Linux**: `.AppImage`, `.deb`, `.rpm`, `.tar.gz`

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
- **Rust**: `rustfmt` + `clippy` (enforced in CI)
- **TypeScript**: ESLint + Prettier (run `npm run format` in `ui/`)
- **SCSS**: Stylelint with SCSS config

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