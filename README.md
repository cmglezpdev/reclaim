# Reclaim

A desktop app to see what fills your disk and clean it safely. Built for developer machines:
`node_modules`, build output, package manager caches, git worktrees, Docker, and the leftovers of AI coding tools.

Status: early development. macOS first.

## Stack

- [Tauri v2](https://tauri.app) app with a Rust core (`crates/core`) and a React + TypeScript + Tailwind UI (`app/`).
- The UI shows and asks. The Rust core measures, decides and deletes.

## Layout

| Path | What |
|---|---|
| `crates/core` | Engine: scanning, detection, cleanup actions. No UI |
| `app/src-tauri` | Tauri commands, a thin layer over `crates/core` |
| `app/src` | React UI |

## Develop

Requires Rust, Node and pnpm.

```sh
cd app
pnpm install
pnpm tauri dev
```
