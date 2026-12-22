# 0038. The webview gets no permission that takes a path or a URL, and release builds load it under a strict CSP

## Why

The page may name items only by id, and Rust checks each id before it acts ([ADR 0002](0002-ui-shows-rust-decides.md)). The webview once held `opener:default`. With it, any script in the page could open any URL or reveal any path in Finder, and skip that check. The app also had no Content Security Policy (CSP), so nothing limited a script injected into the page.

## Decision

- The webview holds only permissions that take no path and no URL from the page. Today that is `core:default`, the zoom permission, the window theme permission, and the permission to drag the window. Setting the zoom or the theme, or moving the window, cannot touch files, so the id check still holds.
- Only Rust calls the opener crate, after it checks the item's id. The opener plugin stays unregistered, because its injected link script would call `open_url`, which the webview may no longer call.
- Release builds load the page under a CSP that allows only the app's own files, Tauri's IPC, and the `icon:` protocol for images. It allows no `data:`, no `blob:`, and no `unsafe-*` source.
- Vite inlines no assets, so the page has no `data:` URLs. An inlined image would break only in a release build.
- Project icons reach the page through the `icon:` protocol. The page sends the item's id and a path relative to the item's folder. One gate in Rust decides whether that file is an image inside the folder, and a refused file and a missing file get the same empty 404, so the page cannot probe the disk.

## Rejected

- Keep `opener:default`. The page could open any URL and show any path without the id check.
- Remove the permission and keep the opener plugin registered. Its link script would call a command the webview may not call.
- Icons as `data:` URLs in each item. Every item list would carry up to 1 MB per icon on each rescan, and the CSP would need `data:`.
- A command that returns icon bytes. The page would make `blob:` URLs and free them by hand, and the CSP would need `blob:`.
- Tauri's `asset:` protocol. Its scope is a list of path patterns, so the page would send full paths and the scope would cover every folder under home.

## Limits

- A new permission that takes a raw path or URL from the page skips the id check. Check every new permission against this rule.
- Tauri adds no CSP in `tauri dev`, so a CSP violation shows only in a release build.
- No test checks the permission list or the CSP.
