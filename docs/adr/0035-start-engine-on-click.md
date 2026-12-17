# 0035. Start a stopped engine only when the user clicks Start, through a command of its own

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

When the Docker engine is stopped, `docker` cannot say what it holds, and Reclaim lists only the VM disk (see [ADR 0033](0033-docker-engine-and-listing.md)). The user may want to see the objects. Starting an engine boots a VM, uses memory, and can take a minute, so a scan must never do it on its own. Starting is also not a cleanup: it frees nothing and deletes nothing.

## Decision

The VM disk of a stopped engine offers `ActionKind::Start { command }` with the catalog's `start` command. The details sheet shows a **Start** button that names the command. A separate Tauri command, `start_engine`, runs it and waits until Docker answers. It stays out of plans and the history.

## How it works

- `vm_disk` in `crates/core/src/docker.rs` adds `ActionKind::Start { command }`, with the engine's `start` command, only for `Status::Stopped`. That status means the engine is the current one, `docker system df` failed, and `docker version` does not answer either. A running engine, an engine that answers but whose list Reclaim could not read (`Status::Unreadable`), an engine that is not current, and a Mac without `docker` get no Start (see [ADR 0033](0033-docker-engine-and-listing.md)).
- `start_engine(id)` in `src-tauri/src/lib.rs` calls `Registry::start`. It finds the item with `Registry::find`, takes the command from its `Start` action, and calls `docker::start`. When Docker answers, `Registry::start` waits for a search that is still running. `drop(self.searching.lock())` takes the `searching` lock and lets go of it at once. A Rust `Mutex` lets one thread hold it at a time, so taking it waits until the running search ends. That search may have listed the engine as stopped, and the rescan that follows the start then begins a new search instead of joining it.
- `docker::start` finds the program in the user's `PATH` and runs it with a 120 s limit (`START_TIME_LIMIT`): `orb start` for OrbStack, `open -a Docker` for Docker Desktop. It then runs `docker version --format {{.Server.Version}}` once a second, each with a 10 s limit, until it succeeds. After 90 s (`ANSWER_WAIT`) it fails with "Docker did not answer within 90 seconds. Rescan in a moment."
- `src/components/item-details.tsx` shows **Start** and the text "Reclaim never starts it on its own. Start runs `<command>` and waits until Docker answers, which can take a minute." On success, `src/App.tsx` closes the sheet if it still shows that item, because the user may have opened another one while the engine started, and then rescans.
- `cleanable` in `src/lib/items.ts` does not count `start` as a way to clean, so the selection tray and **Clean** ignore it.

## Alternatives considered

- **Start the engine during the scan.** Rejected. A scan must not boot a VM the user stopped.
- **A plan step that starts the engine.** Rejected. Plans clean and record. A start frees nothing, so it would add a history line about nothing.
- **Return as soon as the start command exits.** Rejected. `open -a Docker` returns at once, and the engine answers seconds later. The rescan would still find it stopped.
- **Rescan right after Docker answers, without waiting for a running search.** Rejected after the Copilot review of PR #15. `Registry::discover` joins a search that is already running, so the rescan would keep that search's Docker list, made while the engine was stopped.

## Consequences

- Tests use a fake `docker` and `orb`. `a_stopped_engine_shows_only_its_vm_disk_and_is_never_started_by_listing` checks that listing never runs the start command, `starts_the_engine_only_when_asked_and_waits_for_docker` that `Registry::start` runs it, and `an_engine_that_answers_but_cannot_be_read_is_not_offered_a_start` that an unreadable engine gets no Start. The 90 s limit and the wait for a running search have no test.
- `process::run` kills the command's process group when the command exits. OrbStack and OrbStack Helper run with parent process 1 in groups of their own, so that kill does not stop the engine.
- Reclaim never stops an engine.
