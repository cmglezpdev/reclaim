# 0035. Start a stopped engine only when the user clicks Start, through a command of its own

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

When the Docker engine is stopped, `docker` cannot say what it holds, and Reclaim lists only the VM disk (see [ADR 0033](0033-docker-engine-and-listing.md)). The user may want to see the objects. Starting an engine boots a VM, uses memory, and can take a minute, so a scan must never do it on its own. Starting is also not a cleanup: it frees nothing and deletes nothing.

## Decision

The VM disk of a stopped engine offers `ActionKind::Start { command }` with the catalog's `start` command. The details sheet shows a **Start** button that names the command. A separate Tauri command, `start_engine`, runs it and waits until Docker answers. It stays out of plans and the history.

## How it works

- `vm_disk` in `crates/core/src/docker.rs` adds `ActionKind::Start { command }`, with the engine's `start` command, only when the engine is the current one and `docker system df` failed. A running engine, an engine that is not current, and a Mac without `docker` get no Start.
- `start_engine(id)` in `src-tauri/src/lib.rs` calls `Registry::start`. It finds the item with `Registry::find`, takes the command from its `Start` action, and calls `docker::start`.
- `docker::start` finds the program in the user's `PATH` and runs it with a 120 s limit (`START_TIME_LIMIT`): `orb start` for OrbStack, `open -a Docker` for Docker Desktop. It then runs `docker version --format {{.Server.Version}}` once a second, each with a 10 s limit, until it succeeds. After 90 s (`ANSWER_WAIT`) it fails with "Docker did not answer within 90 seconds. Rescan in a moment."
- `src/components/item-details.tsx` shows **Start** and the text "Reclaim never starts it on its own. Start runs `<command>` and waits until Docker answers, which can take a minute." On success, `src/App.tsx` closes the sheet and rescans.
- `cleanable` in `src/lib/items.ts` does not count `start` as a way to clean, so the selection tray and **Clean** ignore it.

## Alternatives considered

- **Start the engine during the scan.** Rejected. A scan must not boot a VM the user stopped.
- **A plan step that starts the engine.** Rejected. Plans clean and record. A start frees nothing, so it would add a history line about nothing.
- **Return as soon as the start command exits.** Rejected. `open -a Docker` returns at once, and the engine answers seconds later. The rescan would still find it stopped.

## Consequences

- Tests use a fake `docker` and `orb`. They check that listing never runs the start command and that `Registry::start` runs it. The 90 s limit has no test.
- Reclaim never stops an engine.
