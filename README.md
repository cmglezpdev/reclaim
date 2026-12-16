# Reclaim

A desktop app to see what fills your disk and clean it safely. Built for developer machines:
`node_modules`, build output, package manager caches, git worktrees, Docker, and the leftovers of AI coding tools.

Status: early development. macOS first.

## Stack

- [Tauri v2](https://tauri.app) app with a Rust core (`crates/core`) and a React + TypeScript + Tailwind UI (`src/`).
- The UI shows and asks. The Rust core measures, decides and deletes.

## Layout

| Path          | What                                                |
| ------------- | --------------------------------------------------- |
| `crates/core` | Engine: scanning, detection, cleanup actions. No UI |
| `src-tauri`   | Tauri commands, a thin layer over `crates/core`     |
| `src`         | React UI                                            |

## Develop

Requires Rust, Node and pnpm.

```sh
pnpm install
pnpm tauri dev
```

To run the app without it taking focus, for example while an agent checks it, build a debug app with the
frontend inside and start it with `RECLAIM_BACKGROUND=1`. It gets no Dock icon and opens behind the app in front.
It needs no dev server, and its own target folder keeps the `pnpm tauri dev` build cache intact:

```sh
CARGO_TARGET_DIR="$PWD/target/background" pnpm tauri build --debug --no-bundle
RECLAIM_BACKGROUND=1 target/background/debug/reclaim
```

macOS stops painting a window that other windows cover completely, so a screenshot of a hidden window can come out
blank.

To time a full scan of this Mac:

```sh
cargo run --release -p reclaim-core --example scan
```

Checks for the frontend:

```sh
pnpm lint          # Oxlint
pnpm format        # Prettier, writes changes
pnpm format:check  # Prettier, fails on unformatted files
```

UI components come from [shadcn/ui](https://ui.shadcn.com) (preset Nova). Add new ones with `pnpm dlx shadcn@latest add <name>`.
