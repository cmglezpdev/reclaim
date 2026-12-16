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

CI runs both sets of checks and `pnpm build` on every pull request. The `check` job passes only when all of them pass.

## Releases

Commit titles follow [Conventional Commits](https://www.conventionalcommits.org). Each push to `main` runs
[release-please](https://github.com/googleapis/release-please), which opens or updates a version PR. That PR bumps
the version in `Cargo.toml` and `Cargo.lock` and adds the changes to `CHANGELOG.md`. Before 1.0, `feat` bumps the minor
version and `fix` bumps the patch version.

Merge the version PR to release. release-please then tags the release and starts the `Release` workflow, which builds a
universal macOS disk image, attaches it to the GitHub release, and publishes it.

The app is ad-hoc signed and not notarized. The first time you open it, macOS blocks it. Allow it in
**System Settings > Privacy & Security**.

UI components come from [shadcn/ui](https://ui.shadcn.com) (preset Nova). Add new ones with `pnpm dlx shadcn@latest add <name>`.
