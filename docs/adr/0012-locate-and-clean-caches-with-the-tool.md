# 0012. Ask each tool where its cache is, and clean it with the tool's own command

## Status

Accepted. Landed in PR #7 (CMG-128).

## Context

Package managers and build tools keep large caches, and users move them. `GOCACHE`, `CARGO_HOME` or an npm `cache` setting can put a cache far from its default folder. Some caches have an owner that expects to manage them. Go's module cache is read-only on disk. Deleting such a folder by hand can leave the tool confused.

## Decision

- When a tool is installed, Reclaim asks it where its cache is. When the tool answers, its answer is the only folder Reclaim considers. Only when the tool is missing or fails does Reclaim try the catalog's default paths.
- A clean command runs only on the folder the tool itself reported, and only after the tool names that folder again right before the command runs. When the tool is installed but failed to answer, Reclaim cleans nothing. When the tool is not installed, what it left behind is deleted like any other cache folder.
- Every tool command runs without a shell, from `/`, with no input, in a process group of its own, and with a time limit.

## How it works

Locating, in `crates/core/src/catalog.rs`:

- An entry with `locate = { command = [...], subfolder = "..." }` runs that command once per app run. `CatalogCaches::located` asks every tool at the same time on scoped threads (`thread::scope`) and keeps the answers in a `OnceLock`. A scoped thread may borrow local data because the scope waits for every thread before it returns. A `OnceLock` holds a value that is computed the first time someone asks and shared after that.
- The locate commands are `npm config get cache` (plus the subfolder `_cacache`), `pnpm store path`, `brew --cache`, `go env GOCACHE`, `go env GOMODCACHE` and `uv cache dir`. Each gets 10 s (`LOCATE_TIME_LIMIT`). They answered in 11 to 114 ms on the test Mac (PR #7).
- `Locate::ask` keeps the last line of the output that is an absolute path, so an update notice printed after the path does not hide it. Its answer is a `Located` value: `At(path)`, `Nowhere`, `Missing`, `Failed` or `NotAsked`.
- With `At(path)`, the tool's folder is the only candidate, even when it does not exist. That is the folder the tool's command cleans.
- With `Nowhere`, the tool ran but printed no absolute path, as `go env GOCACHE` prints `off`. The tool keeps no cache, so nothing is listed.
- With `Missing`, `Failed` or `NotAsked`, Reclaim tries each `paths.macos` entry in order. `Missing` means the tool is not in the user's `PATH`. `Failed` means it failed or ran out of time. `NotAsked` means the entry has no `locate`.
- The first candidate that is a real folder wins. `real_folder` rejects a symlink (`fs::symlink_metadata`) and returns the canonical path.
- `holds_shared_folder` in `crates/core/src/action.rs` then drops a path that is, or holds, a folder with the user's files or one other apps share, such as the home folder, `~/Downloads` or `~/Library/Caches`. A `HOMEBREW_CACHE=~/Downloads` cannot make Reclaim offer `~/Downloads`, and the items inside a shared folder stay listed.

Cleaning, in `catalog.rs`, `crates/core/src/action.rs` and `crates/core/src/tool.rs`:

- `CacheEntry::item` picks the action and the item's "Cleaning" fact in the same `match`, so the fact always says what cleaning does:
  - An entry with no `clean`, or with a `clean` whose tool is `Missing`, gets `ActionKind::Delete` and "Deletes the folder".
  - An entry with a `clean` and an `At` answer gets `ActionKind::RunTool { command, locate }` and "Runs" followed by the command.
  - An entry with a `clean` and a `Failed` answer gets `ActionKind::Unavailable { reason }` and "Cannot be cleaned now". A plan leaves the item out with that reason.
- `CatalogCaches::parse` rejects a `clean` without a `locate`, so every clean command has a tool answer to check against.
- The clean commands are `npm cache clean --force`, `pnpm store prune`, `go clean -cache`, `go clean -modcache` and `uv cache clean`. Each gets 10 minutes (`CLEAN_TIME_LIMIT`).
- `plan` looks for the program again. When the tool is gone since the item was listed, the plan leaves the item out with a reason. It never deletes the folder in the command's place.
- Right before the `lsof` check, `execute` calls `Locate::still_reports`. It asks the tool again with the same `Locate` and the same parsing, and skips the step unless the tool still names the same real folder. A cache moved after launch, such as with `go env -w GOCACHE=...`, is never cleaned unchecked. The step also gets every check a delete gets (see [ADR 0007](0007-safe-action-path.md)).
- `ToolCommand` holds the words of a command. `TryFrom<Vec<String>>` rejects an empty command and a program that is empty or contains `/`. Every `ToolCommand` that exists has passed that check, because building one always goes through `try_from`. The program is a name, and `ToolCommand::find` looks for it in the absolute folders of the user's `PATH`, keeping a regular file with an execute bit. A relative folder such as `.` or `node_modules/.bin` would point into whatever folder Reclaim started in.
- `user_command` builds the `std::process::Command`. It sets the current folder to `/`, so no project's `.npmrc`, `go.mod` or `uv.toml` applies. It clears the environment, sets the user's environment (see [ADR 0013](0013-login-shell-environment.md)), and adds `NO_COLOR=1`, `COREPACK_ENABLE_NETWORK=0`, `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` and `GOTOOLCHAIN=local`. The last three keep Corepack and Go from downloading a tool to run the command.
- `process::run` in `crates/core/src/process.rs` is the one place Reclaim starts a program. It sets stdin to null, so a tool cannot wait for an answer. It reads stdout and stderr on their own threads, so a full pipe never blocks the child.
- `Reaped::spawn` starts the child in a new session (`setsid` in `pre_exec`), so it has its own process group and no controlling terminal. `pre_exec` runs in the child between `fork` and `exec`, where only a few system calls are safe, and the compiler cannot check that, so the call is `unsafe`.
- When the time limit passes, `run` sends `SIGTERM` to the group with `rustix::process::kill_process_group`, waits 5 s (`GRACE`), then sends `SIGKILL`. When the command exits, dropping `Reaped` kills whatever it left running in its group. Each output pipe then gets 2 s (`OUTPUT_GRACE`). A pipe that a process outside the group still holds open makes `run` fail with `TimedOut`, so a daemon cannot hang Reclaim.
- A failed command reports its exit status and the last 500 bytes of its stderr, or the status alone when stderr is empty.

## Alternatives considered

- **Default paths only.** Rejected. They miss every cache the user moved with an environment variable or a tool setting.
- **Fall back to the default paths when the tool's folder does not exist.** Rejected. The tool's command cleans the folder the tool names, so a default folder would be measured as one thing and cleaned as another.
- **Run the clean command on a default folder when the tool fails.** Rejected. Reclaim would run the command on a folder it only guessed. The item stays listed as `Unavailable` until the next app run.
- **Do nothing when the tool is missing.** Rejected. Without the tool, its cache folder is leftover data that nothing else will clean. It still regenerates if the tool comes back.
- **Delete every cache folder directly.** Rejected for caches that have an owner with a command. The tool's own command keeps the tool's records right.
- **Run commands through a shell.** Rejected. A shell adds quoting rules and startup files that Reclaim does not control.
- **A clean command for every cache.** Not all tools have a safe one that matches the listed folder.
  - node-gyp, pnpm metadata, Cargo and Playwright have no command that cleans the whole cache.
  - `npx playwright uninstall --all` could download Playwright first. Playwright is medium risk, because tests cannot run until `npx playwright install` runs again.
  - `brew cleanup --prune=all` also removes old installed versions in the Cellar, outside the folder the item shows. Reclaim deletes the folder `brew --cache` reports instead, as Homebrew documents.
  - `corepack cache clean` and `dotnet nuget locals ... --clear` were dropped. Corepack and the two NuGet caches have no `locate` command in the catalog, and a clean command needs one.

## Consequences

- Reclaim asks each tool for its folder once per app run. A tool installed later, or a cache moved later, shows up after a restart. Until then a moved cache shows its old folder, and its clean command is skipped because the tool names another folder.
- A tool that failed to answer leaves its cache listed but not cleanable until the next app run.
- When a tool is installed where the user's `PATH` does not reach, Reclaim takes it for missing and deletes its cache folder instead of running its command. The cache still regenerates.
- Go makes its module folders read-only. A delete that fails with "Permission denied" adds owner read, write and execute permission to the folder and to every folder inside it, then tries once more (`delete` in `action.rs`). Each folder is opened from its parent with `O_NOFOLLOW`, so a link inside never changes a folder outside.
- A background server that a tool leaves in the command's process group, such as a `dotnet` build server, is killed when the command exits. The tool starts a new one on its next run.
- Only the pnpm store that `pnpm store path` reports is listed. Older stores, and the whole store when pnpm is missing, wait for the versions stage.
- A tool's command may keep part of its folder, so it can free less than the folder holds. The plan dialog says so.
- The plan's Action column shows the command, with the program's full path (`StepAction::RunTool.executable`) as a tooltip, so the user sees which binary will run.
