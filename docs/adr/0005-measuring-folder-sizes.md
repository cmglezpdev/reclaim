# 0005. Measure folders with a parallel walk, in apparent size, one item at a time

## Status

Accepted. Landed in PR #2 (CMG-126).

Updated by [ADR 0031](0031-docker-items-path-and-size.md) in PR #15. A missing root that macOS hides counts as unreadable, not empty, and `scan` reports items that carry `Item.size` without walking them.

## Context

Reclaim must show how big each item is, while the user watches. Some items hold hundreds of thousands of files. A size that counts a file twice, follows a link out of the folder, or walks into another disk is wrong in a way the user cannot see.

On APFS, the size of a folder is not what deleting it frees. Clones share disk blocks, and so do hard links. In a manual cleanup before Reclaim existed, worktrees that `du` put at about 130 GB freed only 9 GB.

## Decision

`measure` in `crates/core/src/measure.rs` walks one folder in parallel with the `jwalk` crate and adds up file lengths. `scan` measures items one at a time and reports progress as `ScanEvent` values.

## How it works

- **No symlinks.** The walk uses `follow_links(false)`, so a link counts as itself and never leads out of the folder.
- **No other volumes.** `measure` reads the device id of the root (`MetadataExt::dev`). When the walker lists a folder whose device differs, it clears `read_children`, so the walk never enters it.
- **Hard links once.** A file with `nlink() > 1` counts only the first time its `(dev, ino)` pair appears in a `HashSet`.
- **Apparent size.** `Measurement.size` is the sum of `metadata.len()`, the file lengths. It is not the blocks a file uses.
- **Errors are counted, not fatal.** An entry or folder that cannot be read adds 1 to `Measurement.unreadable`, and the walk goes on. A root that does not exist holds nothing, which is what a prunable worktree needs (PR #10).
- **Metadata on the worker threads.** `process_read_dir` reads each entry's metadata on jwalk's threads and stores it in the entry's `client_state`, so the loop that adds sizes never waits on the disk.
- **Throttled progress.** `on_progress` runs at most every `PROGRESS_INTERVAL`, 100 ms.
- **One item at a time.** `scan` calls `measure` for each item in turn and sends `Progress`, then `Measured`, then one `Finished` at the end. The `measure_items` command forwards each event through a `Channel<ScanEvent>`.

## Alternatives considered

- **Run `du`.** On the same 223 folders, serial `du -sk` took 11.45 s. `measure` took about 5.7 s for 622,529 files and 28.5 GB (PR #2, release build). Two folders were within 0.4% of `du -A`.
- **Measure several items at once.** Rejected. Each walk is already parallel. Running both levels in parallel oversubscribes the CPU and risks deadlocks between nested thread pools.
- **Allocated blocks or the APFS private size.** Postponed. `ATTR_CMNEXT_PRIVATESIZE` from `getattrlist` gives the bytes a file does not share with clones, which is what deleting it frees. Until Reclaim reads it, the UI says "up to" and reports the space it really freed (see [ADR 0009](0009-freed-space-with-statvfs.md)).

## Consequences

- Sizes overstate what a delete frees when the folder holds APFS clones, as .NET `bin` and `obj` folders often do. The details sheet and the catalog notes say so.
- Without Full Disk Access, macOS hides some folders. They show up in `unreadable`, not as an error.
- Each item gets its own set of seen hard links. A file hard-linked into two items counts in both.
- A nested item, such as a `node_modules` inside a repo, is measured twice: once on its own, and once inside its repo. The UI adds up only outermost items (see [ADR 0018](0018-item-nesting.md)).
