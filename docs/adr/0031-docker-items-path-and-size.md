# 0031. A Docker item's `path` is the VM disk that holds its bytes, and its size comes from its source in `Item.size`

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

Docker images, containers, volumes and build cache are not folders on the Mac. OrbStack and Docker Desktop keep them inside a Linux VM, whose disk is one large file. `Item` was built around folders: `ItemId` is `kind:path`, and the scan walks `path` to get a size (see [ADR 0003](0003-one-generic-item.md) and [ADR 0005](0005-measuring-folder-sizes.md)). Walking the VM disk gives nothing useful per object, and its file length is not what it takes on disk.

## Decision

`Item.path` keeps one meaning: where the item's bytes are on the Mac. For a Docker object that is the VM disk file. A new field, `Item.size: Option<Bytes>`, carries the size when the source knows it better than a walk of `path`. Docker objects get ids from their Docker name with `ItemId::named(kind, name)`.

## How it works

- `Item.size` in `crates/core/src/item.rs` is `None` for every folder item. `scan` in `crates/core/src/measure.rs` first sends `ScanEvent::Measured` with that size, `files: 0` and `unreadable: 0`, for every item that has one. Then it walks the others one at a time, as before. Docker sizes show before folder measuring ends.
- `ItemId::named(kind, key)` gives `kind:key`, such as `docker-volume:pgdata` or `docker-build-cache:all`. The key is an image's `repository:tag`, or its id when it has no tag, a container's id, a volume's name, and `all` for the build cache. The id does not name the engine. The step's identity does (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).
- Each Docker object has `path` set to its engine's VM disk, and `parent` set to the VM disk item when the disk's size is known. Sums count only outermost items (see [ADR 0018](0018-item-nesting.md)), so an object never counts twice. `Item.group` is `Images`, `Containers`, `Volumes` or `Build cache`.
- The VM disk item (`docker-vm-disk`) takes its size from `fs::symlink_metadata(disk)` as `blocks() * 512`, the blocks the sparse file really uses. Its length is much larger: OrbStack's `data.img` reports 8 TB.
- OrbStack's disk is in `~/Library/Group Containers/HUAQ24HBR6.dev.orbstack/`, which macOS protects. Without Full Disk Access, `stat` on the file answers "not found" (`ENOENT`), and listing its folder answers "permission denied" (`EPERM`). `measure::hidden(path)` returns true when `fs::read_dir` on the parent fails with `PermissionDenied`. Then:
  - `Docker::list` still lists the VM disk, with no size and the fact "Reclaim cannot read it. Give Reclaim Full Disk Access in System Settings".
  - `measure` counts a missing root as unreadable instead of empty, when `hidden` says so.
  - `src/components/size-cell.tsx` shows **Unreadable**, not 0 B, for a finished measurement with size 0 and at least one unreadable entry.
- The details sheet (`src/components/item-details.tsx`) hides the **Files** and **Unreadable** rows and the note about cloned files for items with a size.

## Alternatives considered

- **A Docker item with no path.** Rejected. `Item.path` is required, and making it optional would touch every kind of item for one section. The VM disk is a true answer to where the bytes are.
- **The VM disk's length.** Rejected. A sparse file's length is its largest possible size, not what it takes.
- **Show a hidden disk as 0 B.** Rejected. The user would read it as empty.

## Consequences

- Docker sizes are Docker's own, rounded to 3 or 4 digits in decimal units (see [ADR 0033](0033-docker-engine-and-listing.md)).
- A size that Docker cannot tell, such as `N/A`, reads as 0 B. The Copilot review of PR #15 asked to show it as unknown. That needs a third state for `Item.size`, which today is "known" or "walk the path", and the change goes through the scan, the bindings and the UI. It was left for a later PR. On the test Mac, none of 19 images, 3 containers and 32 volumes had a size that was not a number.
- In the Docker section, the objects hang under the VM disk, and the section total is the disk's size.
- When the VM disk is unreadable, its objects have no parent and are summed on their own.
- If an engine moves its disk, its objects still show, without a parent.
