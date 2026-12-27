# Project Rustium — Engineering Rules

- **Dev Environment:** macOS (`x86_64-apple-darwin`), Rust stable (`1.101.0`). Everything must compile and run locally on macOS while remaining cross-platform for Windows 10/11 and Linux.
- **No Stubs / No Fake Features:** Never claim a feature works until it compiles and passes tests. Do not leave placeholder `todo!()` implementations disguised as complete modules.
- **Idiomatic & Safe Rust:** Avoid `.unwrap()` / `.expect()` in production paths (use `thiserror`/`anyhow` and proper `Result` handling). Document every `unsafe` block.
- **Engine Abstraction:** Keep the browser rendering engine behind a clean `BrowserEngine` trait so backends remain replaceable.
- **Milestone Verification:** Run `cargo check`, `cargo clippy`, and `cargo test` after every milestone and fix warnings/errors before moving forward.
- **Evidence-Based Performance:** Never claim Rustium is faster or uses less RAM than Chrome without reproducible benchmark runs and raw numbers.
- **Security First:** Never implement custom cryptography. Never sacrifice security, origin isolation, or correctness just to lower RAM.
