# 0009. Report freed space from the disk's free space, read with `statfs`

## Status

Accepted. Landed in PR #6 (CMG-127).

Updated by [ADR 0026](0026-remove-worktrees-with-git.md) and [ADR 0034](0034-remove-docker-objects-one-by-one.md). A prunable record reads free space on its repo's volume, and a Docker step on the home folder's volume.

## Context

The size Reclaim measures is an apparent size (see [ADR 0005](0005-measuring-folder-sizes.md)). APFS clones, hard links and snapshots mean that deleting a folder can free much less than its size. A cleanup tool that reports the planned size as "freed" tells the user something false.

## Decision

The freed space of a step is the growth in the volume's free space around that step. The plan says "up to" its total. The outcome reports only what the disk gained.

## How it works

- `MacOs::free_space` in `crates/core/src/platform/macos.rs` calls `rustix::fs::statfs(path)` and returns `f_bavail * f_bsize`, the bytes an unprivileged user can still write.
- `run` in `crates/core/src/action.rs` reads free space on the volume of the step folder's parent, once every re-check has passed, and again after the step. `freed` is `after - before`, and `saturating_sub` makes it 0 when the disk lost space in between.
- If the first read fails, the step is skipped with "Could not read the free space on its disk." and nothing is deleted. If the second read fails, `run` uses the first value again, so the step reports 0 B freed.
- `Outcome.freed` adds up the `freed` of every step that ran. `Outcome.estimated` adds up the sizes those steps held right before they ran, measured again in `execute`, not the plan's sizes (see [ADR 0007](0007-safe-action-path.md)). The UI shows both.
- A step that failed partway still reports what it freed (`StepResult::Failed { error, freed }`).

## Alternatives considered

- **Report the planned size.** Rejected. It is the apparent size, which overstates what APFS gives back.
- **Run `df`.** Not needed. `statfs` is the system call behind `df`, and calling it directly costs no child process. In PR #6, the first version's `statvfs` reads matched `df` to within 4 KB, and the final `statfs` reads matched `df` too.
- **`statvfs`.** The first version of PR #6. On macOS its block counts are 32-bit, and libc scales them on volumes over about 16 TiB, which makes the before and after reads coarse. `statfs` has 64-bit block counts.

## Consequences

- Other programs that write to the disk during a step make the number smaller. So do APFS snapshots that still hold the deleted files.
- A delete whose data a hard link elsewhere keeps reports 0 B freed. The test `reports_freed_space_from_the_disk_not_from_the_plan` covers this case against an estimate of 1000 B.
- A tool's clean command counts whatever the disk gained while it ran, also outside the step's folder. PR #7 first cleaned Homebrew with `brew cleanup --prune=all`, which also removes old installed versions in the Cellar, outside the folder the item shows. It now deletes the folder that `brew --cache` reports instead (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).
