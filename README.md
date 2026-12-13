# Nuvora

<p align="center">
  <img src="ui/logo.png" alt="Nuvora Browser Logo" width="170"/>
</p>

<h3 align="center">Explore Beyond.</h3>

<p align="center">
  A modern desktop browser built with Rust, React, TypeScript, and Chromium WebView2.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-Core-orange?logo=rust" alt="Rust"/>
  <img src="https://img.shields.io/badge/React-19-61DAFB?logo=react" alt="React"/>
  <img src="https://img.shields.io/badge/TypeScript-5.7-3178C6?logo=typescript" alt="TypeScript"/>
  <img src="https://img.shields.io/badge/Tailwind%20CSS-4-06B6D4?logo=tailwindcss" alt="Tailwind"/>
  <img src="https://img.shields.io/badge/Chromium-WebView2-4285F4?logo=googlechrome" alt="Chromium"/>
</p>

---

## About Nuvora

**Nuvora** is an independent desktop web browser designed to deliver a modern, fast, and privacy-focused browsing experience.

Powered by Rust and Chromium WebView2, Nuvora combines a native desktop application core with a modern React-based interface.

Built with performance, simplicity, and user experience in mind, Nuvora aims to make everyday browsing more intuitive and efficient.

**Fast. Private. Seamless.**

## Features

### Browsing Experience
- Multi-tab browsing.
- Horizontal and vertical tab layouts.
- Custom frameless window and title bar.
- Native Chromium navigation controls.
- Multiple search engine support.
- Omnibox URL and search handling.
- Popup and `target="_blank"` links open in new Nuvora tabs.
- Reopen recently closed tabs.
- Keyboard shortcuts.
- Browser zoom controls (25%–300%).

### Privacy & Security
- Built-in ad and tracker blocking.
- URL tracking parameter sanitization.
- Automatic HTTPS upgrade.
- Private / InPrivate browsing mode.
- Cosmetic filtering through CSS injection.
- Real-time request filtering.
- Configurable privacy settings.

### Personalization
- Customizable New Tab Page.
- Built-in wallpaper collection.
- Custom wallpaper uploads.
- Custom shortcuts.
- Bookmarks bar.
- Browser history management.
- Real-time settings interface.
- Dark browser interface.

### Desktop Integration
- Custom minimize, maximize, restore, and close controls.
- Draggable title bar.
- Double-click maximize and restore.
- Native Windows window management.
- Independent Chromium WebView2 instance for each browser tab.

## Technology Stack

| Technology | Purpose |
|---|---|
| Rust | Application core and backend |
| React 19 | Frontend component architecture |
| TypeScript 5.7 | Type-safe frontend development |
| Vite 6 | Frontend development and bundling |
| Tailwind CSS 4 | UI styling |
| Chromium WebView2 | Web rendering engine |
| Tao | Native window management |
| SQLite / rusqlite | Local data storage |
| adblock-rust | Advertisement and tracker filtering |

## Architecture

Nuvora separates its browser interface from its website rendering engine.

```text
NUVORA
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
- Chromium WebView2 renders external websites independently from the browser UI.

This separation allows Nuvora to maintain a modular interface while
