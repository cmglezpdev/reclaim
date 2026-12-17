# 0033. Find the current engine with `docker context inspect`, list it with `docker system df` and `docker image ls`, and never run `orb`

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

On a Mac, Docker runs inside a VM that an engine app manages, such as OrbStack or Docker Desktop. Reclaim must know which engine the `docker` command talks to, and where that engine's VM disk is, so that each object can point at the disk (see [ADR 0031](0031-docker-items-path-and-size.md)). Listing must never start an engine: OrbStack's `orb` command starts OrbStack when it is stopped, and a scan must not boot a VM.

## Decision

The engines are data in `crates/core/catalog/docker.toml` (see [ADR 0011](0011-toml-catalog.md)). Reclaim asks `docker` which socket its current context uses, and matches it against the catalog. It runs no `orb` or `orbctl` command to look. When the current engine answers, `docker system df --verbose --format json` gives every object, and `docker image ls --no-trunc --format json` gives every name of every image. Both run with `--host` set to that engine's socket.

## How it works

The catalog has one `[[engine]]` per engine:

| `name`         | `socket`        | `disk.macos`                                                        | `start`                    |
| -------------- | --------------- | ------------------------------------------------------------------- | -------------------------- |
| OrbStack       | `/.orbstack/`   | `~/Library/Group Containers/HUAQ24HBR6.dev.orbstack/data/data.img`  | `["orb", "start"]`         |
| Docker Desktop | `/.docker/run/` | `~/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw` | `["open", "-a", "Docker"]` |

`Docker::list` in `crates/core/src/docker.rs`:

1. Finds `docker` in the user's `PATH` (see [ADR 0013](0013-login-shell-environment.md)).
2. `Docker::current` runs `docker context inspect --format {{.Endpoints.docker.Host}}` with a 10 s limit (`ASK_TIME_LIMIT`). It keeps a host that starts with `unix://`. When `fs::canonicalize` can follow the socket, only the real path counts, so a link named like one engine's socket that leads to another engine is not taken for it. When the socket leads nowhere, as a stopped engine's link does, the socket's own path and the link's target (`fs::read_link`) count. It picks the first engine whose `socket` text is in one of those paths, and returns it with the host.
3. For each engine with a `disk` for this platform, it reads the disk's size and lists the VM disk item when the file exists or is hidden by macOS.
4. For the current engine only, `usage` runs `docker --host <host> system df --verbose --format json` with a 60 s limit (`LIST_TIME_LIMIT`). `on_host` adds `--host <host>` to every command, so a later `docker context use` cannot change which engine a command talks to. The JSON has `Images`, `Containers`, `Volumes` and `BuildCache` lists, and Docker writes `null` for an empty one. Every value is text, sizes too, such as `1.289GB`.
5. `usage` then runs `docker --host <host> image ls --no-trunc --format json` with the 10 s limit. It prints one JSON object per line, one per tag. `system df` gives each image only its first tag, so Reclaim reads the others here. When this call fails, each image keeps the one name `system df` gave it.
6. `parse_size` reads sizes in decimal units: `B`, `kB`, `MB`, `GB`, `TB` and `PB`. The number can have an exponent, because Go's `%g` prints 999.7 kB at 3 digits as `1e+03kB`. A size it cannot read counts as 0 B.
7. The engine gets a `Status`. `Status` is a Rust enum. Each value is exactly one of its variants, and only `Running` carries the parsed `DiskUsage`, so no code can read the objects of an engine that did not answer. The VM disk's `State` fact follows it:

| `Status`     | When                                                                      | `State` fact                                                      |
| ------------ | ------------------------------------------------------------------------- | ----------------------------------------------------------------- |
| `Running`    | `system df` answered and its JSON parsed                                  | "Running"                                                         |
| `Unreadable` | `system df` failed, but `docker version` answers                          | "Running, but Reclaim could not list what it holds"               |
| `Stopped`    | `system df` failed, and `docker version` does not answer                  | "Not running. Start it to see its images, containers and volumes" |
| `NotCurrent` | The current context talks to another engine, or to one not in the catalog | "Not the current Docker context"                                  |
| `NoDocker`   | `docker` is not in the user's `PATH`                                      | "Reclaim did not find docker in your PATH."                       |

