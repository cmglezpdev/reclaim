# 0032. List Docker once per search, on a thread of its own, not as a `Provider`

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

A `Provider` lists items without walking folders, and `Registry::items` and `Registry::find` call every provider each time (see [ADR 0016](0016-discovery-cache-and-confirm.md)). Commands such as `reveal_item`, `plan_actions` and `execute_plan` call `find` for each id. Docker answers through the `docker` command, and the call that gives per-object sizes is slow. On the test Mac in PR #15, with 19 images, 3 containers, 32 volumes and 158 build cache records:

| Command                                    | Time   |
| ------------------------------------------ | ------ |
| `docker system df --verbose --format json` | 2.03 s |
| `docker system df --format json`           | 0.53 s |
| `docker ps -a -s --format json`            | 0.02 s |
| `docker info`                              | 0.22 s |

The verbose call costs about 2 s because Docker adds up every volume. As a provider, it would run on every lookup.

## Decision

`Docker` in `crates/core/src/docker.rs` is wired into the `Registry` like `Discovery`. `Registry::discover` lists Docker on a second thread while it searches the home folder, and keeps the result. A plan asks Docker again, and so does each Docker step right before it runs.

## How it works

- `Registry` holds `docker: Docker` and `in_docker: RwLock<Vec<Item>>`. `Registry::new` sets `Docker::none()`, which lists nothing and never runs `docker`. `Registry::with_docker(docker)` takes the registry by value and returns it with an engine list. `Registry::with_defaults` uses `Docker::builtin()`.
- `Registry::discover` runs `Docker::list` and `Discovery::discover` at the same time inside `thread::scope`, then stores both results. `thread::scope` lets the second thread borrow the registry, because Rust knows the thread ends before `discover` returns. A search that starts while another runs waits for it on the `searching` lock and keeps its result.
- `Docker::list` runs `docker system df --verbose --format json` and then `docker image ls --no-trunc --format json`, both on the current engine (see [ADR 0033](0033-docker-engine-and-listing.md)).
- `Registry::items` appends what Docker held at the last search, after `link_parents`. Docker objects already carry their `parent` (see [ADR 0031](0031-docker-items-path-and-size.md)).
- `Registry::find` returns a Docker item when the last search listed it. It does not ask Docker.
- `Registry::removals` asks Docker again through `Docker::cleanings`, so a plan never trusts the stored list. `docker_changed` in `crates/core/src/action.rs` calls it once more right before each Docker step (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).

## Alternatives considered

- **A `Provider`.** Rejected for the time it adds to every `find`.
- **`docker system df` without `--verbose`.** Rejected. It gives totals per type, not one size per volume, and Reclaim lists each object.
- **`docker ps -a -s` and other fast calls per type.** Not chosen. One verbose call gives sizes, usage, state and labels for all four types.

## Consequences

- `Registry::discover` took 2.55 s on the test Mac, with the home search and Docker running side by side. In the last review round of PR #15, `docker system df --verbose` took 0.5 to 0.9 s and the whole `discover` 3.2 s. The home search is the slow part.
- `list_items` returns only when Docker has answered too. A hung engine holds up every section, not only Docker, for up to the 60 s limit of `system df` plus the 10 s limits of the quick questions. The Copilot review of PR #15 asked to show the folder items first. That changes the scan flow in the UI, so it was left for a later PR, which would list Docker through a command of its own, as `inspect_items` does (see [ADR 0025](0025-background-inspection.md)).
- `plan` of 2 images, which asks Docker again, took 0.67 s.
- Docker's list is as old as the last **Rescan**. A container started since then still shows as stopped until the plan asks again.
