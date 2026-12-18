# 0005. Measure folders with a parallel walk, in apparent size, one item at a time

## Why

Reclaim shows how big each item is while the user watches, and some items hold hundreds of thousands of files. A size that counts a file twice, follows a link out of the folder, or walks into another disk is wrong in a way the user cannot see. On APFS, a folder's size is also not what deleting it frees, because clones and hard links share disk blocks. In a manual cleanup before Reclaim existed, worktrees that `du` put at about 130 GB freed only 9 GB.

## Decision

Reclaim walks each folder in parallel and adds up file lengths, the apparent size. The walk never follows a link, never enters another volume, and counts a hard-linked file once. Items are measured one at a time. An item inside another is measured once, and its size is added to the outer item.

An entry that Reclaim cannot read is counted, not fatal. Without Full Disk Access, macOS hides some folders, and they show as unreadable, not as an error. A missing folder that macOS may hide counts as unreadable, not as empty.

The apparent size can overstate what a delete frees. So the plan says "up to", and the outcome reports what the disk gained (see [ADR 0009](0009-freed-space-with-statvfs.md)).

## Rejected

- Run `du`. On the same 223 folders, serial `du -sk` took 11.45 s. The parallel walk took about 5.7 s for 622,529 files and 28.5 GB.
- Measure several items at once. Each walk is already parallel. Running both levels in parallel oversubscribes the CPU and risks deadlocks between nested thread pools.
- Allocated blocks or the APFS private size. Postponed. The private size is the bytes a file does not share with clones, which is what deleting it frees.

## Limits

- Sizes overstate what a delete frees when a folder holds APFS clones, as .NET `bin` and `obj` folders often do.
- Each walk has its own set of seen hard links. A file hard-linked into two items that do not nest counts in both.
- A nested item's size is also part of its outer item's size. Totals add up only outermost items (see [ADR 0018](0018-item-nesting.md)).
