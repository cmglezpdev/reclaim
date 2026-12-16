# Reclaim architecture

This document describes the code on branch `cmg-134-docker`, which is `main` plus the open stack of PRs #6 to #11, #13 and #15. It is updated as later PRs land. The reasons behind each choice live in the [architecture decision records](adr/README.md). This document links to them instead of repeating them.

Reclaim is a desktop app that shows what fills a Mac's disk and cleans it safely. It has three layers:

- `crates/core`, the engine, is a Rust library. It finds items, measures them, decides what is safe, and cleans.
- `src-tauri` is the Tauri app. It is a thin layer of commands over the engine.
- `src` is the React UI. It shows items and asks the engine to act ([ADR 0002](adr/0002-ui-shows-rust-decides.md)).

## Tools

### App and UI

| Tool                                                    | What Reclaim uses it for                                                                                                                                                                                  |
| ------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [Tauri v2](https://tauri.app)                           | The desktop shell: a native window with the system webview, and commands that the page calls in Rust ([ADR 0001](adr/0001-tauri-with-a-rust-core.md)). `tauri-plugin-opener` reveals items in the Finder. |
| React 19, TypeScript, Vite                              | The UI in `src/`.                                                                                                                                                                                         |
| Tailwind CSS v4 and shadcn/ui (preset Nova, on Base UI) | Styles and components. Components in `src/components/ui/` come from `pnpm dlx shadcn@latest add <name>` and are not written by hand.                                                                      |
| `specta` and `tauri-specta`                             | Generate `src/bindings.ts`, the TypeScript types and command wrappers, from the Rust types ([ADR 0002](adr/0002-ui-shows-rust-decides.md)).                                                               |
| Prettier and Oxlint                                     | Formatting (`pnpm format:check`) and linting (`pnpm lint`) for the frontend.                                                                                                                              |

### Rust crates in `crates/core`

| Crate                   | What Reclaim uses it for                                                                                                                                                                                                       |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `jwalk`                 | The parallel walk that measures a folder ([ADR 0005](adr/0005-measuring-folder-sizes.md)).                                                                                                                                     |
| `rayon`                 | Parallel work: the home search, git facts, `git worktree list`, worktree removals, and forge questions on a pool of their own ([ADR 0014](adr/0014-search-the-home-folder.md), [ADR 0025](adr/0025-background-inspection.md)). |
| `rustix`                | `statvfs` for free space ([ADR 0009](adr/0009-freed-space-with-statvfs.md)) and `kill_process_group` to stop a command that runs too long ([ADR 0012](adr/0012-locate-and-clean-caches-with-the-tool.md)).                     |
| `serde`, `serde_json`   | Types to and from the UI, the history file ([ADR 0010](adr/0010-history-as-json-lines.md)), and the JSON that `gh`, `az` and `docker` print.                                                                                   |
| `toml`                  | The catalogs in `crates/core/catalog/` ([ADR 0011](adr/0011-toml-catalog.md)).                                                                                                                                                 |
| `specta`                | `#[derive(Type)]` on every type the UI sees.                                                                                                                                                                                   |
| `tempfile` (tests only) | Fake home folders, so tests never touch the real one.                                                                                                                                                                          |

### Programs the core runs

The core never runs a shell to run a program, except once to read the user's environment. Every program runs through `process::run` in `crates/core/src/process.rs`, with no input, its own process group, and a time limit ([ADR 0012](adr/0012-locate-and-clean-caches-with-the-tool.md)).

| Program                                                                                            | What for                                                           | Limit  | ADR                                                                                            |
| -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------ | ------ | ---------------------------------------------------------------------------------------------- |
| `$SHELL -l -i -c '...; exec /usr/bin/env -0'`                                                      | The environment a terminal would have, `PATH` included             | 10 s   | [0013](adr/0013-login-shell-environment.md)                                                    |
| `/usr/sbin/lsof -n -P -w -F n`                                                                     | Every open file, right before each cleanup step                    | 10 s   | [0008](adr/0008-in-use-check-with-lsof.md)                                                     |
| `/usr/sbin/lsof -a -d cwd -n -P -w -F n`                                                           | Working folders, for worktrees                                     | 10 s   | [0022](adr/0022-worktree-in-use-and-creator.md)                                                |
| Catalog locate commands, such as `go env GOCACHE`                                                  | Where a tool keeps its cache                                       | 30 s   | [0012](adr/0012-locate-and-clean-caches-with-the-tool.md)                                      |
| Catalog clean commands, such as `npm cache clean --force`                                          | Cleaning a cache the tool's way                                    | 10 min | [0012](adr/0012-locate-and-clean-caches-with-the-tool.md)                                      |
| `git -C <path> --no-optional-locks ...`, through `Git::ask`                                        | Read-only repo and worktree facts, and ignored files               | 10 s   | [0017](adr/0017-git-facts-from-the-git-cli.md)                                                 |
| `gh auth status`, `gh pr list`                                                                     | Pull requests on GitHub                                            | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `az account show`, `az repos pr list`                                                              | Pull requests on Azure DevOps                                      | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `ssh -G <host>`                                                                                    | The real host behind an SSH alias. Connects to nothing.            | 20 s   | [0023](adr/0023-forge-trait-and-remote-urls.md)                                                |
| `git -C <path> <args>`, through `Git::run`                                                         | Removing worktrees and backing them up                             | 10 min | [0026](adr/0026-remove-worktrees-with-git.md), [0029](adr/0029-worktree-backups-as-commits.md) |
| `docker context inspect --format {{.Endpoints.docker.Host}}`                                       | The engine that `docker` talks to                                  | 10 s   | [0033](adr/0033-docker-engine-and-listing.md)                                                  |
| `docker system df --verbose --format json`                                                         | Every image, container, volume and build cache record, with sizes  | 60 s   | [0033](adr/0033-docker-engine-and-listing.md)                                                  |
| `docker image rm`, `docker container rm`, `docker volume rm`, `docker builder prune --all --force` | Removing one Docker object                                         | 10 min | [0034](adr/0034-remove-docker-objects-one-by-one.md)                                           |
| Catalog start commands, `orb start` or `open -a Docker`                                            | Starting a stopped engine, only on click                           | 120 s  | [0035](adr/0035-start-engine-on-click.md)                                                      |
| `docker version --format {{.Server.Version}}`                                                      | Whether Docker answers after a start, once a second for up to 90 s | 10 s   | [0035](adr/0035-start-engine-on-click.md)                                                      |

## Code

### Layout

| Path                                | What it holds                                                                         |
| ----------------------------------- | ------------------------------------------------------------------------------------- |
| `Cargo.toml`                        | The Cargo workspace: `crates/*` and `src-tauri`.                                      |
| `crates/core/src/`                  | The engine, `reclaim-core`.                                                           |
| `crates/core/catalog/caches.toml`   | Tool caches: where they are, how to locate and clean them.                            |
| `crates/core/catalog/projects.toml` | Project markers, build junk, skipped folders, worktree settings.                      |
| `crates/core/catalog/docker.toml`   | Docker engines: the socket hint, the VM disk and the start command.                   |
| `crates/core/examples/`             | `scan`, `plan` and `discover`: run the engine from the terminal. They change nothing. |
| `src-tauri/src/lib.rs`              | The Tauri commands and app setup.                                                     |
| `src/`                              | The React UI. `src/bindings.ts` is generated.                                         |
| `docs/adr/`                         | The architecture decision records.                                                    |

### Modules of `crates/core/src`

| Module        | What it does                                                                                                                                                                       |
| ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `lib.rs`      | Declares the modules and re-exports the public API.                                                                                                                                |
| `item.rs`     | `Item` and the types it is made of.                                                                                                                                                |
| `platform/`   | The `Platform` trait, `MacOs` in `macos.rs`, and `FakePlatform` for tests in `fake.rs`.                                                                                            |
| `provider.rs` | The `Provider` trait, `SystemFolders` and `AppCaches`.                                                                                                                             |
| `catalog.rs`  | `CatalogCaches`, the provider built from `caches.toml`, and `expand` for catalog paths.                                                                                            |
| `tool.rs`     | `ToolCommand` and `user_command`, which runs a program with the user's environment from `/`.                                                                                       |
| `process.rs`  | `run`, which runs a command with no input and a time limit, and stops its process group.                                                                                           |
| `measure.rs`  | `measure`, `scan`, `Measurement`, `ScanEvent`, and `hidden` for files that macOS hides in protected folders.                                                                       |
| `action.rs`   | `plan`, `execute` and their types: `Plan`, `PlanStep`, `StepAction`, `LeftOut`, `PlanError`, `Approved`, `Outcome`, `StepOutcome`, `StepResult`, and the crate-private `Cleaning`. |
| `history.rs`  | `History`, which appends one JSON line per step to `history.jsonl`.                                                                                                                |
| `detect.rs`   | The `Detector` trait, `DirView`, `Entry`, `EntryKind`, `Detection`, and the detectors `GitRepos`, `ProjectMarkers` and `BuildJunk`.                                                |
| `discover.rs` | `Discovery`: the home search, `resolve`, `confirm`, and the entry points to inspection and to worktree removals.                                                                   |
| `git.rs`      | `Git`, which asks the user's `git` read-only questions with `ask` and changes a repo only with `run`, and the repo facts.                                                          |
| `worktree.rs` | Worktree states, `.git` file parsing, `git worktree list` parsing, worktree facts, `InUse`, `find_moved_repos` and `still_prunable`.                                               |
| `forge/`      | The `Forge` trait, `Remote` parsing and `locate` in `mod.rs`, `GitHub` in `github.rs`, `AzureDevOps` in `azure.rs`.                                                                |
| `verdict.rs`  | `inspect`, which builds each worktree's `Verdict`.                                                                                                                                 |
| `removal.rs`  | How each worktree is removed or why it is kept, `identity`, the ignored-files note, `back_up`, `remove`, and `Backup`.                                                             |
| `docker.rs`   | `Docker`: the engine catalog, `list`, `cleanings` for plans, and `start`.                                                                                                          |
| `registry.rs` | `Registry`, which wires everything, and `link_parents`.                                                                                                                            |

### Core types

| Type                                                     | Kind                        | What it is                                                                                                                                                                                                                  |
| -------------------------------------------------------- | --------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Item`                                                   | struct                      | Everything the UI shows ([ADR 0003](adr/0003-one-generic-item.md)). `size` holds a size its source knows, such as Docker's ([ADR 0031](adr/0031-docker-items-path-and-size.md)).                                            |
| `ItemId`                                                 | struct around `String`      | `kind:path`, or `kind:name` from `ItemId::named` for a Docker object. The only way the UI names an item.                                                                                                                    |
| `Bytes`, `Timestamp`                                     | structs around `u64`        | A size, and seconds since 1970 UTC. Distinct types, so one cannot be passed for the other.                                                                                                                                  |
| `Section`                                                | enum                        | `Caches`, `Projects`, `Worktrees`, `Docker`.                                                                                                                                                                                |
| `Risk`                                                   | enum                        | `Low`, `Medium`, `High`.                                                                                                                                                                                                    |
| `Fact`, `FactValue`                                      | struct, enum                | A label and a `Text` or `Bytes` value.                                                                                                                                                                                      |
| `ActionKind`                                             | enum                        | `Reveal`, `Delete`, `RunTool { command }`, `RemoveWorktree`, `Docker`, `Start { command }`. What the UI may offer.                                                                                                          |
| `Verdict`, `Check`, `Safety`                             | struct, struct, enum        | Whether removing an item is safe, and why ([ADR 0024](adr/0024-safe-to-delete-verdict.md)).                                                                                                                                 |
| `ScanEvent`                                              | enum                        | `Progress`, `Measured`, `Finished`. Streams sizes to the UI.                                                                                                                                                                |
| `Plan`, `PlanStep`, `StepAction`, `LeftOut`, `PlanError` | structs and enums           | What a cleanup would do ([ADR 0007](adr/0007-safe-action-path.md)). `StepAction` is `Delete`, `RunTool`, `RemoveWorktree { repo, backup }`, `PruneWorktree { repo }` or `Docker`. `PlanStep` has an `identity` and `notes`. |
| `Approved`                                               | struct                      | `{ id, identity }`, what the page sends back for each step it runs ([ADR 0028](adr/0028-identity-token.md)).                                                                                                                |
| `Outcome`, `StepOutcome`, `StepResult`                   | structs and enum            | What a cleanup did: `Done`, `Skipped` or `Failed`, with freed space, and a `backup` when the step made one.                                                                                                                 |
| `Backup`                                                 | struct                      | `repo`, `reference` and `restore`: where a worktree's backup is and how to restore it ([ADR 0029](adr/0029-worktree-backups-as-commits.md)).                                                                                |
| `ToolCommand`                                            | struct around `Vec<String>` | A program name and its arguments. Never a path, never a shell line.                                                                                                                                                         |
| `DirView`, `Entry`, `EntryKind`, `Detection`             | structs and enums           | What a detector sees and returns ([ADR 0015](adr/0015-detector-design.md)).                                                                                                                                                 |
| `Remote`, `Repo`, `PullRequest`, `Availability`, `Cli`   | crate-private               | Forge plumbing ([ADR 0023](adr/0023-forge-trait-and-remote-urls.md)).                                                                                                                                                       |
| `Cleaning`                                               | crate-private               | How the plan cleans one item before it is measured: action, risk, identity, notes and size.                                                                                                                                 |
| `Engine`, `Object`, `DiskUsage`                          | crate-private               | Docker plumbing in `docker.rs` ([ADR 0033](adr/0033-docker-engine-and-listing.md)).                                                                                                                                         |

### Traits and their implementations

| Trait      | Question it answers                                                                                                    | Implementations                               |
| ---------- | ---------------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| `Platform` | What differs between operating systems? ([ADR 0004](adr/0004-platform-trait.md))                                       | `MacOs`, `FakePlatform` (tests)               |
| `Provider` | Which items can be listed without walking folders?                                                                     | `CatalogCaches`, `AppCaches`, `SystemFolders` |
| `Detector` | What is this folder, judging by its entries? ([ADR 0015](adr/0015-detector-design.md))                                 | `GitRepos`, `ProjectMarkers`, `BuildJunk`     |
| `Forge`    | Where does a remote live, and what is its branch's pull request? ([ADR 0023](adr/0023-forge-trait-and-remote-urls.md)) | `GitHub`, `AzureDevOps`                       |

`Registry::with_defaults` wires them once at startup:

- The platform comes from `platform::current()`, which is `MacOs` on macOS.
- The providers come in this order: `CatalogCaches::builtin()`, `AppCaches`, `SystemFolders`. When two list the same folder, the first wins.
- `Discovery::builtin()` holds the detectors, the skip list and the worktree settings from `projects.toml`, and the forges from `forge::builtin()`.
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
        +open_files() Vec~PathBuf~
        +working_folders() Vec~PathBuf~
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
        -docker Docker
        -in_docker RwLock~Vec~Item~~
        +with_docker(docker) Registry
        +discover()
        +inspect() Vec~Item~
        +items() Vec~Item~
        +find(id) Option~Item~
        +start(id)
        ~removals(items) HashMap
    }
    class Discovery {
        -detectors Vec~Box~dyn Detector~~
        -skip Skip
        -worktrees Catalog
        -forges Vec~Box~dyn Forge~~
        -regenerated Vec~NamePattern~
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
        RunTool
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

All commands live in `src-tauri/src/lib.rs`. Each one calls into the core and returns its result.

| Command                   | Core call                                                                                             | Thread                          |
| ------------------------- | ----------------------------------------------------------------------------------------------------- | ------------------------------- |
| `list_items`              | `Registry::discover`, which searches home and lists Docker on a second thread, then `Registry::items` | async, off the main thread      |
| `inspect_items`           | `Registry::inspect`                                                                                   | async                           |
| `measure_items(on_event)` | `scan` on `Registry::items`, events through `Channel<ScanEvent>`                                      | its own thread, returns at once |
| `reveal_item(id)`         | `Registry::find`, then `tauri_plugin_opener::reveal_item_in_dir` if the item offers `Reveal`          | main                            |
| `start_engine(id)`        | `Registry::start`, which runs the item's `Start` command and waits for Docker                         | async                           |
| `plan_actions(ids)`       | `plan`, which asks `Registry::removals` about worktrees and Docker items                              | async                           |
| `execute_plan(steps)`     | `execute` with a `Vec<Approved>`                                                                      | async                           |

### React side

| File                                                            | What it does                                                                                                                                                                                 |
| --------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `src/hooks/use-scan.ts`                                         | `useScan`: a reducer over items and measurements. `rescan` lists items, starts the inspection, and streams sizes.                                                                            |
| `src/lib/items.ts`                                              | Generic helpers on items: `outermost` for sums ([ADR 0018](adr/0018-item-nesting.md)), `cleanable` (any action but `reveal` and `start`), `tree` for nested rows, and `groups`.              |
| `src/lib/format.ts`                                             | Bytes, dates and counts as text.                                                                                                                                                             |
| `src/App.tsx`                                                   | The shell: sidebar, current view, selection, details sheet and plan dialog.                                                                                                                  |
| `src/components/app-sidebar.tsx`                                | Overview and one entry per section, with sizes.                                                                                                                                              |
| `src/components/overview.tsx`                                   | Totals across every item, and the biggest items.                                                                                                                                             |
| `src/components/section-view.tsx`                               | One section: kind cards, the "Unchanged for at least" filter, and one tree per group.                                                                                                        |
| `src/components/items-table.tsx`                                | The tree of rows with kind, size, risk, verdict, last change and a key fact.                                                                                                                 |
| `src/components/item-details.tsx`                               | Every fact, the verdict's checks, **Show in Finder**, **Clean**, and **Start** for a stopped Docker engine.                                                                                  |
| `src/components/selection-tray.tsx`                             | The selection count and size, and **Review plan**.                                                                                                                                           |
| `src/components/plan-dialog.tsx`                                | Plan, confirm and outcome, as a small state machine. It lists each step's notes under **Before you clean**, sends back each step's identity, and shows each backup with its restore command. |
| `src/components/verdict.tsx`, `risk-badge.tsx`, `size-cell.tsx` | Small display pieces. `size-cell.tsx` shows **Unreadable** for a size Reclaim could not read.                                                                                                |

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

    UI->>Cmd: listItems()
    Cmd->>Reg: discover()
    Reg->>Reg: provided() from CatalogCaches, AppCaches, SystemFolders
    par Docker, on a second thread
        Reg->>Dock: list(platform)
        Dock->>Sys: docker context inspect, then stat each VM disk
        Dock->>Sys: docker system df --verbose, if the current engine answers
        Dock-->>Reg: VM disks and objects, kept in in_docker
    and Home search
        Reg->>Disc: discover(platform, listed)
        par Walk the home folder
            Disc->>Sys: read_dir on each folder, in parallel with rayon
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
        Disc->>Sys: git status, rev-parse, ls-remote per worktree
        Disc->>Sys: gh or az, once per branch, 8 at a time
        Disc-->>UI: worktrees with verdicts, replaced by id
    and Measure
        UI->>Cmd: measureItems(channel)
        Cmd-->>UI: ScanEvent measured for each item with a size
        Cmd->>Sys: measure each other item with jwalk, one at a time
        Cmd-->>UI: ScanEvent progress, measured, finished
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
    Reg->>Disc: removals: verdicts again for worktrees, ignored files
    Reg->>Dock: cleanings: docker system df again for Docker items
    Cmd->>Sys: measure each step without a known size
    Cmd-->>UI: Plan with steps, identities, notes, left out, total

    UI->>Cmd: executePlan(steps with identities)
    Cmd->>Cmd: plan again from the ids
    Cmd->>Sys: lsof once, open history.jsonl
    loop Each step
        Cmd->>Cmd: skip it if its identity changed
        Cmd->>Sys: re-check the folder and a worktree's HEAD, except for Docker steps, then statvfs
        Cmd->>Sys: remove_dir_all, the clean command, git worktree remove after a backup, or docker rm
        Cmd->>Sys: statvfs again, append a history line
    end
    Cmd-->>UI: Outcome with freed space and backups
```

## No inheritance: traits and composition

Rust has no classes and no inheritance. There is no `extends`. If you come from TypeScript, these are the pieces Reclaim uses instead:

- **A trait is an interface.** `trait Provider { fn items(&self, platform: &dyn Platform) -> Vec<Item>; }` is close to `interface Provider { items(platform: Platform): Item[] }`. A struct opts in with `impl Provider for AppCaches { ... }`. Unlike a TypeScript interface, a trait can only be implemented on purpose, never by having the right shape.
- **A trait can carry code.** `Forge::availability` has a body inside the trait, so `GitHub` and `AzureDevOps` get it for free and only write `signed_in`. In TypeScript that takes an abstract class. Rust gets the shared method without a base class.
- **`Box<dyn Trait>` is a value of any type that implements the trait.** `Vec<Box<dyn Provider>>` in `Registry` is like `Provider[]`. Calls go through a table of function pointers chosen at runtime. `&dyn Platform` is the same idea, borrowed instead of owned.
- **Composition instead of a class tree.** `Registry` holds a platform, a list of providers, a `Discovery` and a `Docker`. `Discovery` holds a list of detectors and a list of forges. Nothing is a subclass of anything. To add GitLab, you write `struct GitLab` with `impl Forge for GitLab` and add it to `forge::builtin()`. No existing type changes.
- **Data is one struct, not a hierarchy.** A repo, a cache and a worktree are all `Item`, with `kind` as data. TypeScript code would often model them as a union of interfaces. Reclaim keeps one shape, so the UI needs no per-kind code ([ADR 0003](adr/0003-one-generic-item.md)).
- **Enums with data replace subtypes where the set is closed.** `ActionKind`, `StepResult`, `Detection` and `Availability` are enums whose variants carry fields, like a TypeScript discriminated union. `match` must handle every variant, so adding a variant makes the compiler list every place to update.
- **Bounds instead of base classes.** `Platform: Send + Sync` means every implementation can be shared across threads. The compiler checks it, so a `Box<dyn Platform>` can be used from rayon's threads.
- **A fake is one more implementation.** `FakePlatform` implements `Platform` with a temporary folder, and tests pass it where `MacOs` would go. No mocking library is needed.
