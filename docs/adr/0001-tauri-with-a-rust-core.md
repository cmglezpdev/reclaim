# 0001. Tauri v2 with a Rust core, not Electron

## Status

Accepted. Decided in the first commit (`fcede69`, CMG-123) and built on in PR #1.

## Context

Reclaim shows what fills a Mac's disk and cleans it safely. The hard part is the engine, not the window. The engine walks millions of files, calls macOS file system APIs, and runs other programs such as `git` and `lsof`. Later it needs the APFS private size of a file and FSEvents to refresh a saved scan.

The app frees disk space, so its own size matters too.

## Decision

Build the app with Tauri v2. The engine is a Rust library, `reclaim-core` in `crates/core`, with no UI code. The Tauri app in `src-tauri` is a thin layer of commands over it. The UI is React, TypeScript and Tailwind in `src/`.

## How it works

- `Cargo.toml` at the repo root is a workspace with `members = ["crates/*", "src-tauri"]` and edition 2024. The release profile sets `lto = true`, `codegen-units = 1`, `panic = "abort"` and `strip = true` to keep the binary small.
- `src-tauri/Cargo.toml` builds the `reclaim` package with the library name `reclaim_lib`. It depends on `reclaim-core` by path.
- The engine runs without the app. `crates/core/examples/scan.rs`, `plan.rs` and `discover.rs` drive it from the terminal, for example `cargo run --release -p reclaim-core --example scan`. A CLI can reuse the same crate later.

## Alternatives considered

- **Electron.** All the code would be TypeScript, and the same Chromium would render on every system. But a fast walk of the disk in Node needs a native module in C++ or Rust (napi-rs) anyway, and so do the macOS APIs. Rust would not go away. It would only sit behind a bridge. Electron also ships its own Chromium. The architecture proposal estimated about 150 MB for an Electron app and about 10 MB for a Tauri app. Nobody measured those numbers for Reclaim.
- **All logic in TypeScript through Tauri's plugins.** Tauri lets TypeScript call commands and read files. Reclaim does not use that for its rules. See [ADR 0002](0002-ui-shows-rust-decides.md).

## Consequences

- The operator is learning Rust. Each PR explains the Rust concepts it uses for the first time.
- The UI runs in the system webview (WKWebView on macOS). Windows and Linux would use WebView2 and WebKitGTK, which render slightly differently.
- WebKit stops running scripts in a page whose window is covered. Debug builds started with `RECLAIM_BACKGROUND=1` turn that throttling off, take no focus and show no Dock icon (`run` in `src-tauri/src/lib.rs`), so an agent can check the app in the background.
