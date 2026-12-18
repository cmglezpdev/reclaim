# Reclaim architecture

This document describes the code on `main`. A PR that changes what it describes updates it too. The reasons behind each choice live in the [architecture decision records](adr/README.md). This document links to them instead of repeating them.

Reclaim is a desktop app that shows what fills a Mac's disk and cleans it safely. It has three layers:

- `crates/core`, the engine, is a Rust library. It finds items, measures them, decides what is safe, and cleans.
- `src-tauri` is the Tauri app. It is a thin layer of commands over the engine.
- `src` is the React UI. It shows items and asks the engine to act ([ADR 0002](adr/0002-ui-shows-rust-decides.md)).

## Tools

### App, UI and CI

| Tool                                                    | What Reclaim uses it for                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Tauri v2](https://tauri.app)                           | The desktop shell: a native window with the system webview, and commands that the page calls in Rust ([ADR 0001](adr/0001-tauri-with-a-rust-core.md)).                                                                                                                                                                                                                                                                                                                                                       |
| Tauri security settings                                 | `app.security.csp` in `src-tauri/tauri.conf.json` lets the page load only its own files and the project icons of the `icon:` protocol, and connect only to itself and to Tauri's IPC. `src-tauri/capabilities/default.json` grants `core:default`, the permission to zoom the webview and the permission to set the app's theme. See [ADR 0038](adr/0038-strict-csp-and-no-opener-access.md), [ADR 0042](adr/0042-zoom-with-tauri-hotkeys.md) and [ADR 0048](adr/0048-choose-light-dark-or-system-theme.md). |
| `tauri-plugin-opener`                                   | `reveal_item` calls its `reveal_item_in_dir` function to show an item in the Finder. The plugin is not registered, so the page has no opener permission.                                                                                                                                                                                                                                                                                                                                                     |
| `tauri-plugin-updater`                                  | Checks `latest.json` on the newest GitHub release, downloads the signed update, swaps the bundle and restarts. Registered, but only Rust calls it: the page has no `updater:*` permission ([ADR 0039](adr/0039-update-in-place-from-github-releases.md)).                                                                                                                                                                                                                                                    |
| React 19, TypeScript, Vite                              | The UI in `src/`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| Tailwind CSS v4 and shadcn/ui (preset Nova, on Base UI) | Styles and components. Components in `src/components/ui/` come from `pnpm dlx shadcn@latest add <name>` and are not written by hand.                                                                                                                                                                                                                                                                                                                                                                         |
| `specta`, `specta-typescript` and `tauri-specta`        | Generate `src/bindings.ts`, the TypeScript types and command wrappers, from the Rust types in debug builds ([ADR 0002](adr/0002-ui-shows-rust-decides.md)).                                                                                                                                                                                                                                                                                                                                                  |
| Prettier and Oxlint                                     | Formatting (`pnpm format:check`) and linting (`pnpm lint`) for the frontend.                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| GitHub Actions                                          | For every PR and every push to `main`, `ci.yml` runs `cargo fmt`, `cargo clippy` and `cargo test` on macOS, and `pnpm lint`, `pnpm format:check` and `pnpm build` on Linux. `release-please.yml` opens the version PR, and `release.yml` builds the universal app, disk image and signed update, and publishes them with `latest.json` ([ADR 0036](adr/0036-ci-and-releases.md), [ADR 0039](adr/0039-update-in-place-from-github-releases.md)).                                                              |

### Rust crates in `crates/core`

| Crate                   | What Reclaim uses it for                                                                                                                                                                                                                                                                                |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `jwalk`                 | The parallel walk that measures a folder ([ADR 0005](adr/0005-measuring-folder-sizes.md)).                                                                                                                                                                                                              |
| `rayon`                 | Parallel work: the home search, git facts, `git worktree list`, verdicts, and worktree removal plans. The search, the verdicts and the removal plans each run on a pool of their own ([ADR 0014](adr/0014-search-the-home-folder.md), [ADR 0025](adr/0025-background-inspection.md)).                   |
| `rustix`                | `statfs` for free space ([ADR 0009](adr/0009-freed-space-with-statvfs.md)), `setsid` and `kill_process_group` to run a command in a process group of its own and stop it ([ADR 0012](adr/0012-locate-and-clean-caches-with-the-tool.md)), and `open`, `fstat` and `fchmod` to delete read-only folders. |
| `serde`, `serde_json`   | Types to and from the UI, the history file ([ADR 0010](adr/0010-history-as-json-lines.md)), and the JSON that `gh`, `az` and `docker` print.                                                                                                                                                            |
| `toml`                  | The catalogs in `crates/core/catalog/` ([ADR 0011](adr/0011-toml-catalog.md)).                                                                                                                                                                                                                          |
| `specta`                | `#[derive(Type)]` on every type the UI sees.                                                                                                                                                                                                                                                            |
| `tempfile` (tests only) | Fake home folders, so tests never touch the real one.                                                                                                                                                                                                                                                   |

### Programs the core runs

The core never runs a shell to run a program, except once to read the user's environment. Every program runs through `process::run` in `crates/core/src/process.rs`, with no input, a session and process group of its own, and a time limit ([ADR 0012](adr/0012-locate-and-clean-caches-with-the-tool.md)). Tools from the user's `PATH` run from `/` with the user's environment, through `tool::user_command`.

| Program                                                                                                                                      | What for                                                                                                                                         | Limit  | ADR                                                                                            |
| -------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | ------ | ---------------------------------------------------------------------------------------------- |
| `$SHELL -l -i -c 'printf %s __RECLAIM_ENV__; exec /usr/bin/env -0'`, from `/`                                                                | The environment a terminal would have, `PATH` included                                                                                           | 10 s   | [0013](adr/0013-login-shell-environment.md)                                                    |
| `/usr/sbin/lsof -n -P -w -F cRn`                                                                                                             | Every file other processes have open, right before each cleanup step                                                                             | 10 s   | [0008](adr/0008-in-use-check-with-lsof.md)                                                     |
| `/usr/sbin/lsof -a -d cwd -n -P -w -F cRn`                                                                                                   | Working folders of other processes, for worktrees                                                                                                | 10 s   | [0022](adr/0022-worktree-in-use-and-creator.md)                                                |
| `/usr/bin/xcode-select -p`                                                                                                                   | Whether `/usr/bin/git` can run, or would ask to install the Command Line Tools                                                                   | 10 s   | [0017](adr/0017-git-facts-from-the-git-cli.md)                                                 |
| Catalog locate commands, such as `go env GOCACHE`                                                                                            | Where a tool keeps its cache, when listing and again right before its clean command                                                              | 10 s   | [0012](adr/0012-locate-and-clean-caches-with-the-tool.md)                                      |
| Catalog clean commands, such as `npm cache clean --force`                                                                                    | Cleaning a cache the tool's way                                                                                                                  | 10 min | [0012](adr/0012-locate-and-clean-caches-with-the-tool.md)                                      |
| `git -C <path> -c core.fsmonitor=false --no-optional-locks -c log.showSignature=false <args>`, through `Git::ask`                            | Read-only repo and worktree facts, verdicts, and ignored files                                                                                   | 10 s   | [0017](adr/0017-git-facts-from-the-git-cli.md)                                                 |
| `gh auth status --active --hostname github.com`                                                                                              | Whether `gh` is signed in                                                                                                                        | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `gh pr list --repo github.com/<owner>/<repo> --head=<branch> --state=all --limit=20 --json=number,state,headRefOid,isCrossRepository`        | Pull requests on GitHub                                                                                                                          | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `az account show --output=none`                                                                                                              | Whether `az` is signed in, unless `AZURE_DEVOPS_EXT_PAT` is set                                                                                  | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `az repos pr list --organization=<url> --project=<project> --repository=<repo> --source-branch=<branch> --status=all --top=20 --output=json` | Pull requests on Azure DevOps                                                                                                                    | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `ssh -G <host>`                                                                                                                              | The real host behind an SSH alias. Connects to nothing.                                                                                          | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `git -C <path> -c core.fsmonitor=false <args>`, through `Git::run`                                                                           | Backing up worktrees (`read-tree`, `add --all`, `write-tree`, `commit-tree`, `show`, `update-ref`) and removing them (`worktree remove --force`) | 10 min | [0026](adr/0026-remove-worktrees-with-git.md), [0029](adr/0029-worktree-backups-as-commits.md) |
| `docker context inspect --format {{.Endpoints.docker.Host}}`                                                                                 | The engine that `docker` talks to, and its socket                                                                                                | 10 s   | [0033](adr/0033-docker-engine-and-listing.md)                                                  |
| `docker --host <host> system df --verbose --format json`                                                                                     | Every image, container, volume and build cache record, with sizes                                                                                | 60 s   | [0033](adr/0033-docker-engine-and-listing.md)                                                  |
| `docker --host <host> image ls --no-trunc --format json`                                                                                     | Every tag of every image                                                                                                                         | 10 s   | [0033](adr/0033-docker-engine-and-listing.md)                                                  |
| `docker --host <host> volume inspect --format {{.CreatedAt}} <volume>`                                                                       | When a volume was made, part of its identity in a plan                                                                                           | 10 s   | [0034](adr/0034-remove-docker-objects-one-by-one.md)                                           |
| `docker --host <host> image rm`, `container rm`, `volume rm`, `builder prune --all --force`                                                  | Removing one Docker object                                                                                                                       | 10 min | [0034](adr/0034-remove-docker-objects-one-by-one.md)                                           |
| Catalog start commands, `orb start` or `open -a Docker`                                                                                      | Starting a stopped engine, only on click                                                                                                         | 120 s  | [0035](adr/0035-start-engine-on-click.md)                                                      |
| `docker version --format {{.Server.Version}}`                                                                                                | Whether Docker answers: once a second for up to 90 s after a start, and when `system df` fails                                                   | 10 s   | [0035](adr/0035-start-engine-on-click.md)                                                      |

## Code

### Layout

| Path                                  | What it holds                                                                                                                    |
| ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `Cargo.toml`                          | The Cargo workspace: `crates/*` and `src-tauri`.                                                                                 |
| `crates/core/src/`                    | The engine, `reclaim-core`.                                                                                                      |
| `crates/core/catalog/caches.toml`     | Tool caches: where they are, how to locate and clean them.                                                                       |
| `crates/core/catalog/projects.toml`   | Project markers, build junk, skipped folders, worktree settings.                                                                 |
| `crates/core/catalog/stack.toml`      | Languages, frameworks and runtimes, and where each keeps its icon ([ADR 0043](adr/0043-languages-and-frameworks.md)).            |
| `crates/core/catalog/docker.toml`     | Docker engines: the socket hint, the VM disk and the start command.                                                              |
| `crates/core/examples/`               | `scan`, `plan` and `discover`: run the engine from the terminal. They change nothing.                                            |
| `src-tauri/src/lib.rs`                | The Tauri commands and app setup.                                                                                                |
| `src-tauri/src/updates/`              | The updater: the state machine in `state.rs`, error messages in `errors.rs`, the shell in `mod.rs`.                              |
| `src-tauri/tauri.conf.json`           | The window, the CSP, the bundle settings, and the updater's feed and public key.                                                 |
| `src-tauri/capabilities/default.json` | What the page may call in Tauri: `core:default`, `set_webview_zoom` and `set_theme`.                                             |
| `src/`                                | The React UI. `src/bindings.ts` is generated.                                                                                    |
| `.github/workflows/`                  | `ci.yml`, `release-please.yml`, `release.yml`, and `install.yml`, which runs `install.sh` against the newest release.            |
| `install.sh`                          | Installs or upgrades Reclaim from the newest release, for `curl ... \| sh` ([ADR 0040](adr/0040-install-with-a-curl-script.md)). |
| `scripts/`                            | `create-updater-key.sh`, `release-notes.mjs`, `updater-manifest.mjs` and `verify-update-signature.mjs`, for signed updates.      |
| `docs/adr/`                           | The architecture decision records.                                                                                               |

### Modules of `crates/core/src`

`ls crates/core/src` lists these 21 entries.

| Module        | What it does                                                                                                                                                                                              |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `lib.rs`      | Declares the modules and re-exports the public API.                                                                                                                                                       |
| `item.rs`     | `Item` and the types it is made of.                                                                                                                                                                       |
| `platform/`   | The `Platform` trait, `OpenFile`, `PlatformError` and `current` in `mod.rs`, `MacOs` in `macos.rs`, and `FakePlatform` for tests in `fake.rs`.                                                            |
| `provider.rs` | The `Provider` trait, `SystemFolders` and `AppCaches`.                                                                                                                                                    |
| `catalog.rs`  | `CatalogCaches`, the provider built from `caches.toml`, `Locate`, which asks a tool where its cache is, and `expand` for catalog paths.                                                                   |
| `tool.rs`     | `ToolCommand`, which finds its program in the user's `PATH` and runs it, and `user_command`, which runs a program with the user's environment from `/`.                                                   |
| `process.rs`  | `run`, which runs a command with no input and a time limit, and `Reaped`, which kills the command's process group when it is dropped.                                                                     |
| `measure.rs`  | `measure`, `scan`, `measure_whole`, `Measurement`, `ScanEvent`, and `hidden` for files that macOS hides in protected folders.                                                                             |
| `action.rs`   | `plan`, `execute` and their types: `Plan`, `PlanStep`, `StepAction`, `LeftOut`, `PlanError`, `Approved`, `Outcome`, `StepOutcome`, `StepResult`, and the crate-private `Cleaning`.                        |
| `history.rs`  | `History`, which appends one JSON line per step to `history.jsonl`.                                                                                                                                       |
| `detect.rs`   | The `Detector` trait, `DirView`, `Entry`, `EntryKind`, `Detection`, and the detectors `GitRepos`, `ProjectMarkers` and `BuildJunk`.                                                                       |
| `discover.rs` | `Discovery`: the home search, `resolve`, `confirm`, and the entry points to inspection, worktree and project removal plans and uncommitted changes.                                                       |
| `git.rs`      | `Git`, which asks the user's `git` read-only questions with `ask`, changes a repo only with `run`, the repo facts, and what it ignores.                                                                   |
| `worktree.rs` | Worktree states, `.git` file parsing, `git worktree list` parsing, worktree facts, `InUse`, `find_moved_repos` and `still_prunable`.                                                                      |
| `forge/`      | The `Forge` trait, `Remote` parsing and `locate` in `mod.rs`, `GitHub` in `github.rs`, `AzureDevOps` in `azure.rs`.                                                                                       |
| `verdict.rs`  | `inspect`, which builds each worktree's `Verdict` on a pool of 8 threads.                                                                                                                                 |
| `removal.rs`  | `plan`, which says how each worktree is removed or why it is kept, `identity`, the ignored-files note, `back_up`, `remove`, and `Backup`.                                                                 |
| `project.rs`  | `deletion`, which says how a whole project or repo is deleted or why it is kept, with notes on the work only its folder holds.                                                                            |
| `docker.rs`   | `Docker`: the engine catalog, `list`, and `cleanings` for plans. The free function `start` starts an engine.                                                                                              |
| `icon.rs`     | Project icons ([ADR 0041](adr/0041-project-icons.md)): `Image::inside`, the one check before Reclaim shows a file, the icon `Catalog` with `detect` and `candidates`, `Icon`, and the `icons.json` store. |
| `stack.rs`    | `Stack`: the `Languages` and `Frameworks` facts from the files a repo commits and its package manifests ([ADR 0043](adr/0043-languages-and-frameworks.md)).                                               |
| `snapshot.rs` | `Snapshot`, `Measured`, `LastScan`, and `read` and `write` of `last-scan.json`, the last complete scan ([ADR 0044](adr/0044-show-the-last-scan-on-launch.md)).                                            |
| `registry.rs` | `Registry`, which wires everything, keeps and restores the last scan, and the private `link_parents`.                                                                                                     |

### Core types

| Type                                                     | Kind                        | What it is                                                                                                                                                                                                                                                                                                                                                                                                       |
| -------------------------------------------------------- | --------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Item`                                                   | struct                      | Everything the UI shows ([ADR 0003](adr/0003-one-generic-item.md)). `size: Option<Bytes>` holds a size its source knows, such as Docker's or a VM disk's blocks. The scan walks `path` only when it is `None` ([ADR 0031](adr/0031-docker-items-path-and-size.md)). `icon: Option<IconSource>` is an image inside the project's folder or a framework's logo ([ADR 0043](adr/0043-languages-and-frameworks.md)). |
| `ItemId`                                                 | struct around `String`      | `kind:path`, or `kind:name` from `ItemId::named` for a Docker object. The only way the UI names an item. `From<String>` reads one from an icon's address.                                                                                                                                                                                                                                                        |
| `Bytes`, `Timestamp`                                     | structs around `u64`        | A size, and seconds since 1970 UTC. Distinct types, so one cannot be passed for the other.                                                                                                                                                                                                                                                                                                                       |
| `Section`                                                | enum                        | `Caches`, `Projects`, `Worktrees`, `Docker`.                                                                                                                                                                                                                                                                                                                                                                     |
| `Risk`                                                   | enum                        | `Low`, `Medium`, `High`.                                                                                                                                                                                                                                                                                                                                                                                         |
| `Fact`, `FactValue`                                      | struct, enum                | A label and a `Text` or `Bytes` value.                                                                                                                                                                                                                                                                                                                                                                           |
| `ActionKind`                                             | enum                        | `Reveal`, `Delete`, `DeleteProject`, `RunTool { command, locate }`, `Unavailable { reason }`, `RemoveWorktree`, `Docker`, `Start { command }`. What the UI may offer. `DeleteProject` deletes a whole project or repo, picked with its own Delete checkbox ([ADR 0047](adr/0047-delete-whole-projects.md)). A plan leaves out an item with `Unavailable`, with its reason.                                       |
| `Verdict`, `Check`, `Safety`                             | struct, struct, enum        | Whether removing an item is safe, and why ([ADR 0024](adr/0024-safe-to-delete-verdict.md)). `Safety` is `Safe`, `Unknown` or `NotSafe`. A verdict's safety is the worst of its checks.                                                                                                                                                                                                                           |
| `Measurement`                                            | struct                      | What a walk found: `size`, `files`, `unreadable`, `other_volumes`, and `repos`, the repos and worktrees inside the folder.                                                                                                                                                                                                                                                                                       |
| `ScanEvent`                                              | enum                        | `Progress`, `Measured`, `Finished`. Streams sizes to the UI.                                                                                                                                                                                                                                                                                                                                                     |
| `Snapshot`, `Measured`, `LastScan`                       | structs                     | The last complete scan: `taken_at`, `items` and one `Measured { id, size, files, unreadable }` per item. `LastScan` holds the kept `Snapshot`, if any, and `stale`, true unless that scan or a search happened on today's local calendar day ([ADR 0044](adr/0044-show-the-last-scan-on-launch.md)).                                                                                                             |
| `IconSource`                                             | enum                        | `Image { file }` or `Brand { name }`: what stands for a project, repo or worktree.                                                                                                                                                                                                                                                                                                                               |
| `Icon`                                                   | struct                      | An icon's `bytes` and `content_type`, which the `icon:` protocol sends.                                                                                                                                                                                                                                                                                                                                          |
| `Locate`                                                 | struct                      | A command that prints where a tool keeps its cache, and an optional subfolder of that path.                                                                                                                                                                                                                                                                                                                      |
| `Plan`, `PlanStep`, `StepAction`, `LeftOut`, `PlanError` | structs and enums           | What a cleanup would do ([ADR 0007](adr/0007-safe-action-path.md)). `StepAction` is `Delete`, `RunTool { command, executable, locate }`, `RemoveWorktree { repo, backup }`, `PruneWorktree { repo }` or `Docker { command, executable }`. `PlanStep` has an `identity` and `notes`.                                                                                                                              |
| `Approved`                                               | struct                      | `{ id, identity, notes }`, what the page sends back for each step it runs ([ADR 0028](adr/0028-identity-token.md)).                                                                                                                                                                                                                                                                                              |
| `Outcome`, `StepOutcome`, `StepResult`                   | structs and enum            | What a cleanup did. `Outcome` has `steps`, `estimated` and `freed`. Each `StepOutcome` has a `StepResult` (`Done { freed }`, `Skipped { reason }` or `Failed { error, freed }`) and a `backup` when the step made one.                                                                                                                                                                                           |
| `Backup`                                                 | struct                      | `repo`, `reference` and `restore`: where a worktree's backup is and how to restore it ([ADR 0029](adr/0029-worktree-backups-as-commits.md)).                                                                                                                                                                                                                                                                     |
| `ToolCommand`                                            | struct around `Vec<String>` | A program name and its arguments. Never a path, never a shell line.                                                                                                                                                                                                                                                                                                                                              |
| `OpenFile`                                               | enum                        | `Path`, a file another process has open, or `StartsWith`, the start of its path when `lsof` printed a name Reclaim cannot read back.                                                                                                                                                                                                                                                                             |
| `DirView`, `Entry`, `EntryKind`, `Detection`             | structs and enums           | What a detector sees and returns ([ADR 0015](adr/0015-detector-design.md)).                                                                                                                                                                                                                                                                                                                                      |
| `Remote`, `Repo`, `PullRequest`, `Availability`, `Cli`   | crate-private               | Forge plumbing ([ADR 0023](adr/0023-forge-trait-and-remote-urls.md)).                                                                                                                                                                                                                                                                                                                                            |
| `Cleaning`                                               | crate-private               | How the plan cleans one item before it is measured: action, risk, identity, notes and size.                                                                                                                                                                                                                                                                                                                      |
| `Engine`, `Now`, `Object`, `DiskUsage`, `Status`         | crate-private               | Docker plumbing in `docker.rs` ([ADR 0033](adr/0033-docker-engine-and-listing.md)).                                                                                                                                                                                                                                                                                                                              |

### Traits and their implementations

| Trait      | Question it answers                                                                                                                   | Implementations                               |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| `Platform` | What differs between operating systems? ([ADR 0004](adr/0004-platform-trait.md))                                                      | `MacOs`, `FakePlatform` (tests)               |
| `Provider` | Which items can be listed without walking folders?                                                                                    | `CatalogCaches`, `AppCaches`, `SystemFolders` |
| `Detector` | What is this folder, judging by its entries? ([ADR 0015](adr/0015-detector-design.md))                                                | `GitRepos`, `ProjectMarkers`, `BuildJunk`     |
| `Forge`    | Where does a remote live, and what is its branch's pull request? Crate-private. ([ADR 0023](adr/0023-forge-trait-and-remote-urls.md)) | `GitHub`, `AzureDevOps`                       |

`Registry::with_defaults` wires them once at startup:

- The platform comes from `platform::current()`, which is `MacOs` on macOS.
- The providers come in this order: `CatalogCaches::builtin()`, `AppCaches`, `SystemFolders`. When two list the same folder, the first wins.
- `Discovery::builtin()` holds the detectors, the skip list and the worktree settings from `projects.toml`, the `Stack` and icon catalog from `stack.toml`, and the forges from `forge::builtin()`.
- `with_docker(Docker::builtin())` adds the engines from `docker.toml`. Docker is not a `Provider`, because listing it takes about 2 s ([ADR 0032](adr/0032-list-docker-once-per-search.md)).

Tests build a `Registry` with `Registry::new`, a `FakePlatform`, and only the providers they need. `Discovery::none()` searches nothing. `Registry::new` sets `Docker::none()`, which lists nothing, and Docker tests add engines with `with_docker`.

```mermaid
classDiagram
    direction LR
    class Platform {
        <<trait>>
        +id() str
        +home_dir() Path
        +cache_dir() Path
        +temp_dir() Path
        +data_dir() Path
        +free_space(path) Bytes
        +open_files() Vec~OpenFile~
        +working_folders() Vec~OpenFile~
        +user_env() HashMap
    }
    class Provider {
        <<trait>>
        +id() str
        +items(platform) Vec~Item~
    }
    class Detector {
        <<trait>>
        +id() str
        +detect(dir) Vec~Detection~
    }
    class Forge {
        <<trait>>
        +name() str
        +program() str
        +sign_in() str
        +repo(remote) Option~Repo~
        +signed_in(cli) bool
        +pull_request(cli, repo, branch) PullRequest
        +availability(platform) Availability
    }
    Platform <|.. MacOs
    Platform <|.. FakePlatform
    Provider <|.. CatalogCaches
    Provider <|.. AppCaches
    Provider <|.. SystemFolders
    Detector <|.. GitRepos
    Detector <|.. ProjectMarkers
    Detector <|.. BuildJunk
    Forge <|.. GitHub
    Forge <|.. AzureDevOps

    class Registry {
        -platform Box~dyn Platform~
        -providers Vec~Box~dyn Provider~~
        -discovery Discovery
        -discovered RwLock~Vec~Item~~
        -searching Mutex
        -docker Docker
        -in_docker RwLock~Vec~Item~~
        -choosing Mutex
        +with_docker(docker) Registry
        +discover()
        +inspect() Vec~Item~
        +items() Vec~Item~
        +find(id) Option~Item~
        +start(id)
        +icon_candidates(id) Vec~String~
        +set_icon(id, choice) Option~IconSource~
        +icon_file(id, file) Option~Icon~
        ~removals(items) HashMap
        ~changes(path) Option~u64~
    }
    class Discovery {
        -detectors Vec~Box~dyn Detector~~
        -skip Skip
        -worktrees Catalog
        -forges Vec~Box~dyn Forge~~
        -regenerated Vec~Regenerated~
        -icons icon Catalog
    }
    class Docker {
        -engines Vec~Engine~
        ~list(platform) Vec~Item~
        ~cleanings(platform, items) HashMap
    }
    Registry o-- Platform
    Registry o-- Provider
    Registry *-- Discovery
    Registry *-- Docker
    Discovery o-- Detector
    Discovery o-- Forge

    class Item {
        +id ItemId
        +kind String
        +name String
        +path PathBuf
        +size Option~Bytes~
        +section Section
        +risk Risk
        +facts Vec~Fact~
        +actions Vec~ActionKind~
        +parent Option~ItemId~
        +last_change Option~Timestamp~
        +group Option~String~
        +verdict Option~Verdict~
        +icon Option~String~
    }
    class Verdict {
        -safety Safety
        -checks Vec~Check~
        +new(checks) Verdict
    }
    class Detection {
        <<enum>>
        Item
        ProjectKind
    }
    class ActionKind {
        <<enum>>
        Reveal
        Delete
        DeleteProject
        RunTool
        Unavailable
        RemoveWorktree
        Docker
        Start
    }
    Item *-- ActionKind
    Item *-- Verdict
    Verdict *-- Check
    Detection --> Item
    Provider ..> Item : lists
    Detector ..> Detection : returns
```

### Tauri commands

All fourteen commands live in `src-tauri/src/lib.rs`. `rg -n '#\[tauri::command' src-tauri/src` lists them. The first eleven call into the core and return its result. The last three call the updater in `src-tauri/src/updates/` ([ADR 0039](adr/0039-update-in-place-from-github-releases.md)). Tauri state holds the `Registry`, `LatestScan`, the number of the newest scan, `Cleanups`, the lock an update waits on while a cleanup runs, and `Updates`, the update state.

| Command                   | Core call                                                                                                                                                                                                          | Thread                          |
| ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------- |
| `last_scan`               | `Registry::last_scan`: the snapshot that `Registry::restore` read on launch or the last scan since, and whether it is stale                                                                                        | async                           |
| `scan_due`                | `Registry::scan_due`: whether to scan again, without the snapshot. The page asks it when the window comes back                                                                                                     | async                           |
| `list_items`              | `Registry::discover`, which searches home and lists Docker on a second thread, or waits for a search that is already running. Then `Registry::items`.                                                              | async, off the main thread      |
| `inspect_items`           | `Registry::inspect`                                                                                                                                                                                                | async                           |
| `measure_items(on_event)` | `Registry::scan`, which calls `scan` on `Registry::items` and keeps a scan that finishes before it sends `finished`. Events go through `Channel<ScanEvent>`. Stops when a newer scan starts or the channel closes. | its own thread, returns at once |
| `reveal_item(id)`         | `Registry::find`, then `tauri_plugin_opener::reveal_item_in_dir` if the item offers `Reveal`                                                                                                                       | main                            |
| `icon_candidates(id)`     | `Registry::icon_candidates`: the images inside the item's folder, likely icons first                                                                                                                               | async                           |
| `set_icon(id, choice)`    | `Registry::set_icon`, which checks the image or brand, keeps the choice in `icons.json`, and returns the item's icon                                                                                               | async                           |
| `start_engine(id)`        | `Registry::start`, which runs the item's `Start` command, waits for Docker, then waits for a search that is already running                                                                                        | async                           |
| `plan_actions(ids)`       | `plan`, which asks `Registry::removals` about worktrees, projects and Docker items                                                                                                                                 | async                           |
| `execute_plan(steps)`     | `execute` with a `Vec<Approved>`, holding a read guard of `Cleanups` while it runs. `CleanupRefused` while an update installs                                                                                      | async                           |
| `get_update`              | `updates::snapshot`: the `UpdateState` and the running version                                                                                                                                                     | async                           |
| `check_for_update`        | `updates::check`, which checks the feed on Tauri's async runtime                                                                                                                                                   | async, returns at once          |
| `install_update`          | `updates::install`, which downloads, waits for `Cleanups`, installs and restarts                                                                                                                                   | async, returns at once          |

The page loads each project icon from the `icon` protocol, `icon://localhost/<item id>?file=<file>`, which `run` registers with `register_asynchronous_uri_scheme_protocol`. Its handler calls `Registry::icon_file` on a blocking thread and answers with the bytes, or an empty 404 ([ADR 0041](adr/0041-project-icons.md)).

One typed event goes from Rust to the page: `UpdateChanged`, with the new `UpdateState`, through `tauri-specta`'s `collect_events!`. The app checks for an update when it starts and when its window gains focus ten minutes after the last check.

### React side

| File                                                            | What it does                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| --------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/main.tsx`                                                  | Mounts `App`. Before the first render it toggles `.dark` from the saved theme, then calls `applyTheme`. A `change` listener on `prefers-color-scheme` keeps `.dark` in step after that ([ADR 0048](adr/0048-choose-light-dark-or-system-theme.md)).                                                                                                                                                                                                                                                                                                                                                                                            |
| `src/bindings.ts`                                               | Generated by `tauri-specta`. The command wrappers and every type the UI sees.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `src/hooks/use-scan.ts`                                         | `useScan`: a reducer over items, measurements, an `error` and `scannedAt`. On launch it shows the last scan, then rescans when it is stale or missing, or else only starts the inspection. `rescan` lists items, starts the inspection, and streams sizes. It numbers each rescan and drops results and events from a scan a newer one replaced.                                                                                                                                                                                                                                                                                               |
| `src/hooks/use-update.ts`                                       | `useUpdate`: follows `events.updateChanged`, then asks `getUpdate`, and offers `check` and `install`. Tracks whether a check the user asked for found Reclaim up to date.                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `src/lib/items.ts`                                              | Generic helpers on items: `parentsOf`, `outermost` for sums ([ADR 0018](adr/0018-item-nesting.md)), `cleanable` (any action but `reveal`, `start` and `deleteProject`), `ready` (cleanable, with a safe verdict or, with no verdict, low risk: [ADR 0046](adr/0046-overview-by-what-can-go-and-by-kind.md)), `tree` for nested rows, and `groups`. `src/lib/plan.ts` groups a plan's steps by project (`groupSteps`) and says what switching a project between cleaning and deleting adds to and takes from the plan (`switchTo`). `pick` updates the selection so that a project to delete and what is selected inside it exclude each other. |
| `src/lib/kinds.ts`                                              | `kindLabel`: a kind in words, such as `cargo-target` as "Rust build output" ([ADR 0046](adr/0046-overview-by-what-can-go-and-by-kind.md)).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `src/lib/format.ts`                                             | Bytes, dates, ages, counts and facts as text.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `src/lib/update.ts`                                             | `updateButtonView`, `updateTooltip` and `downloadProgress`: what the update button shows in each state.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `src/lib/theme.ts`                                              | `themes`, the light, dark and system choices with a label and an icon each. `storedTheme` reads the choice from `localStorage`, `applyTheme` passes it to Tauri's `setTheme`, and `chooseTheme` does both.                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| `src/lib/utils.ts`                                              | `cn`, which joins class names, for the shadcn components.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `src/App.tsx`                                                   | The shell: a top bar with the logo and the scan status (the item count and how long ago the scan ran, kept current by `ScannedAge`), the view tabs, **Update**, the theme menu and **Rescan**, then the current view, selection, details sheet and plan dialog. A failed scan shows **The scan stopped** under the logo, and the error in an alert above the view.                                                                                                                                                                                                                                                                             |
| `src/components/view-tabs.tsx`                                  | The tabs centered in the top bar: Overview and one tab per section, with its size from 1280 px wide ([ADR 0045](adr/0045-view-tabs-in-the-top-bar.md)).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `src/components/update-button.tsx`                              | The update icon: a tooltip with the last check, or a popover with release notes, download progress, **Update and restart** and **Try again**. Hidden when the copy cannot update itself.                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `src/components/theme-menu.tsx`                                 | The theme icon: a menu with **Light**, **Dark** and **System**. The icon shows the current choice.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `src/components/overview.tsx`                                   | The measured space split into what can go, what needs a look and what stays; what can go, by kind, each kind with a box that selects all of its items, and **Select all**; what needs a look, by kind, each row opening its section; and the biggest items with a checkbox each ([ADR 0046](adr/0046-overview-by-what-can-go-and-by-kind.md)).                                                                                                                                                                                                                                                                                                 |
| `src/components/section-view.tsx`                               | One section: kind cards, the **Unchanged for at least** filter, and one tree per group.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `src/components/items-table.tsx`                                | The tree of rows with kind, size, risk, verdict, last change and a key fact, and a **Delete** checkbox for each project or repo, next to the row's select checkbox. The header row sticks to the top as the view scrolls.                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `src/components/item-details.tsx`                               | Every fact, the verdict's checks, **Show in Finder**, **Clean**, **Start** for a stopped Docker engine, and the reason of an `Unavailable` action under **Reclaim cannot clean this**.                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `src/components/selection-tray.tsx`                             | The selection count and size, **Clear**, and **Review plan**.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `src/components/plan-dialog.tsx`                                | Plan, confirm and outcome, as a small state machine. It groups the steps by project, under the project's full path, with a **Clean** or **Delete project** switch on each, shows the notes of a project it deletes in red and other notes behind an info icon, sends back each step's identity and notes, and shows each backup with its restore command.                                                                                                                                                                                                                                                                                      |
| `src/components/verdict.tsx`, `risk-badge.tsx`, `size-cell.tsx` | Small display pieces. `size-cell.tsx` shows **Unreadable** for a size Reclaim could not read.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |

No React file branches on an item's kind. The current section view is `items.filter((item) => item.section === view)` in `src/App.tsx`.

## From launch to cleanup

```mermaid
sequenceDiagram
    autonumber
    participant UI as React useScan and dialogs
    participant Cmd as Tauri commands
    participant Reg as Registry
    participant Disc as Discovery
    participant Dock as Docker
    participant Sys as Disk and programs

    Note over Cmd,Reg: run() calls restore(), which puts last-scan.json back into discovered and in_docker
    UI->>Cmd: lastScan()
    Cmd-->>UI: the snapshot and whether it is stale
    alt A snapshot from today
        UI->>UI: show its items and sizes, then only inspectItems()
    else From an earlier day, or missing
        UI->>Cmd: listItems(), then inspect and measure as below
    end

    UI->>Cmd: listItems()
    Cmd->>Reg: discover(), or wait for a search already running
    Reg->>Reg: provided() from CatalogCaches, AppCaches, SystemFolders
    par Docker, on a second thread
        Reg->>Dock: list(platform)
        Dock->>Sys: docker context inspect, then stat each VM disk
        Dock->>Sys: docker --host system df and image ls, if the current engine answers
        Dock-->>Reg: VM disks and objects, kept in in_docker
    and Home search, on a rayon pool of its own
        Reg->>Disc: discover(platform, listed)
        par Walk the home folder
            Disc->>Sys: read_dir on each folder, in parallel
            Disc->>Disc: run every Detector on each folder
        and Working folders
            Disc->>Sys: lsof -a -d cwd
        end
        Disc->>Disc: resolve() into items
        Disc->>Sys: git facts and git worktree list, in parallel
        Disc->>Disc: find_moved_repos for orphans
        Disc-->>Reg: found items, kept in discovered
    end
    Cmd->>Reg: items(), with link_parents, then Docker's items
    Cmd-->>UI: Vec of Item

    par Inspect in the background
        UI->>Cmd: inspectItems()
        Cmd->>Reg: inspect()
        Reg->>Disc: inspect(platform, items)
        Disc->>Sys: lsof -a -d cwd, then git status, rev-parse, for-each-ref, ls-remote, merge-base per worktree
        Disc->>Sys: gh or az, once per branch, 8 at a time
        Disc-->>UI: worktrees with verdicts, replaced by id
    and Measure
        UI->>Cmd: measureItems(channel)
        Cmd->>Cmd: store this scan's number in LatestScan, start a thread, return
        Cmd-->>UI: ScanEvent measured for each item with a known size
        Cmd->>Sys: measure each other item with jwalk, one at a time
        Cmd-->>UI: ScanEvent progress, measured
        Cmd->>Sys: write last-scan.json.tmp, rename it to last-scan.json
        Cmd-->>UI: ScanEvent finished
    end

    opt A stopped engine, on Start
        UI->>Cmd: startEngine(id)
        Cmd->>Sys: orb start or open -a Docker
        Cmd->>Sys: docker version, once a second, up to 90 s
        Cmd-->>UI: done, then the UI rescans
    end

    UI->>Cmd: planActions(ids)
    Cmd->>Reg: find(id) for each id, confirm found folders
    Cmd->>Reg: removals(items)
    Reg->>Disc: removals: verdicts again for worktrees, ignored files, a project's git counts
    Reg->>Dock: cleanings: docker context inspect and docker --host system df again
    Cmd->>Sys: measure each step without a known size
    Cmd-->>UI: Plan with steps, identities, notes, left out, total

    UI->>Cmd: executePlan(ids, identities and notes)
    Cmd->>Cmd: plan again from the ids, open history.jsonl
    loop Each step
        Cmd->>Cmd: skip it if its identity or notes changed
        alt A Docker step
            Cmd->>Dock: cleanings again, skip it if Docker changed it
            Cmd->>Sys: statfs, then docker --host image rm, container rm, volume rm or builder prune
        else Any other step
            Cmd->>Sys: re-check the folder, ask a tool where its cache is
            Cmd->>Sys: lsof, without Reclaim's own files
            Cmd->>Sys: re-check a worktree's HEAD and changes, then statfs
            Cmd->>Sys: remove_dir_all, the clean command, or git worktree remove after a backup
        end
        Cmd->>Sys: statfs again, append a history line
    end
    Cmd-->>UI: Outcome with freed space and backups
```

### Scans stop when a newer one starts

`measure_items` stores a new number in `LatestScan` and returns at once. Its thread calls `scan` with a callback that returns `ControlFlow::Break` when `LatestScan` holds a newer number or when the channel to the page is closed. `scan` and `measure` stop at the first `Break` and send nothing more, not even `Finished`. The walk checks between entries, so a folder that is slow to read delays the stop. One last event of an old scan can still reach the page, so `useScan` numbers its rescans too and drops what a replaced scan sends. See [ADR 0037](adr/0037-only-the-newest-scan-runs.md).

### The last scan is kept

`Registry::scan` collects each `Measured` event. When `scan` reaches the end, it writes the items and sizes to `last-scan.json` in `Platform::data_dir`, through a `.tmp` file and `rename`, and keeps them in memory, before it sends `Finished`. A scan that stops early keeps nothing, and so does one that a search or a cleanup overtook: `Registry` counts both in `generation`, and `keep` saves only when the count is the one the scan started with. A cleanup that ran a step also deletes the kept scan. On launch, `Registry::restore` reads the file, if this version wrote it, and puts its found items and Docker items back, so `find` works on them before any search. The page shows them with their age, and scans again on the first launch of each calendar day, or when the window comes back into focus on a new day. A search that started today counts as a scan today, even if its scan failed. Verdicts are not kept, so the page always asks for them again. A new icon is written into the kept scan too. See [ADR 0044](adr/0044-show-the-last-scan-on-launch.md).

### A plan is made again before it runs

`execute_plan` never trusts a plan from the page. It takes only an `Approved { id, identity, notes }` for each step and plans again from the ids. An item that turned high risk since the review is left out, because a plan never cleans a high-risk item together with others.

Right before each step, `recheck` compares the step with what the user approved, in this order:

1. The identity, such as a worktree's branch and commit, or a Docker object's engine and state.
2. The notes, such as the files git ignores in a worktree.
3. Everything else, which differs for Docker steps and for the other steps.

A Docker step asks Docker again with `Registry::removals`. That call reads the current context and runs `docker --host <host> system df` again, so a container that runs again or a volume made again under the same name skips the step. Docker refuses to remove what a container uses, so a Docker step runs no `lsof`. Each removal command names the engine's socket with `--host`, so a switch of the Docker context between the plan and the step cannot send it to another engine.

Every other step checks the folder again: no shared folder, no other volume mounted inside, and no repo inside a worktree or a project deleted whole. A clean command runs only if its tool, asked again with its `Locate` command, still names the same folder. Then `MacOs::open_files` runs `lsof` and drops two kinds of process. The first is Reclaim itself. The second is a child of Reclaim whose command is still Reclaim's, which is a fork that has not yet run its program and holds Reclaim's files. When `lsof` fails, that step and every later step are skipped. A step that drops only a worktree's record checks only that its folder is still gone. A worktree is skipped when its branch or commit changed, and one removed without a backup must still have no uncommitted changes.

### Freed space and history

`statfs` reads the free space on the step's volume before and after the step, and the growth is what the step freed. The volume is the folder's parent, the repo for a worktree record without a folder, or the home folder for a Docker step. Each step that reaches the checks appends one JSON line to `history.jsonl` in `Platform::data_dir`, the folder that also holds `last-scan.json`, with the time, the step, its result and its backup. When the history file cannot be opened or written, every remaining step is skipped.

## No inheritance: traits and composition

Rust has no classes and no inheritance. There is no `extends`. If you come from TypeScript, these are the pieces Reclaim uses instead:

- **A trait is an interface.** `trait Provider { fn items(&self, platform: &dyn Platform) -> Vec<Item>; }` is close to `interface Provider { items(platform: Platform): Item[] }`. A struct opts in with `impl Provider for AppCaches { ... }`. Unlike a TypeScript interface, a trait can only be implemented on purpose, never by having the right shape.
- **A trait can carry code.** `Forge::availability` has a body inside the trait, and it calls `signed_in`. `GitHub` and `AzureDevOps` write their own `signed_in` and get `availability` for free. In TypeScript that takes an abstract class. Rust gets the shared method without a base class.
- **`Box<dyn Trait>` is a value of any type that implements the trait.** `Vec<Box<dyn Provider>>` in `Registry` is like `Provider[]`. Calls go through a table of function pointers chosen at runtime. `&dyn Platform` is the same idea, borrowed instead of owned.
- **Composition instead of a class tree.** `Registry` holds a platform, a list of providers, a `Discovery` and a `Docker`. `Discovery` holds a list of detectors and a list of forges. Nothing is a subclass of anything. To add GitLab, you write `struct GitLab` with `impl Forge for GitLab` and add it to `forge::builtin()`. No existing type changes.
- **Data is one struct, not a hierarchy.** A repo, a cache and a worktree are all `Item`, with `kind` as data. TypeScript code would often model them as a union of interfaces. Reclaim keeps one shape, so the UI needs no per-kind code ([ADR 0003](adr/0003-one-generic-item.md)).
- **Enums with data replace subtypes where the set is closed.** `ActionKind`, `StepResult`, `Detection` and `Availability` are enums whose variants carry fields, like a TypeScript discriminated union. `match` must handle every variant. Adding a variant makes the compiler list every `match` that has no catch-all `_` arm.
- **Bounds instead of base classes.** `Platform: Send + Sync` means every implementation can be shared across threads. The compiler checks it, so a `Box<dyn Platform>` can be used from rayon's threads.
- **A fake is one more implementation.** `FakePlatform` implements `Platform` with a temporary folder, and tests pass it where `MacOs` would go. No mocking library is needed.
