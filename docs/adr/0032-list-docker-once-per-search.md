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

`Docker` in `crates/core/src/docker.rs` is wired into the `Registry` like `Discovery`. `Registry::discover` lists Docker on a second thread while it searches the home folder, and keeps the result. Plans ask Docker again.

## How it works

- `Registry` holds `docker: Docker` and `in_docker: RwLock<Vec<Item>>`. `Registry::new` sets `Docker::none()`, which lists nothing and never runs `docker`. `Registry::with_docker(docker)` takes the registry by value and returns it with an engine list. `Registry::with_defaults` uses `Docker::builtin()`.
- `Registry::discover` runs `Docker::list` and `Discovery::discover` at the same time inside `thread::scope`, then stores both results.
- `Registry::items` appends what Docker held at the last search, after `link_parents`. Docker objects already carry their `parent` (see [ADR 0031](0031-docker-items-path-and-size.md)).
- `Registry::find` returns a Docker item when the last search listed it. It does not ask Docker.
- `Registry::removals` asks Docker again through `Docker::cleanings`, so a plan never trusts the stored list (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).

## Alternatives considered

- **A `Provider`.** Rejected for the time it adds to every `find`.
- **`docker system df` without `--verbose`.** Rejected. It gives totals per type, not one size per volume, and Reclaim lists each object.
- **`docker ps -a -s` and other fast calls per type.** Not chosen. One verbose call gives sizes, usage, state and labels for all four types.

## Consequences

- `Registry::discover` took 2.55 s on the test Mac, with the home search and Docker running side by side.
- `plan` of 2 images, which asks Docker again, took 0.67 s.
- Docker's list is as old as the last **Rescan**. A container started since then still shows as stopped until the plan asks again.
