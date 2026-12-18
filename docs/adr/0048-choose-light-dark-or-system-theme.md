# 0048. Choose a light, dark or system theme, set through Tauri's `setTheme`

## Status

Proposed.

## Context

Reclaim followed the system's appearance and nothing else. `src/main.tsx` toggled the `.dark` class on `<html>` from `matchMedia("(prefers-color-scheme: dark)")`, and `src/index.css` holds the shadcn colors for `:root` and `.dark`. A user who wanted Reclaim dark on a light Mac, or light on a dark Mac, had no way to say so.

The native title bar draws itself from the app's appearance, not from the page. A theme that only changes the page leaves the title bar on the system's appearance.

## Decision

- A theme icon in the top bar, between the update icon and **Rescan**, opens a menu with **Light**, **Dark** and **System**. The icon shows the current choice: a sun, a moon or a monitor.
- `src/lib/theme.ts` keeps the three choices in one table, `themes`, with a label and an icon each. `Theme` is `"light" | "dark" | "system"`, the keys of that table.
- The choice is saved in `localStorage` under `reclaim.theme`. A missing or unknown value reads as `"system"`.
- The page sets the theme with `getCurrentWindow().setTheme(theme)` from `@tauri-apps/api/window`, and passes `null` for `"system"`.
- `src-tauri/capabilities/default.json` adds `core:window:allow-set-theme`, which `core:default` does not include.
- `src/components/ui/dropdown-menu.tsx` is the shadcn DropdownMenu component (`pnpm dlx shadcn@latest add dropdown-menu`), built on Base UI's `Menu`.

## How it works

- On macOS, `setTheme` calls tao's `set_ns_theme`, which sets `NSApp.appearance` for the whole app. `null` clears it, so the app follows the system again.
- The title bar and the webview follow the app's appearance. The webview's `prefers-color-scheme` changes with it, and the `change` listener in `src/main.tsx` toggles `.dark`. After launch, that listener is the only code that toggles the class.
- On launch, `src/main.tsx` reads the saved choice and toggles `.dark` from it before the first render. `"system"` takes the value from `matchMedia`. Then it calls `setTheme`. The call is asynchronous, and until it lands, `prefers-color-scheme` still reports the system's appearance. Without the direct toggle, a saved **Dark** on a light Mac would paint light first.
- A new choice in the menu is saved and passed to `setTheme`. The menu keeps the choice in its own state, since nothing else reads it.

## Alternatives considered

- **Toggle only the `.dark` class, without `setTheme`.** Rejected: the native title bar and the webview's `prefers-color-scheme` stay on the system's appearance, so the title bar would not match the page.
- **Save the choice in Rust or in a file, and set the window's theme when Rust creates the window.** Rejected for now: it needs more code. The cost of the current choice is that the title bar can show the system's appearance for a moment at launch, until `setTheme` lands.

## Consequences

- The page may set the app's appearance. That cannot touch files or paths, so the id check of [ADR 0002](0002-ui-shows-rust-decides.md) still holds.
- The choice lives in the webview's storage. Clearing the webview's data resets it to **System**.
- In a plain browser, such as `pnpm dev` without Tauri, `setTheme` fails and the menu changes nothing on screen.
