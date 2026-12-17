# 0005. Measure folders with a parallel walk, in apparent size, one item at a time

## Status

Accepted. Landed in PR #2 (CMG-126). PR #9 measures an item inside another first, and the outer item reuses that size.

Updated by [ADR 0031](0031-docker-items-path-and-size.md) in PR #15. A missing root that macOS hides counts as unreadable, not empty, and `scan` reports items that carry `Item.size` without walking them.

Updated by [ADR 0037](0037-only-the-newest-scan-runs.md) in PR #18. A scan stops when its callback returns `Break`, and the progress check runs before each entry.

## Context

Reclaim must show how big each item is, while the user watches. Some items hold hundreds of thousands of files. A size that counts a file twice, follows a link out of the folder, or walks into another disk is wrong in a way the user cannot see.

On APFS, the size of a folder is not what deleting it frees. Clones share disk blocks, and so do hard links. In a manual cleanup before Reclaim existed, worktrees that `du` put at about 130 GB freed only 9 GB.

## Decision

`measure` in `crates/core/src/measure.rs` walks one folder in parallel with the `jwalk` crate and adds up file lengths. `scan` measures items one at a time and reports progress as `ScanEvent` values.

## How it works

- **No symlinks.** The walk uses `follow_links(false)`, so a link counts as itself and never leads out of the folder.
- **No other volumes.** `measure` reads the device id of the root (`MetadataExt::dev`). When the walker lists a folder whose device differs, it clears `read_children`, so the walk never enters it. It counts that folder in `Measurement.other_volumes`, which the cleanup path uses to skip the folder (PR #6, see [ADR 0007](0007-safe-action-path.md)).
- **Hard links once.** A file with `nlink() > 1` counts only the first time its `(dev, ino)` pair appears in a `HashSet`.
- **Apparent size.** `Measurement.size` is the sum of `metadata.len()`, the file lengths. It is not the blocks a file uses.
- **Errors are counted, not fatal.** An entry or folder that cannot be read adds 1 to `Measurement.unreadable`, and the walk goes on. A root that does not exist holds nothing, which is what a prunable worktree needs (PR #10). A missing root counts as unreadable instead when `hidden` says macOS may hide it, because its parent folder refuses to be listed (PR #15).
- **Metadata on the worker threads.** `process_read_dir` reads each entry's metadata on jwalk's threads and stores it in the entry's `client_state`, so the loop that adds sizes never waits on the disk.
- **Throttled progress.** `on_progress` runs at most every `PROGRESS_INTERVAL`, 100 ms. The walk checks the clock before every entry, so a walk through folders or unreadable entries alone still reports (PR #18).
- **One item at a time.** `scan` first sends `Measured` for each item that carries `Item.size`, without a walk. Then it measures the other items one at a time, deepest path first, and sends `Progress`, then `Measured` for each. One `Finished` comes at the end. The `measure_items` command forwards each event through a `Channel<ScanEvent>`.
- **Inner items once.** An item inside another, such as a `node_modules` inside a repo, is measured first. The outer walk then adds the inner item's `Measurement` and leaves that folder out (`children.retain` in `process_read_dir`), so it reads each file once (PR #9). An inner walk that met a file with more than one link is not reused. The outer walk reads that folder again, so a file linked from both sides still counts once.
- **Stopping.** The callbacks of `scan` and `measure` return `ControlFlow<()>`, a standard Rust enum whose `Break` case means stop. `measure_items` stops a scan once a newer one starts (PR #18, see [ADR 0037](0037-only-the-newest-scan-runs.md)).

## Alternatives considered

- **Run `du`.** On the same 223 folders, serial `du -sk` took 11.45 s. `measure` took about 5.7 s for 622,529 files and 28.5 GB (PR #2, release build). Two folders were within 0.4% of `du -A`.
- **Measure several items at once.** Rejected. Each walk is already parallel. Running both levels in parallel oversubscribes the CPU and risks deadlocks between nested thread pools.
- **Allocated blocks or the APFS private size.** Postponed. `ATTR_CMNEXT_PRIVATESIZE` from `getattrlist` gives the bytes a file does not share with clones, which is what deleting it frees. Until Reclaim reads it, the UI says "up to" and reports the space it really freed (see [ADR 0009](0009-freed-space-with-statvfs.md)).

## Consequences

- Sizes overstate what a delete frees when the folder holds APFS clones, as .NET `bin` and `obj` folders often do. The details sheet and the catalog notes say so.
- Without Full Disk Access, macOS hides some folders. They show up in `unreadable`, not as an error.
- Each walk has its own set of seen hard links. A file hard-linked into two items that do not nest counts in both.
- A nested item's size is also part of its outer item's size. The UI adds up only outermost items (see [ADR 0018](0018-item-nesting.md)).
- `plan` and `execute` measure each item without `Item.size` on its own, with `measure_whole`, which runs `measure` to the end with no progress reports (see [ADR 0007](0007-safe-action-path.md)).
