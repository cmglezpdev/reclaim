# 0033. Find the current engine with `docker context inspect`, list it with `docker system df` and `docker image ls`, and never run `orb`

## Why

On a Mac, Docker runs inside a VM that an engine app manages, such as OrbStack or Docker Desktop. Images, containers, volumes and build cache are not folders on the Mac. They live inside the VM's disk, which is one large sparse file. Reclaim must know which engine the `docker` command talks to and where that engine's disk is. Listing must never start an engine, because a scan must not boot a VM.

## Decision

- Reclaim asks `docker` which socket its current context uses and matches it against the engine catalog. When the socket is a link, only its real path counts.
- Reclaim never runs `orb` or `orbctl` to look. `docker` fails at once when its engine is stopped, so it tells running from stopped with no side effects.
- Every command that lists or removes names the engine's socket with `--host`.
- Image names come from `docker image ls`, which gives every tag.
- A Docker item's path is its engine's VM disk, because that is where its bytes are on the Mac. The objects hang under the disk, so sums never count them twice.
- The disk's size is the blocks the sparse file really uses, not its length. OrbStack's `data.img` reports a length of 8 TB.
- A disk that macOS hides without Full Disk Access shows as unreadable, with a hint to grant access. It never shows as 0 B, because the user would read 0 B as empty.
- The build cache item leaves out records a build uses now, because `docker builder prune` keeps them.

## Rejected

- `orb` or `orbctl` to find OrbStack's state. They start OrbStack.
- Matching the socket link's own path. A `~/.docker/run/docker.sock` that links to Colima would count as Docker Desktop, and Colima's objects would hang under the wrong VM disk.
- Running commands on the current context without `--host`. A `docker context use` between the review and a step would send the step to another engine.
- Names from `docker system df` alone. It gives each image only its first tag, and removing that name would only untag the image ([ADR 0034](0034-remove-docker-objects-one-by-one.md)).
- A Docker item with no path. Making the path optional would touch every kind of item for one section.
- The Docker Engine API on the socket. It gives exact bytes but needs a socket client in Reclaim. The CLI's rounding, about 0.5%, is accepted.
- Listing Colima and remote daemons. Cleaning them frees nothing Reclaim can measure on this Mac's disk.
- An image's `CreatedAt` as its last change. It is the date the image was built upstream, not pulled, so the "Unchanged for at least" filter would mislead.

## Limits

- A size Docker prints as `N/A` reads as 0 B. Showing it as unknown needs a third size state through the scan, the bindings and the UI.
- With a context on Colima, a remote host or a TCP socket, no engine is current. Reclaim lists only the VM disks of the catalog's engines.
