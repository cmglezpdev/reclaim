# 0012. Ask each tool where its cache is, and clean it with the tool's own command

## Status

Accepted. Landed in PR #7 (CMG-128).

## Context

Package managers and build tools keep large caches, and users move them. `GOCACHE`, `CARGO_HOME` or an npm `cache` setting can put a cache far from its default folder. Some caches have an owner that expects to manage them. Go's module cache is read-only on disk, and Homebrew keeps its own records. Deleting such a folder by hand can leave the tool confused.

## Decision

- When a tool is installed, Reclaim asks it where its cache is. Only when the tool is missing or does not answer does Reclaim try the catalog's default paths.
- When the catalog names a clean command, cleaning runs that command. When the tool is missing, Reclaim cleans nothing. It never deletes the folder in the command's place.
- Every tool command runs without a shell, from `/`, with no input and a time limit.

## How it works

Locating, in `crates/core/src/catalog.rs`:

- An entry with `locate = { command = [...], subfolder = "..." }` runs that command once per app run. `CatalogCaches::located` asks every tool at the same time on scoped threads (`thread::scope`) and keeps the answers in a `OnceLock`.
- The locate commands are `npm config get cache` (plus the subfolder `_cacache`), `pnpm store path`, `brew --cache`, `go env GOCACHE`, `go env GOMODCACHE` and `uv cache dir`. Each gets 30 s (`LOCATE_TIME_LIMIT`).
- Reclaim keeps the last line the command printed, and only if it is an absolute path.
- The located path comes first, then each `paths.macos` entry in order. The first one that is a real folder wins. `real_folder` rejects a symlink (`fs::symlink_metadata`) and returns the canonical path.

Cleaning, in `crates/core/src/action.rs` and `crates/core/src/tool.rs`:

- An entry with `clean = [...]` gives its item `ActionKind::RunTool { command }`. One without it gives `ActionKind::Delete`.
- The clean commands are `npm cache clean --force`, `pnpm store prune`, `corepack cache clean`, `brew cleanup --prune=all`, `go clean -cache`, `go clean -modcache`, `uv cache clean`, and `dotnet nuget locals global-packages --clear` and `dotnet nuget locals http-cache --clear`. Each gets 10 minutes (`CLEAN_TIME_LIMIT`).
- `ToolCommand` holds the words of a command. `TryFrom<Vec<String>>` rejects an empty command and a program that contains `/`. The program is a name, and `ToolCommand::find` looks for it in the user's `PATH`, keeping a regular file with an execute bit.
- `user_command` builds the `std::process::Command`. It sets the current folder to `/`, so no project's `.npmrc`, `go.mod` or `uv.toml` applies. It clears the environment, sets the user's environment (see [ADR 0013](0013-login-shell-environment.md)), and adds `NO_COLOR=1`.
- `process::run` in `crates/core/src/process.rs` sets stdin to null, so a tool cannot wait for an answer. It reads stdout and stderr on their own threads, so a full pipe never blocks the child. It starts the child in its own process group (`process_group(0)`). When the time limit passes, it sends `SIGTERM` to the group with `rustix::process::kill_process_group`, waits 5 s (`GRACE`), then sends `SIGKILL`. Stopping the group also stops what the tool started.
- A failed command reports its exit status and the last 500 bytes of its stderr.

## Alternatives considered

- **Default paths only.** Rejected. They miss every cache the user moved with an environment variable or a tool setting.
- **Delete every cache folder directly.** Rejected for caches that have an owner. The tool's own command keeps the tool's records right.
- **Run commands through a shell.** Rejected. A shell adds quoting rules and startup files that Reclaim does not control.
- **A clean command for every cache.** Not all tools have a safe one. node-gyp, pnpm metadata, Cargo and Playwright have no safe command that cleans the whole cache, so they use `Delete`. `npx playwright uninstall --all` could download Playwright first. Playwright is medium risk, because tests cannot run until `npx playwright install` runs again.

## Consequences

- Reclaim asks each tool once per app run. A tool installed later, or a cache moved later, shows up after a restart.
- Only the pnpm store that `pnpm store path` reports is listed. Older stores, and the whole store when pnpm is missing, wait for the versions stage.
- A tool's command may keep part of its folder, so it can free less than the folder holds. The plan dialog says so. `brew cleanup --prune=all` can free more, because it also removes old versions outside its folder.
- The plan shows the program's full path (`StepAction::RunTool.executable`), so the user sees which binary will run.