`Unreadable` and `Stopped` also get a `Docker said` fact with the last 300 bytes of Docker's error.

What each object becomes (`objects`):

| Docker object                                                    | Kind                    | Name                                             | Size                                          | Risk     |
| ---------------------------------------------------------------- | ----------------------- | ------------------------------------------------ | --------------------------------------------- | -------- |
| Tagged image                                                     | `docker-image`          | `repository:tag`                                 | `UniqueSize`, what only this image holds      | `Medium` |
| Image with a repository but no tag, such as one pulled by digest | `docker-image`          | Its repository and its short id                  | `UniqueSize`                                  | `Medium` |
| Image that no repository names, which a build left               | `docker-dangling-image` | "Untagged image" and its short id                | `UniqueSize`                                  | `Low`    |
| Container                                                        | `docker-container`      | Its name                                         | `Size`, what it wrote on top of its image     | `Medium` |
| Volume                                                           | `docker-volume`         | Its name, or "Anonymous volume" and its short id | `Size`                                        | `High`   |
| Build cache                                                      | `docker-build-cache`    | Docker build cache                               | Records that are neither `Shared` nor `InUse` | `Low`    |

An image counts as tagged when either listing gives it a tag. When `system df` shows `<none>` but `image ls` has a tag, the image was tagged between the two calls, and its first tag names it.

The build cache leaves out records that a build uses now, because `docker builder prune` keeps them. Their size is the `In use, kept` fact.

Facts include `Used by`, `Created`, `Size with shared layers`, `Tags`, `Status`, `Image`, `Compose project` (from the `com.docker.compose.project` label), and for the build cache `Regenerates`, `In use, kept` and `Entries`. Item dates are Docker's own text, such as "5 weeks ago". `last_change` stays empty.

## Alternatives considered

- **`orb` or `orbctl` to find OrbStack's state.** Rejected. These commands start OrbStack. The `docker` command fails at once when its engine is stopped, so it can tell running from stopped without side effects.
- **Match the socket's own path even when it leads elsewhere.** Rejected after the Copilot review of PR #15. A `~/.docker/run/docker.sock` that links to a Colima socket would count as Docker Desktop, and Colima's objects would hang under the wrong VM disk.
- **Run commands on the current context, without `--host`.** Rejected in the same review. A `docker context use` between the review and a step would send the step to another engine.
- **Names from `system df` alone.** Rejected. It gives each image only its first tag, so an image with two tags would look like one name, and removing that name would only untag it (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).
- **The Docker Engine API on the socket.** Not chosen. It gives sizes in exact bytes, but it needs a socket client in Reclaim. `docker system df` gives every number in one call, rounded to 3 or 4 digits.
- **List Colima and remote daemons.** Not done. Cleaning them frees nothing that Reclaim can measure on this Mac's disk.
- **Use `CreatedAt` as `last_change`.** Rejected. An image's `CreatedAt` is the date it was built upstream, not when it was pulled, so the "Unchanged for at least" filter would mislead.

## Consequences

- On the test Mac, with OrbStack running, the totals matched `docker system df`: 384 MB of containers, and 6.2 GB of volumes against 6.155 GB. The 158 build cache records added up to 27.47 GB against 27.46 GB. The build cache item leaves out the records in use, so it can show less.
- Docker rounds image and volume sizes to 4 digits and container sizes to 3, so a size is exact to about 0.5%.
- `docker version` and `docker context inspect` run on the current context, without `--host`. Only the commands that list or remove name the host.
- With a context on Colima, a remote host or a TCP socket, no engine is current. Only the VM disks of the catalog's engines are listed.
- Docker Desktop is in the catalog but was not installed on the test Mac.
- A new engine is one more `[[engine]]` entry.
