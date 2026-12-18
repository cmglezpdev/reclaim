# 0009. Report freed space from the disk's free space, read with `statfs`

## Why

The size Reclaim measures is the apparent size (see [ADR 0005](0005-measuring-folder-sizes.md)). APFS clones, hard links and snapshots mean that deleting a folder can free much less than its size. A cleanup tool that reports the planned size as "freed" tells the user something false.

## Decision

The freed space of a step is the growth in its volume's free space around that step. The plan says "up to" its total. The outcome reports only what the disk gained. When Reclaim cannot read the free space before a step, it skips the step and deletes nothing.

## Rejected

- Report the planned size. It is the apparent size, which overstates what APFS gives back.
- Run `df`. `statfs` is the system call behind `df`, and calling it directly costs no child process.
- `statvfs`. On macOS its block counts are 32-bit, and libc scales them on volumes over about 16 TiB, which makes the before and after reads coarse. `statfs` has 64-bit block counts.

## Limits

- Other programs that write to the disk during a step make the number smaller. So do APFS snapshots that still hold the deleted files.
- A delete whose data a hard link elsewhere keeps reports 0 B freed.
- A tool's clean command counts whatever the disk gained while it ran, also outside the step's folder. For that reason Reclaim deletes Homebrew's download cache instead of running `brew cleanup --prune=all`, which also removes old installed versions outside that folder.
