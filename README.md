# Nuvora

<p align="center">
  <img src="ui/logo.png" alt="Nuvora Browser Logo" width="180"/>
</p>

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

| Technology | Purpose |
|---|---|
| Rust | Application core and backend |
| React | Frontend UI |
| TypeScript | Frontend logic and type safety |
| Tailwind CSS | UI styling |
| Chromium / CEF | Planned web rendering engine |

*The technology stack is evolving as the project develops. Not all planned technologies have been integrated yet.*

## Project Structure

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
├── Cargo.lock
└── .gitignore
```

## Development

### Prerequisites

- Rust
- Cargo
- Git
- Node.js and npm (for the planned React/Vite frontend)

### Clone the Repository

```bash
git clone https://github.com/YOUR_USERNAME/nuvora.git
cd nuvora
```

### Run the Application

```bash
cargo run
```

### Run Tests

```bash
cargo test
```

*Frontend development commands will be documented when the React and Vite integration is implemented.*

## Roadmap

- [x] Initial Rust project structure
- [x] Browser module foundation
- [x] Omnibox implementation foundation
- [x] Tab management foundation
- [x] Privacy module foundation
- [x] Initial browser UI
- [ ] Modern React + TypeScript frontend
- [ ] Tailwind CSS integration
- [ ] Custom browser title bar
- [ ] Improved tab management
- [ ] Chromium-based rendering integration
- [ ] Enhanced privacy controls
- [ ] Performance optimization
- [ ] Production-ready desktop release

## Contributing

Nuvora is an evolving project. Suggestions, bug reports, and contributions are welcome.

If you have ideas to improve Nuvora, feel free to open an issue or submit a pull request.

## Project Status

**Early Development**

Nuvora is actively being developed. Features, architecture, and implementation details may change as the project evolves.

## License

License information will be added once the project's licensing terms are established.

---

<p align="center">
  <img src="ui/logo.png" alt="Nuvora" width="48"/>
  <br/>
  <strong>Nuvora — Explore Beyond.</strong>
</p>
