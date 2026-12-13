# Nuvora

<p align="center">
  <strong>A Modern Browser. A Better Way to Explore.</strong>
</p>

<p align="center">
  A modern desktop browser built with Rust, designed for speed, privacy, simplicity, and a clean browsing experience.
</p>

---

## About Nuvora

**Nuvora** is an independent desktop browser project focused on creating a modern, lightweight, and intuitive browsing experience.

Built with Rust at its core, Nuvora aims to combine performance, privacy, and a minimal user interface into one seamless browser.

Our goal is to create a browser that feels simple to use while providing the flexibility and control expected from a modern desktop application.

## Vision

Nuvora aims to deliver:

- **Performance** — Efficient resource management and responsive interactions.
- **Privacy** — Privacy-focused browsing features and safer navigation.
- **Simplicity** — A clean and minimal interface without unnecessary distractions.
- **Modern Design** — A polished desktop browsing experience.
- **Extensibility** — A scalable architecture for future features.

## Technology Stack

The planned technology stack includes:

| Technology | Purpose |
|---|---|
| Rust | Application core and backend |
| React | Frontend UI |
| TypeScript | Frontend logic and type safety |
| Tailwind CSS | UI styling |
| Chromium / CEF | Planned web rendering engine |

*The technology stack is evolving as the project develops. Not all planned technologies have been integrated yet.*

## Project Structure

Current project organization:

```text
nuvora/
├── src/
│   ├── browser/
│   │   ├── mod.rs
│   │   ├── omnibox.rs
│   │   └── tabs.rs
│   ├── privacy/
│   │   ├── mod.rs
│   │   └── sanitizer.rs
│   ├── storage/
│   │   └── mod.rs
│   └── main.rs
│
├── ui/
│   ├── chrome.html
│   ├── menu.html
│   ├── newtab.html
│   ├── settings.html
│   ├── logo.png
│   └── wallpapers/
│
├── build.rs
├── Cargo.toml
├──
