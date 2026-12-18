# 0038. The webview gets no plugin permissions, and release builds load it under a strict CSP

## Status

Accepted. Landed in PR #19.

Updated by [ADR 0042](0042-zoom-with-tauri-hotkeys.md): the webview also gets `core:webview:allow-set-webview-zoom`.

Updated by [ADR 0041](0041-project-icons.md), which adds `icon: http://icon.localhost` to `img-src` for project icons.

## Context

The page may name items only by id, and Rust checks each id before it acts (see [ADR 0002](0002-ui-shows-rust-decides.md)). `src-tauri/capabilities/default.json` also granted `opener:default`. With it, any script in the page could call `plugin:opener|open_url` and `plugin:opener|reveal_item_in_dir` with a raw URL or path, and skip that check. The app had no Content Security Policy (CSP), the browser rule that says where a page may load scripts, styles and images from, so nothing limited a script injected into the page.

## Decision

The webview gets only `core:default`. The opener plugin is not registered, and only Rust calls the opener crate, from `reveal_item`. Release builds load the page under a CSP that allows only the app's own files and Tauri's IPC. Vite inlines no assets, so the CSP needs no `data:` source.

## How it works

- `src-tauri/capabilities/default.json` lists `"permissions": ["core:default"]` for the `main` window.
- `reveal_item` in `src-tauri/src/lib.rs` finds the item with `Registry::find`, checks that it offers `ActionKind::Reveal`, and then calls `tauri_plugin_opener::reveal_item_in_dir(&item.path)`. That is a plain Rust function, and a call from Rust needs no capability.
- `run` does not call `.plugin(tauri_plugin_opener::init())`. The registered plugin adds a script that sends some link clicks to `open_url`, which the webview may no longer call. The `tauri-plugin-opener` crate stays in `src-tauri/Cargo.toml`. The npm package `@tauri-apps/plugin-opener` is removed.
- `app.security.csp` in `src-tauri/tauri.conf.json` sets these directives. Tauri adds hashes for its own scripts at build time.

| Directive     | Value                              |
| ------------- | ---------------------------------- |
| `default-src` | `'self'`                           |
| `connect-src` | `'self' ipc: http://ipc.localhost` |
| `img-src`     | `'self'`                           |
| `font-src`    | `'self'`                           |
| `style-src`   | `'self'`                           |
| `object-src`  | `'none'`                           |
| `base-uri`    | `'none'`                           |
| `form-action` | `'none'`                           |

- `'self'` in `connect-src` keeps a later lazy chunk or a bundled JSON fetch working. `ipc:` and `http://ipc.localhost` are how the page calls Tauri commands.
- `build.assetsInlineLimit` is `0` in `vite.config.ts`, so a small image stays a file that `img-src 'self'` allows. Inlined, it would be a `data:` URL that only the release build blocks.
- `pnpm tauri dev` loads the page from the Vite server, and Tauri adds no CSP there, so hot reload keeps working.

## Alternatives considered

- **Keep `opener:default`.** Rejected. The page could open any URL and show any path in Finder, without the id check.
- **Remove the permission and keep the plugin registered.** Rejected. The plugin's link script would call a command that the webview may not call.
- **Allow `data:` in `img-src`.** Not needed. With `assetsInlineLimit: 0`, Vite writes no `data:` URLs.

## Consequences

- A new Tauri plugin that the page calls needs a permission in `capabilities/default.json`. A permission that takes a raw path or URL from the page skips the id check of ADR 0002.
- The CSP applies only to release builds. A violation shows in a release build and not in `pnpm tauri dev`.
- PR #19 checked the CSP by serving `dist/` with it as a header in headless Chrome. The page rendered and logged no violations. A run of the release `.app` was not recorded in the PR.
