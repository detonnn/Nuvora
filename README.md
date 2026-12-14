# Nuvora

<p align="center">
  <img src="ui/logo.png" alt="Nuvora Browser Logo" width="160"/>
</p>

<h3 align="center">Explore Beyond.</h3>

<p align="center">
  A modern desktop browser built with Rust, React, TypeScript, Tailwind CSS, and Chromium WebView2.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Core-orange?logo=rust" alt="Rust"/>
  <img src="https://img.shields.io/badge/React-19-61DAFB?logo=react" alt="React"/>
  <img src="https://img.shields.io/badge/TypeScript-5.7-3178C6?logo=typescript" alt="TypeScript"/>
  <img src="https://img.shields.io/badge/Vite-6-646CFF?logo=vite" alt="Vite"/>
  <img src="https://img.shields.io/badge/Tailwind_CSS-4-06B6D4?logo=tailwindcss" alt="Tailwind CSS"/>
  <img src="https://img.shields.io/badge/Chromium-WebView2-4285F4?logo=googlechrome" alt="Chromium"/>
  <img src="https://img.shields.io/badge/Platform-Windows-0078D4?logo=windows" alt="Windows"/>
</p>

---

## About

**Nuvora** is an independent desktop web browser project focused on delivering a modern, fast, and privacy-focused browsing experience.

Powered by Rust and Chromium WebView2, Nuvora combines a native desktop application core with a modern React-based interface.

Designed around performance, simplicity, and user experience, Nuvora aims to make everyday browsing more intuitive, efficient, and enjoyable.

**Fast. Private. Seamless.**

## Download Nuvora

