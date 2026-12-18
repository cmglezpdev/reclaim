# 0001. Tauri v2 with a Rust core, not Electron

## Why

Reclaim shows what fills a Mac's disk and cleans it safely. The hard part is the engine, not the window. The engine walks millions of files, calls macOS file system APIs, and runs other programs such as `git` and `lsof`. The app exists to free disk space, so its own size matters too.

## Decision

Reclaim is a Tauri v2 app. The engine is a Rust crate with no UI code. The Tauri app is a thin layer of commands over it, so a CLI can later reuse the same rules. The UI is React and TypeScript.

Everything that differs between operating systems sits behind one `Platform` trait, such as folder locations, free space, open files and the user's environment. Windows or Linux support then means one new implementation and new catalog paths, not edits across the core. Tests use a fake platform with its own home folder, disk and tools.

## Rejected

- Electron. A fast disk walk and the macOS APIs need a native module in C++ or Rust anyway, so Rust would stay and only sit behind a bridge. Electron also ships its own Chromium. The architecture proposal estimated about 150 MB for an Electron app and about 10 MB for a Tauri app. Nobody measured those numbers for Reclaim.
- Rules in TypeScript through Tauri's plugins. See [ADR 0002](0002-ui-shows-rust-decides.md).
- `#[cfg]` branches in every module. Each feature would carry its own copy of the system differences.
- Each module reads `HOME` and other environment variables itself. Tests would have to change the process environment, which every test thread shares.

## Limits

- The UI runs in the system webview. Windows and Linux use other webviews, which render slightly differently.
- One system check sits outside `Platform`. Finding `git` checks for the macOS Command Line Tools itself (see [ADR 0017](0017-git-facts-from-the-git-cli.md)).
