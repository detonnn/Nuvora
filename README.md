# Nuvora

<p align="center">
  <img src="assets/logo-picker-loop-v2.webp" width="320" alt="Nuvora Logo" />
</p>

<h3 align="center">Explore Beyond.</h3>

<p align="center">
  A modern desktop and Android browser built with Rust, React, TypeScript, Tailwind CSS, Chromium WebView2, and Android System WebView.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Core-orange?logo=rust" alt="Rust"/>
  <img src="https://img.shields.io/badge/React-19-61DAFB?logo=react" alt="React"/>
  <img src="https://img.shields.io/badge/TypeScript-5.7-3178C6?logo=typescript" alt="TypeScript"/>
  <img src="https://img.shields.io/badge/Vite-6-646CFF?logo=vite" alt="Vite"/>
  <img src="https://img.shields.io/badge/Tailwind_CSS-4-06B6D4?logo=tailwindcss" alt="Tailwind CSS"/>
  <img src="https://img.shields.io/badge/Chromium-WebView2-4285F4?logo=googlechrome" alt="Chromium"/>
  <img src="https://img.shields.io/badge/Platform-Windows-0078D4?logo=windows" alt="Windows"/>
  <img src="https://img.shields.io/badge/Platform-Android_8.0+-3DDC84?logo=android&logoColor=white" alt="Android"/>
</p>

---

## About

**Nuvora** is an independent desktop and Android web browser project focused on delivering a modern, fast, and privacy-focused browsing experience.

Powered by Rust and Chromium WebView2 on Windows and Kotlin with Android System WebView on Android, Nuvora combines a native application core with a shared modern React-based interface.

Designed around performance, simplicity, and user experience, Nuvora aims to make everyday browsing more intuitive, efficient, and enjoyable.

**Fast. Private. Seamless.**

## Download Nuvora

**➡️ Download the latest release:** https://github.com/detonnn/Nuvora/releases

Each release includes platform binaries and a `SHA256SUMS.txt` checksum file.

### Windows (Windows 10 / 11, x64)

- **Installer (Recommended):** `Nuvora-Setup-x64-v<version>.exe`
- **Portable ZIP:** `Nuvora-Portable-x64-v<version>.zip`

#### Option 1: Windows Installer (Recommended)

