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
