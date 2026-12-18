# Reclaim

A desktop app to see what fills your disk and clean it safely. Built for developer machines, it has four sections:

- **Caches.** App caches and package manager caches, cleaned with each tool's own command when it has one.
- **Projects.** Build output such as `node_modules`, `target`, `bin` and `obj` in the projects of your home folder.
- **Worktrees.** Git worktrees, including the ones Claude Code, Codex and Cursor make, each with a verdict on whether
  it is safe to delete.
- **Docker.** Images, containers, volumes and build cache of OrbStack or Docker Desktop.

Every cleanup goes through a plan you review, and Reclaim checks each item again right before it touches it.

Status: early development. macOS only for now.

## Install

Run this in Terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/cmglezpdev/reclaim/main/install.sh | sh
```

The script downloads the latest release, installs it in `/Applications`, and opens it. It runs on Apple silicon and
Intel Macs. To install an older version, set `RECLAIM_VERSION`, such as `RECLAIM_VERSION=0.1.0`. To install somewhere
else, set `RECLAIM_INSTALL_DIR`. Quit Reclaim before you run it over an installed copy.

Reclaim is not notarized by Apple. The script downloads with `curl`, which does not quarantine the file, so the app
opens without the Gatekeeper warning. If you download the disk image from the
[releases page](https://github.com/cmglezpdev/reclaim/releases/latest) instead, macOS blocks the first launch. Allow
it in **System Settings > Privacy & Security > Open Anyway**.

After that, Reclaim updates itself from the button next to **Rescan**.

## Stack

- [Tauri v2](https://tauri.app) app with a Rust core (`crates/core`) and a React + TypeScript + Tailwind UI (`src/`).
- The UI shows and asks. The Rust core measures, decides and deletes.
- UI components come from [shadcn/ui](https://ui.shadcn.com) (preset Nova). Add new ones with
  `pnpm dlx shadcn@latest add <name>`.
- [docs/architecture.md](docs/architecture.md) explains how the pieces fit, and [docs/adr](docs/adr/README.md) records
  why each decision was made.

## Layout

| Path          | What                                                |
| ------------- | --------------------------------------------------- |
| `crates/core` | Engine: scanning, detection, cleanup actions. No UI |
| `src-tauri`   | Tauri commands, a thin layer over `crates/core`     |
| `src`         | React UI                                            |

## Develop

Requires [rustup](https://rustup.rs), Node and pnpm. The repo pins their versions. `rust-toolchain.toml` pins Rust
1.100.1, `.node-version` pins Node 26.14.0, and `packageManager` in `package.json` pins pnpm 12.25.1. Install the pinned
Rust once:

```sh
rustup toolchain install
```

```sh
pnpm install
pnpm tauri dev
```

To run the app without it taking focus, for example while an agent checks it, build a debug app with the
frontend inside and start it with `RECLAIM_BACKGROUND=1`. It gets no Dock icon and opens behind the app in front.
WebKit does not throttle its page, so timers and scripts keep running while other windows cover it.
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

To list the repos and projects Reclaim finds in your home folder, and time the search:

```sh
cargo run --release -p reclaim-core --example discover
```

To list every item and plan cleaning each one, without touching anything:

```sh
cargo run --release -p reclaim-core --example plan
```

Checks for the frontend:

```sh
pnpm lint          # Oxlint
pnpm format        # Prettier, writes changes
pnpm format:check  # Prettier, fails on unformatted files
```

Checks for the Rust code:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

CI runs both sets of checks and `pnpm build` on every pull request and on each push to `main`. The `check` job passes
only when all of them pass, and `main` requires it. A pull request that changes the build inputs, such as `Cargo.lock`,
`pnpm-lock.yaml`, `crates/` or `src-tauri/`, also runs the `Release` workflow, which builds the disk image without
publishing it.

## Releases

Commit titles follow [Conventional Commits](https://www.conventionalcommits.org). Each push to `main` runs
[release-please](https://github.com/googleapis/release-please), which opens or updates a version PR. That PR bumps
the version in `Cargo.toml` and `Cargo.lock` and adds the changes to `CHANGELOG.md`. Before 1.0, `feat` bumps the minor
version and `fix` bumps the patch version.

Merge the version PR to release. release-please then tags the release and starts the `Release` workflow, which builds a
universal macOS disk image, attaches it to the GitHub release, and publishes it.

The app is ad-hoc signed and not notarized. The first time you open it, macOS blocks it. Allow it in
**System Settings > Privacy & Security**.
