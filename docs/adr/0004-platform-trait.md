# 0004. Everything that differs between systems goes through `Platform`

## Status

Accepted. Landed in PR #1 (CMG-124). PRs #6, #7 and #10 add methods.

## Context

Reclaim starts on macOS. Windows and Linux keep caches, temporary files and app data in other places, and they have other ways to list open files. Tests also need a home folder, a cache folder and a disk that are not the real ones.

## Decision

One trait, `Platform` in `crates/core/src/platform/mod.rs`, holds everything that differs between operating systems. The rest of the core asks the trait and never checks which system it runs on.

## How it works

- `Platform: Send + Sync` has these methods: `id`, `home_dir`, `cache_dir`, `temp_dir`, `data_dir`, `free_space`, `open_files`, `working_folders` and `user_env`.
- `MacOs` in `platform/macos.rs` is the only real implementation. It compiles only under `#[cfg(target_os = "macos")]`. Its folders are `~/Library/Caches`, `std::env::temp_dir()` and `~/Library/Application Support/io.github.cmglezpdev.reclaim`. `MacOs::at` keeps the home, cache and temp folders at their real location, with `fs::canonicalize`, so item paths match what the safety checks resolve (see [ADR 0007](0007-safe-action-path.md)).
- `platform::current()` returns `Result<Box<dyn Platform>, PlatformError>`. On any other system it returns `PlatformError::Unsupported`. `Box<dyn Platform>` is a pointer to some type that implements the trait, chosen while the app runs, so the rest of the core does not name `MacOs`.
- `FakePlatform` in `platform/fake.rs` compiles only for tests. Its home is a fresh temporary folder. Its free space is a fixed capacity minus what that folder holds, so a test can check freed space exactly. A test sets what each call to `open_files` returns, in turn, and what `working_folders` returns. `None` makes that call fail. Its `PATH` holds one folder where tests install stub tools, and `FakePlatform::with_git` adds the real `PATH` after it.
- Catalog paths are keyed by `platform.id()`, such as `paths.macos`, so a Linux entry is one more key.

## Alternatives considered

- **`#[cfg]` branches spread through the code.** Rejected. Each feature would carry its own copy of the system differences.
- **Reading `HOME` and other environment variables directly in each module.** Rejected. Tests would have to change the process environment, which every test thread shares.

## Consequences

- The trait grows with each need: `data_dir`, `free_space` and `open_files` in PR #6, `user_env` in PR #7, `working_folders` in PR #10.
- Windows or Linux support means a new implementation and new catalog paths, not changes across the core.
- Tests never touch the real home folder. A few macOS-only tests in `platform/macos.rs` run the real `lsof` and the user's shell on purpose. Two more mount a small disk image with `hdiutil`. They are `#[ignore]`, so they run only with `cargo test -p reclaim-core -- --ignored`.