Prebuilt Windows 10 / 11 (64-bit / x64) releases are published on [**GitHub Releases**](https://github.com/detonnn/Nuvora/releases/latest).

### Option 1: Windows Installer (Recommended)

1. Download **`Nuvora-Setup-x64-v<version>.exe`** (or `Nuvora-Setup-x64.exe`) from [GitHub Releases](https://github.com/detonnn/Nuvora/releases/latest).
2. Run the installer and follow the setup wizard:
   - Installs Nuvora to `C:\Program Files\Nuvora` (or per-user AppData when run with `/CURRENTUSER`).
   - Creates a **Start Menu** shortcut and an optional **Desktop** shortcut.
   - Registers uninstaller support in Windows **Installed Apps / Programs & Features**.
   - Automatically checks for the **Microsoft Edge WebView2 Runtime** and offers to download Microsoft's official Evergreen Bootstrapper if missing.
   - Preserves your bookmarks, browsing history, settings, and profile data (`%LOCALAPPDATA%\Nuvora`) across upgrades and uninstallation.

> **Note on Windows SmartScreen:** Release binaries are currently unsigned (no commercial Authenticode certificate is configured). If Windows SmartScreen displays an *"Windows protected your PC"* prompt, click **More info** → **Run anyway** after verifying the file's SHA-256 checksum against `SHA256SUMS.txt`.

### Option 2: Portable ZIP

1. Download **`Nuvora-Portable-x64-v<version>.zip`** (or `Nuvora-Portable-x64.zip`) from [GitHub Releases](https://github.com/detonnn/Nuvora/releases/latest).
2. Extract the entire archive to a normal Windows folder (for example, `C:\Apps\Nuvora`).
3. Double-click **`Nuvora.exe`** to launch Nuvora (or run `Check-WebView2.cmd` to verify WebView2 availability first).
   - Persistent browser data is stored in `%LOCALAPPDATA%\Nuvora` by default (or a custom directory via the `NUVORA_DATA_DIR` environment variable).

### Prerequisites (WebView2 Runtime)

- **Operating System:** Windows 10 or Windows 11 (x64)
- **Runtime:** [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
  - Pre-installed by default on Windows 11 and up-to-date Windows 10 systems.
  - Both the installer and `Nuvora.exe` automatically check whether WebView2 Runtime is installed and guide you to Microsoft's official Evergreen distribution if needed.

### Verifying Checksums

Each release includes a `SHA256SUMS.txt` file. You can verify your download in PowerShell:

```powershell
Get-FileHash .\Nuvora-Setup-x64-v1.0.0.exe -Algorithm SHA256
```

## Features

### Browsing Experience
- Multi-tab browsing.
- Horizontal and vertical tab layouts.
- Native Chromium navigation.
- Multiple search engine support.
- Smart address bar and omnibox.
- Automatic new-tab handling for popups and external links.
- Recently closed tab restoration.
- Global keyboard shortcuts.
- Browser zoom controls (25%–300%).

### Privacy & Security
- Built-in advertisement and tracker blocking.
- Real-time network request filtering.
- URL tracking parameter sanitization.
- Automatic HTTPS upgrade.
- Private / InPrivate browsing.
- Cosmetic filtering through CSS injection.
- Configurable privacy controls.

### Personalization
- Customizable New Tab Page.
- Built-in wallpaper collection.
- Custom wallpaper uploads.
- Custom website shortcuts.
- Bookmarks bar.
- Browser history management.
- Real-time settings interface.
- Minimal dark interface.

### Desktop Experience
- Custom frameless Windows title bar.
- Integrated minimize, maximize, restore, and close controls.
- Draggable title bar.
- Double-click maximize and restore.
- Independent Chromium WebView2 instance per browser tab.
- Native Windows window management.

## Technology Stack

| Technology | Purpose |
|---|---|
| Rust | Application core and backend |
| React 19 | Frontend UI |
| TypeScript 5.7 | Frontend logic and type safety |
| Vite 6 | Frontend tooling and bundling |
| Tailwind CSS 4 | UI styling |
| Chromium WebView2 | Website rendering engine |
| Tao | Native window management |
| SQLite / rusqlite | Local data storage |
| adblock-rust | Advertisement and tracker filtering |

## Architecture

Nuvora separates its browser interface from its website rendering engine.

```text
Nuvora
│
├── Rust Backend
│   ├── Browser Core
│   ├── Window Management
│   ├── Tab Lifecycle
│   ├── Omnibox
│   ├── Privacy Engine
│   ├── Adblock Engine
│   ├── SQLite Storage
│   └── Typed IPC
│
├── React + TypeScript
│   ├── Browser Window
│   ├── Title Bar
│   ├── Window Controls
│   ├── Tab Bar
│   ├── Navigation Bar
│   ├── Address Bar
│   ├── Bookmarks
│   ├── New Tab Page
│   └── Settings
│
├── Tailwind CSS
│   └── Design System
│
└── Chromium WebView2
    └── Independent WebView per Tab
```

### Rendering Architecture

- React renders the browser interface.
- Rust manages application logic and native window operations.
- Typed IPC connects the frontend and backend.

## Building for Developers

### Build Prerequisites

- **Rust** (stable toolchain, `x86_64-pc-windows-msvc`) — [rustup.rs](https://rustup.rs/)
- **Visual Studio 2022 Build Tools** (Desktop development with C++ + Windows 10/11 SDK including `rc.exe`)
- **Node.js** 20+ and **npm**
- **Inno Setup 6** (required only for building `Nuvora-Setup-x64.exe`) — `winget install --id JRSoftware.InnoSetup`

### Development & Testing

```powershell
# 1. Install frontend dependencies & run TypeScript + Vite production check
cd frontend
npm ci
npx tsc -b
npm run build
cd ..

# 2. Run Rust unit tests
cargo test

# 3. Run Nuvora in development mode
cargo run
```

### Production Release Build & Packaging

To build `target\release\Nuvora.exe` directly (`build.rs` automatically builds the React frontend and embeds the Windows icon and `VERSIONINFO` metadata):

```powershell
cargo build --release
```

To build the complete Windows distribution (`Nuvora.exe`, `Nuvora-Setup-x64.exe`, `Nuvora-Portable-x64.zip`, versioned release assets, and `SHA256SUMS.txt` in `dist\`):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\package-windows.ps1
```

### Publishing a GitHub Release

Pushing a semantic version tag triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which runs TypeScript validation, Rust tests, release compilation, Inno Setup packaging, Portable ZIP creation, and SHA-256 checksum generation before publishing the GitHub Release:

```bash
git tag v1.0.0
git push origin v1.0.0
```

## License

Released under the [MIT License](LICENSE).
