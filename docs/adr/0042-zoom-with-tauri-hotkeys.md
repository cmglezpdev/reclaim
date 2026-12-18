# 0042. Text is bigger by default, and Cmd + / Cmd − / Cmd 0 zoom with Tauri's own hotkeys

## Status

Proposed.

## Context

At the browser's default of 16px the app read too small, and Cmd + and Cmd − did nothing. Tauri can zoom the webview with these hotkeys itself: `zoomHotkeysEnabled` on a window makes Tauri add a small script to the page. On macOS that script listens for Cmd + `-`, `=`, `+` and `0`, and for pinch and Ctrl + scroll. It then calls the `set_webview_zoom` command, which the page may call only with the `core:webview:allow-set-webview-zoom` permission. Without the permission, Tauri refuses the call and nothing zooms.

## Decision

- `html` has `font-size: 112.5%` in `src/index.css`, so 1rem is 18px. Tailwind sizes text, spacing and widths in rem, so the whole app grows by an eighth.
- The `main` window in `src-tauri/tauri.conf.json` sets `"zoomHotkeysEnabled": true`.
- The `main` window opens at 1440×900 instead of 1200×780. At the bigger size, 1200 px cut off the table's last column.
- `src-tauri/capabilities/default.json` adds `core:webview:allow-set-webview-zoom` to `core:default`.

## How it works

- Cmd + (or Cmd =) zooms in 20%, Cmd − zooms out 20%, and Cmd 0 goes back to 100%. The range is 20% to 1000%. Pinching the trackpad zooms the same way.
- The script keeps the level in the page, so a reload or a new launch starts again at 100%, which is the bigger size of the first point.

## Alternatives considered

- **A View menu built in Rust, with the level saved to a file (PR #24).** It zooms in 10% steps, shows the shortcuts in the menu, and keeps the level between launches. Rejected for now: it adds about 300 lines for extras nobody asked for.
- **Only a bigger font size.** Rejected: the user asked for the hotkeys too.

## Consequences

- The page may set its own zoom level. That cannot touch files or paths, so the id check of [ADR 0002](0002-ui-shows-rust-decides.md) still holds.
- The zoom level is not kept between launches.
- Sizes written in px, such as 1px borders, do not grow with the font size. Only zoom scales them.