1. Download **`Nuvora-Setup-x64-v<version>.exe`** from [GitHub Releases](https://github.com/detonnn/Nuvora/releases/latest).
2. Run the installer and follow the setup wizard:
   - Installs Nuvora to `C:\Program Files\Nuvora` (or per-user AppData when run with `/CURRENTUSER`).
   - Creates a **Start Menu** shortcut and an optional **Desktop** shortcut.
   - Registers uninstaller support in Windows **Installed Apps / Programs & Features**.
   - Automatically checks for the **Microsoft Edge WebView2 Runtime** and offers to download Microsoft's official Evergreen Bootstrapper if missing.
   - Preserves your bookmarks, browsing history, settings, and profile data (`%LOCALAPPDATA%\Nuvora`) across upgrades and uninstallation.

> **Note on Windows SmartScreen:** Release binaries are currently unsigned (no commercial Authenticode certificate is configured). If Windows SmartScreen displays an *"Windows protected your PC"* prompt, click **More info** → **Run anyway** after verifying the file's SHA-256 checksum against `SHA256SUMS.txt`.

#### Option 2: Portable ZIP

1. Download **`Nuvora-Portable-x64-v<version>.zip`** from [GitHub Releases](https://github.com/detonnn/Nuvora/releases/latest).
2. Extract the entire archive to a normal Windows folder (for example, `C:\Apps\Nuvora`).
3. Double-click **`Nuvora.exe`** to launch Nuvora (or run `Check-WebView2.cmd` to verify WebView2 availability first).
   - Persistent browser data is stored in `%LOCALAPPDATA%\Nuvora` by default (or a custom directory via the `NUVORA_DATA_DIR` environment variable).

#### Windows prerequisites (WebView2 Runtime)

- **Operating System:** Windows 10 or Windows 11 (x64)
- **Runtime:** [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/)
  - Pre-installed by default on Windows 11 and up-to-date Windows 10 systems.
  - Both the installer and `Nuvora.exe` automatically check whether WebView2 Runtime is installed and guide you to Microsoft's official Evergreen distribution if needed.

### Android (Android 8.0+ / API 26+)

- **Download APK:** [`Nuvora-Android-v<version>.apk`](https://github.com/detonnn/Nuvora/releases/latest) from [GitHub Releases](https://github.com/detonnn/Nuvora/releases)
- **Minimum supported Android version:** Android 8.0 Oreo (API 26)

#### Install on your Android phone (no PC / no Android Studio)

1. Open the [Nuvora Releases page](https://github.com/detonnn/Nuvora/releases) on your Android phone.
2. Download **`Nuvora-Android-v<version>.apk`** from the latest release assets.
3. Open the downloaded APK.
4. If Android asks, allow installation from your browser or file manager (**Install unknown apps**).
5. Complete installation and launch **Nuvora**.

> Android may show a warning for apps installed outside Google Play. This is normal for sideloaded APKs. Verify the APK's SHA-256 checksum against `SHA256SUMS.txt` on the same release before installing.

### Verifying checksums

Each release includes a `SHA256SUMS.txt` file. You can verify your download:

```powershell
# Windows (PowerShell) — replace <version> with the release version (e.g. 1.2.2)
Get-FileHash .\Nuvora-Setup-x64-v<version>.exe -Algorithm SHA256
Get-FileHash .\Nuvora-Android-v<version>.apk -Algorithm SHA256
```

```bash
# Android/Termux/Linux
sha256sum Nuvora-Android-v<version>.apk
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
| adblock-rust | Advertisement and tracker filtering (desktop) |
| Kotlin + Android System WebView | Mobile core, rendering engine, and Android filter engine |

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

Pushing a semantic version tag triggers [`.github/workflows/release.yml`](.github/workflows/release.yml), which runs TypeScript validation, Rust tests, release compilation, Inno Setup packaging, Portable ZIP creation, and SHA-256 checksum generation before publishing the GitHub Release. The same tag also triggers [`.github/workflows/android.yml`](.github/workflows/android.yml), which builds and publishes the production-signed Android APK (and fails if the Android signing secrets are missing):

```bash
# Use the next unreleased semantic version (do NOT reuse v1.0.0 / v1.0.1 / v1.1.0 / v1.2.0)
git tag v1.2.2
git push origin v1.2.2
```

---

## Nuvora Mobile (Android)

**Nuvora Mobile** extends the Nuvora browser ecosystem to Android (`com.nuvora.browser`) with an adaptive mobile interface built on the shared React 19 + TypeScript + Tailwind CSS 4 frontend and a native Kotlin + Android System WebView engine.

### Platform Specifications

- **Application ID:** `com.nuvora.browser`
- **Minimum Android Version:** Android 8.0 Oreo (`minSdk = 26`)
- **Target / Compile SDK:** Android 15 (`targetSdk = 35`, `compileSdk = 35`)
- **Version Synchronization:** `versionName` and `versionCode` (`major * 10000 + minor * 100 + patch`, e.g., `1.2.2` → `10202`) are read automatically from [`Cargo.toml`](Cargo.toml).

### Mobile Architecture

```text
Nuvora Mobile (android/)
│
├── Kotlin Native Engine (com.nuvora.browser)
│   ├── MainActivity           — Edge-to-edge WindowInsets, IME handling, RoleManager, Back navigation
│   ├── BrowserEngineController — Multi-tab Android System WebView lifecycle, SSL enforcement, HTML5 fullscreen video
│   ├── NuvoraJsBridge         — Token-authenticated, origin-restricted JSON RPC bridge (UI WebView only)
│   ├── UrlPolicy              — Omnibox URL/search resolver, tracking parameter sanitizer, HTTPS upgrade, intent guard
│   ├── AdblockEngine          — Network & cosmetic filter engine with exception, resource-type, third-party & domain scoping
│   ├── FilterListStore        — Bundled filter loading plus validated, sanitized on-device cache
│   ├── FilterListUpdater      — HTTPS-only 7-day background filter refresh with bundled/last-good fallback
│   ├── SuggestionEngine       — Quick Actions, Popular Sites, Bookmarks, History & live search autocomplete
│   ├── DownloadController     — Validated Android DownloadManager integration & live status queries
│   └── NuvoraDatabase         — Persistent SQLite storage (bookmarks, history, settings, sessions, downloads)
│
└── Shared React 19 + TypeScript UI (frontend/)
    ├── Platform Abstraction   — Explicit desktop vs android runtime detection (src/platform/)
    ├── MobileBrowserShell     — Adaptive mobile layout, one-handed bottom bar, card tab switcher, omnibox & menu sheets
    ├── MobileOnboarding       — First-run Nuvora Mobile welcome, privacy overview & Default Browser role guidance
    └── Shared Surfaces        — Adaptive NewTabPage & SettingsPanel (Bookmarks Add/Edit/Delete, History Search, Privacy, Downloads)
```

### Android Build Prerequisites

- **JDK 17** (Eclipse Temurin / OpenJDK 17 recommended)
- **Android SDK** (`platforms;android-35`, `build-tools;35.0.0`, `platform-tools`) with `ANDROID_HOME` set (or `sdk.dir` in `android/local.properties`)
- **Node.js** 20+ and **npm**

### Building the Android APK Locally

1. **Build the shared React frontend:**

```powershell
cd frontend
npm ci
npx tsc -b
npm run build
cd ..
```

2. **Run Kotlin unit tests, Android Lint, and assemble the Debug & Release APKs** (`preBuild` automatically syncs `frontend/dist`, `ui/logo.png`, `ui/wallpapers`, and `src/adblock/default_filters.txt` into Android assets):

```bash
# macOS / Linux
cd android
./gradlew :app:testDebugUnitTest
./gradlew :app:lint
./gradlew :app:assembleDebug
./gradlew :app:assembleRelease
```

```powershell
# Windows PowerShell
cd android
.\gradlew.bat :app:testDebugUnitTest
.\gradlew.bat :app:lint
.\gradlew.bat :app:assembleDebug
.\gradlew.bat :app:assembleRelease
```

### Production Signing Instructions

Private signing keys and passwords must **never** be committed to the repository (`*.jks` and `*.keystore` are git-ignored).

1. **Generate an upload/release keystore outside the repository** (one-time setup):

```bash
keytool -genkeypair -v \
  -keystore ~/nuvora-release.jks \
  -keyalg RSA -keysize 2048 -validity 10000 \
  -alias nuvora-release
```

2. **Build a production-signed Release APK locally** by supplying environment variables:

```bash
export NUVORA_KEYSTORE_PATH="$HOME/nuvora-release.jks"
export NUVORA_KEYSTORE_PASSWORD="<your-keystore-password>"
export NUVORA_KEY_ALIAS="nuvora-release"
export NUVORA_KEY_PASSWORD="<your-key-password>"

cd android
./gradlew :app:assembleRelease
```

```powershell
# Windows PowerShell
$env:NUVORA_KEYSTORE_PATH = "$HOME\nuvora-release.jks"
$env:NUVORA_KEYSTORE_PASSWORD = "<your-keystore-password>"
$env:NUVORA_KEY_ALIAS = "nuvora-release"
$env:NUVORA_KEY_PASSWORD = "<your-key-password>"

cd android
.\gradlew.bat :app:assembleRelease
```

> Without all four signing variables above set, local `:app:assembleRelease` falls back to the debug keystore (`PRODUCTION_SIGNED=false`) for local testing only; never distribute that APK. Tag releases in CI set `NUVORA_REQUIRE_PRODUCTION_SIGNING=1` and fail instead of falling back.

3. **GitHub Actions CI Signing (required for public release tags):** Configure these encrypted repository secrets (Settings → Secrets and variables → Actions) for [`.github/workflows/android.yml`](.github/workflows/android.yml):
   - `NUVORA_KEYSTORE_BASE64` — your release `.jks`/`.keystore` file, base64-encoded (PowerShell: `[Convert]::ToBase64String([IO.File]::ReadAllBytes('nuvora-release.jks'))`; Linux/macOS: `base64 -w0 nuvora-release.jks`).
   - `NUVORA_KEYSTORE_PASSWORD` — keystore password.
   - `NUVORA_KEY_ALIAS` — key alias (e.g. `nuvora-release`).
   - `NUVORA_KEY_PASSWORD` — key password.

   On a `v*` release tag the workflow **fails** if any signing secret is missing, decodes the keystore only inside the runner temp dir, verifies the APK signature with `apksigner`, and refuses a debug-signed APK. On non-tag builds (branch/PR) it builds a debug APK artifact only (no production signing).

### APK Output Locations

- **Debug APK:** `android/app/build/outputs/apk/debug/app-debug.apk`
- **Release APK:** `android/app/build/outputs/apk/release/app-release.apk`

### Installing the Debug APK & Device QA Checklist

Using **ADB** with USB Debugging enabled on an Android 8.0+ phone:

```bash
adb install -r android/app/build/outputs/apk/debug/app-debug.apk
```

Or copy `app-debug.apk` directly to your Android device, tap it in your Files app, and allow installation when prompted.

Before publishing a public Android release, complete the full manual hardware verification protocol in [**`android/DEVICE_QA_CHECKLIST.md`**](android/DEVICE_QA_CHECKLIST.md) (covering Android 8–15, compact & large screens, keyboard/IME focus, multi-tab hibernation, private tabs, SSL/intent security, downloads, fullscreen HTML5 video, rotation, low-memory resilience, and background filter-list refresh/offline-failure handling).

### Known Mobile Limitations & Privacy Notes

- **Strictly Local Device Storage (`allowBackup="false"`, `dataExtractionRules`, `fullBackupContent="false"`):** Android cloud Auto Backup and Android 12+ device-to-device transfer are disabled so `nuvora_mobile.db` (bookmarks, browsing history, settings, downloads), the downloaded filter cache, and WebView site storage are never uploaded automatically to third-party cloud backups.
- **Private Browsing & Cookie Storage:** Private tabs never write visited URLs to Nuvora's SQLite history, persisted session state, or `onSaveInstanceState` bundles across cold process death; they disable WebView disk cache and remote search autocomplete queries, block third-party cookies by default, and clear session cookies when all private tabs close. Because Android System WebView shares a single process-wide `CookieManager` instance across `WebView` instances on older Android releases, persistent first-party cookies set during a session can remain until **Settings → Shields & Privacy → Clear all data** is executed.
- **Adblock Scope on Android WebView:** `AdblockEngine` intercepts sub-resource requests (`shouldInterceptRequest`) against Nuvora's bundled filter list merged with an optional, validated on-device cache, and injects cosmetic CSS rules from the bundled list and domain-scoped rules from the cache, without requiring custom VPN/root hooks. `FilterListUpdater` refreshes the cache from HTTPS-only sources at most once every 7 days (responses are capped per source and in the cache; remote lists are sanitized to domain-anchored network rules, exception rules, and domain-scoped cosmetic rules), and any offline, network, or validation failure keeps the bundled list and last good cache. Unsupported filter options are skipped rather than approximated, generic cosmetic rules from remote lists are ignored, and advanced procedural JS scriptlets plus desktop WebView2 frame-cancellation hooks remain desktop-specific.
- **Downloads:** Direct HTTP/HTTPS downloads are handled via Android `DownloadManager` and saved to the device's public `Downloads` folder; `blob:` and `data:` URLs generated purely in-memory by client-side web apps display an explicit unsupported notice rather than failing silently.
- **Low-Memory Tab Hibernation:** To prevent renderer OOM crashes on 2 GB–3 GB Android devices, Nuvora keeps at most 5 live `WebView` instances active in RAM simultaneously (evicting older background tabs on an LRU basis or when Android dispatches `onTrimMemory`, and recovering cleanly via `onRenderProcessGone`). Hibernated background tabs reload seamlessly when re-selected.

## License

Released under the [MIT License](LICENSE).
