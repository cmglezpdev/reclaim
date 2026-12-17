# 0013. Run tools with the environment of the user's login shell

## Status

Accepted. Landed in PR #7 (CMG-128).

## Context

An app opened from the Finder gets a minimal `PATH`. Tools that version managers such as fnm or nvm install are not on it, because those managers set up `PATH` in `.zshrc`. Settings such as `GOCACHE` or `CARGO_HOME` often live in the same file. npm starts with `#!/usr/bin/env node`, so it fails when `node` is not on the `PATH` it runs with.

## Decision

`Platform::user_env` returns the environment a terminal would have. On macOS, Reclaim asks the user's interactive login shell for its environment once, and adds the usual tool folders to the end of `PATH`. Every tool, `git`, `gh`, `az`, `ssh` and `docker` call runs with this environment, and catalog paths read `$VAR` from it.

## How it works

`MacOs::user_env` and `shell_env` in `crates/core/src/platform/macos.rs`:

- Run `$SHELL -l -i -c 'printf %s __RECLAIM_ENV__; exec /usr/bin/env -0'`, or `/bin/zsh` when `SHELL` is not set. `-l` reads the login files and `-i` reads `.zshrc`. The run goes through `process::run` with a 10 s limit (`SHELL_TIME_LIMIT`).
- Start the shell in `/` (`current_dir("/")`). A direnv `.envrc` or fnm `--use-on-cd` then loads no project's settings into the environment that every tool command gets.
- `process::run` starts the shell in a new session, with no controlling terminal (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)). An interactive shell that has a terminal reads from it and sets it up. When Reclaim ran from a terminal, the shell stopped on the terminal and hit its limit. Listing took 10.16 s before this change and 0.41 s after (PR #7).
- Skip everything before the `__RECLAIM_ENV__` marker, which drops whatever the startup files print. The marker is `ENV_MARKER`.
- Split the rest on NUL bytes, because `env -0` ends each `NAME=value` with one. Values may contain new lines.
- Keep the result only when the shell exits with success and the result has a `PATH`. Otherwise fall back to Reclaim's own environment (`env::vars_os`).
- Append each folder of `TOOL_DIRS` that `PATH` lacks: `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/local/share/dotnet`, `/usr/local/go/bin`, `~/.cargo/bin`, `~/.local/bin`, `~/Library/pnpm`, `~/Library/pnpm/bin` and `~/go/bin`.
- Store the result in a `OnceLock`, so the shell runs once per app run.

## Alternatives considered

- **Reclaim's own environment.** Rejected. From the Finder it lacks the user's tools.
- **A fixed list of tool folders only.** Rejected. It misses version managers that set `PATH` in `.zshrc`, and it misses `GOCACHE`, `CARGO_HOME` and similar settings.
- **A login shell without `-i`.** Rejected. zsh reads `.zshrc` only for interactive shells, and that is where fnm and nvm set up `PATH`.

## Consequences

- The first listing takes about 0.4 s longer, so `list_items` runs off the main thread.
- A `.zshrc` that hangs hits the 10 s limit, and Reclaim falls back to its own environment plus the tool folders. So does a `.zshrc` that starts a daemon outside the shell's process group that keeps the shell's output open for more than 2 s after it exits.
- Each launch runs `.zshrc` once. With fnm, that leaves one more fnm multishell link per launch. If fnm removes that link before the user cleans, the plan reports `npm` missing and leaves its cache out.
- A change to `.zshrc` applies after Reclaim restarts.
- PR #7 checked this under `env -i HOME SHELL PATH=/usr/bin:/bin:/usr/sbin:/sbin`, which mimics a Finder launch. All 13 caches on that Mac resolved, npm through fnm included, in 388 ms.
