# PROJECT RUSTIUM — Specification

## 1. Vision & Platforms
- **Name:** RUSTIUM — lightweight, high-performance, security-first desktop web browser in Rust.
- **Objectives:** Low RAM consumption, fast cold/warm startup, fast page navigation/rendering, minimal idle CPU, efficient multi-tab lifecycle, modern Chrome-inspired UI (no proprietary assets/branding), strong security/privacy, modular Cargo workspace.
- **Platforms:** Cross-platform targeting macOS (local development environment), Windows 10/11, and Linux.

## 2. Technology Stack
- **Core:** Rust stable, Cargo workspace, Tokio, Crossbeam, Serde, Tracing, SQLite.
- **Rendering Engine:** Evaluate Servo, CEF, and WRY/system WebView. Do NOT build HTML/CSS/JS from scratch. Keep the engine replaceable via a `BrowserEngine` abstraction trait.
- **Networking:** Hyper / engine-provided HTTP/2 & HTTP/3, strict TLS certificate validation, connection pooling, DNS caching.
- **UI:** Evaluate Iced, egui, and native/hybrid Rust GUI options.

## 3. Core Features (Modular)
- **Interface:** Multi-tab bar, address/search bar, back/forward/reload/stop, bookmarks, history, downloads, settings, context menus, keyboard shortcuts, dark/light themes, responsive layout.
- **Tab Management:** Independent tabs, lazy tab initialization, background tab throttling, automatic suspension of inactive tabs, memory-aware prioritization, session restore, configurable max active tabs.
- **Navigation:** Safe URL parsing/normalization, customizable search engines, HTTP/HTTPS, redirects, cookies, cache, downloads, permissions.
- **Privacy:** Private browsing mode, tracking protection architecture, third-party cookie controls, permission isolation, secure password storage, telemetry disabled by default.
- **Productivity:** Bookmark manager, history, download manager, find-in-page, recently closed tabs, session restoration.

## 4. Memory Optimization Subsystem
- Configurable memory manager with global memory budget, per-tab targets, active-tab priority, background suspension thresholds, cache limits/eviction, memory-pressure detection, and automatic recovery.
- Avoid unnecessary cloning (`Arc`/borrowing), minimize background threads, clean up resources post-navigation, monitor per-tab memory where engine metrics exist.

## 5. Security Architecture
- Process isolation, site isolation (where supported), sandboxing, origin separation, secure cookie/local storage, TLS verification, safe URL parsing, malicious download checks, permission boundaries, dependency auditing (`cargo audit`).

## 6. Target Workspace Layout (Grow Phase-by-Phase)
`crates/`: `browser-core`, `browser-engine`, `browser-network`, `browser-tabs`, `browser-memory`, `browser-cache`, `browser-storage`, `browser-security`, `browser-extensions`, `browser-ui`, plus `docs/`, `tests/`, `benches/`.

## 7. Phased Roadmap
1. **Phase 1 — Research & Feasibility:** Evaluate engines + UI frameworks on macOS/Windows/Linux, write Architecture Decision Record (`docs/ADR-001-engine-and-ui.md`), get user approval.
2. **Phase 2 — Foundation:** Minimal Cargo workspace, app entry point, browser UI shell, engine abstraction trait, render a real webpage.
3. **Phase 3 — Core Browsing:** Tabs, URL bar, navigation (back/forward/reload/stop), search integration.
4. **Phase 4 — Memory Optimization:** Lazy tabs, background suspension, cache limits, memory monitoring, cleanup.
5. **Phase 5 — Browser Functionality:** SQLite bookmarks, history, downloads, cookies, settings, session restore.
6. **Phase 6 — Security:** Isolation, sandboxing, permissions, secure storage, security tests.
7. **Phase 7 — Performance & Benchmarking:** Criterion benchmarks, profiling, identical-condition comparison against Chrome (RAM, CPU, startup, navigation, tab switch latency; engine overhead reported separately from webpage memory). Initial targets: <100 MB app overhead where feasible, <2s warm startup.
8. **Phase 8 — Production Readiness:** Packaging/installers, privacy-respecting crash reporting, CI/automated tests, docs.
