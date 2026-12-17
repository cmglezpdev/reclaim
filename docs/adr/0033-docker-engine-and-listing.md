# 0033. Find the current engine with `docker context inspect` and list it with one `docker system df` call, never with `orb`

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

On a Mac, Docker runs inside a VM that an engine app manages, such as OrbStack or Docker Desktop. Reclaim must know which engine the `docker` command talks to, and where that engine's VM disk is, so that each object can point at the disk (see [ADR 0031](0031-docker-items-path-and-size.md)). Listing must never start an engine: OrbStack's `orb` command starts OrbStack when it is stopped, and a scan must not boot a VM.

## Decision

The engines are data in `crates/core/catalog/docker.toml` (see [ADR 0011](0011-toml-catalog.md)). Reclaim asks `docker` which socket its current context uses, and matches it against the catalog. It runs no `orb` or `orbctl` command to look. When the current engine answers, one `docker system df --verbose --format json` call gives every object.

## How it works

The catalog has one `[[engine]]` per engine:

| `name`         | `socket`        | `disk.macos`                                                        | `start`                    |
| -------------- | --------------- | ------------------------------------------------------------------- | -------------------------- |
| OrbStack       | `/.orbstack/`   | `~/Library/Group Containers/HUAQ24HBR6.dev.orbstack/data/data.img`  | `["orb", "start"]`         |
| Docker Desktop | `/.docker/run/` | `~/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw` | `["open", "-a", "Docker"]` |

`Docker::list` in `crates/core/src/docker.rs`:

1. Finds `docker` in the user's `PATH` (see [ADR 0013](0013-login-shell-environment.md)).
2. `Docker::current` runs `docker context inspect --format {{.Endpoints.docker.Host}}` with a 10 s limit (`ASK_TIME_LIMIT`). It keeps a host that starts with `unix://`, follows the socket with `fs::canonicalize` when it is a link, as `/var/run/docker.sock` often is, and picks the first engine whose `socket` text is in either path.
3. For each engine with a `disk` for this platform, it reads the disk's size and lists the VM disk item when the file exists or is hidden by macOS.
4. For the current engine only, `usage` runs `docker system df --verbose --format json` with a 60 s limit (`LIST_TIME_LIMIT`). The JSON has `Images`, `Containers`, `Volumes` and `BuildCache` lists, and Docker writes `null` for an empty one. Every value is text, sizes too, such as `1.289GB`. `parse_size` reads them in decimal units: `B`, `kB`, `MB`, `GB`, `TB` and `PB`.
5. The VM disk's `State` fact is `Running`, "Not running. Start it to see its images, containers and volumes", "Not the current Docker context", or "Reclaim did not find docker in your PATH." A stopped engine also gets a `Docker said` fact with the end of Docker's error.

What each object becomes (`objects`):

| Docker object  | Kind                    | Name                                             | Size                                      | Risk     |
| -------------- | ----------------------- | ------------------------------------------------ | ----------------------------------------- | -------- |
| Tagged image   | `docker-image`          | `repository:tag`                                 | `UniqueSize`, what only this image holds  | `Medium` |
| Untagged image | `docker-dangling-image` | "Untagged image" and its short id                | `UniqueSize`                              | `Low`    |
| Container      | `docker-container`      | Its name                                         | `Size`, what it wrote on top of its image | `Medium` |
| Volume         | `docker-volume`         | Its name, or "Anonymous volume" and its short id | `Size`                                    | `High`   |
| Build cache    | `docker-build-cache`    | Docker build cache                               | Sum of records that are not `Shared`      | `Low`    |

Facts include `Used by`, `Created`, `Size with shared layers`, `Status`, `Image`, `Compose project` (from the `com.docker.compose.project` label), and for the build cache `In use, kept` and `Entries`. Item dates are Docker's own text, such as "5 weeks ago". `last_change` stays empty.

## Alternatives considered

- **`orb` or `orbctl` to find OrbStack's state.** Rejected. These commands start OrbStack. The `docker` command fails at once when its engine is stopped, so it can tell running from stopped without side effects.
- **The Docker Engine API on the socket.** Not chosen. It gives sizes in exact bytes, but it needs a socket client in Reclaim. `docker system df` gives every number in one call, at about 0.05% precision.
- **List Colima and remote daemons.** Not done. Cleaning them frees nothing that Reclaim can measure on this Mac's disk.
- **Use `CreatedAt` as `last_change`.** Rejected. An image's `CreatedAt` is the date it was built upstream, not when it was pulled, so the "Unchanged for at least" filter would mislead.

## Consequences

- On the test Mac, with OrbStack running, the totals matched `docker system df`: build cache 27.47 GB against 27.46 GB, 384 MB of containers, and 6.2 GB of volumes against 6.155 GB.
- Docker rounds sizes to 4 digits, so each size is exact to about 0.05%.
- With a context on Colima, a remote host or a TCP socket, no engine is current. Only the VM disks of the catalog's engines are listed.
- Docker Desktop is in the catalog but was not installed on the test Mac.
- A new engine is one more `[[engine]]` entry.
