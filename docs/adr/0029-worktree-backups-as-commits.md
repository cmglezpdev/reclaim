# 0029. Back up a worktree as a commit under `refs/reclaim/backups`, built with an index of its own

## Why

A worktree that is not safe to delete can still be removed ([ADR 0027](0027-removal-policy-by-verdict.md)). It may hold uncommitted changes, new files and commits that were never pushed, and `git worktree remove --force` deletes the changes and the files. Reclaim must save them first, in a form git can restore. It must not touch what the user sees in the repo: the branch, the staged changes and the stash list.

## Decision

Before it removes such a worktree, Reclaim saves the worktree's files as a commit on top of its checked-out commit. A ref of Reclaim's own, under `refs/reclaim/backups/`, points at that commit. Reclaim builds the commit with a temporary index that starts as a copy of the worktree's own index. Git then hashes only what changed, and the worktree's own index stays as it was.

The backup's parent is the checked-out commit, so the ref also keeps unpushed commits after the branch is deleted. Reclaim never deletes a backup ref, and a plain `git push` does not send it.

When the backup fails, the removal is skipped. A worktree whose repo config names its own filters is kept out of the plan, because `git add` would run them.

The restore command makes the branch again when the user deleted it after the merge. The plan dialog shows the command after the run, and the history keeps it.

## Rejected

- `git stash`. It changes the user's stash list, and a later `git stash drop` or `git stash clear` can lose the backup.
- A commit on the worktree's branch. It changes the user's branch and index.
- Starting the temporary index from `git read-tree HEAD`. Git then hashed every file of the worktree. It stays as the fallback when the copy fails.
- Backing up a worktree whose repo names its own filters. Reclaim never runs a program that a repo's config names.
- A Restore button. The restore command in the dialog and the history is enough.

## Limits

- Ignored files are not saved. The plan names them ([ADR 0030](0030-warn-about-ignored-files.md)).
- Untracked files are copied into the repo's objects, so a large untracked file still takes space after the removal. Freed space is read from the disk ([ADR 0009](0009-freed-space-with-statvfs.md)), so the number shows it.
- Staged changes come back unstaged.
