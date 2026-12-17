# 0029. Back up a worktree as a commit under `refs/reclaim/backups`, built with an index of its own

## Status

Accepted. Landed in PR #13 (CMG-133).

## Context

A worktree that is not safe to delete can still be removed (see [ADR 0027](0027-removal-policy-by-verdict.md)). It may hold uncommitted changes, new files, and commits that were never pushed. `git worktree remove --force` deletes the changes and the files. Reclaim must save them first, in a form git can restore, without touching what the user sees in the repo: the branch, the staged changes and the stash list.

## Decision

Before it removes such a worktree, Reclaim saves the worktree's files in a commit on top of its checked-out commit, and points a ref of its own at that commit: `refs/reclaim/backups/<folder>/<YYYY-MM-DD-HHMMSS>-<short commit>`. It builds the commit with a temporary index, so the worktree's own index stays as it was. When the backup fails, the step is skipped. When the repo's own config names git filters, the plan leaves the worktree out, because the backup would run them.

## How it works

`removal::back_up` in `crates/core/src/removal.rs` runs these steps in the worktree. Each git command goes through `Git::run` with a 10 min limit (`TIME_LIMIT`).

1. It names a temporary index, `reclaim-backup-index`, in the worktree's record folder, `<repo>/.git/worktrees/<name>`. Each git command that reads or writes the index, in steps 2 to 4, gets `GIT_INDEX_FILE` set to it. `Git::command` removes any `GIT_INDEX_FILE` the user's shell set, and `Git::run` then adds Reclaim's own.
2. `save` copies the worktree's own index, `<record>/index`, to the temporary index, so git hashes only the files that changed. When the copy fails, `git read-tree HEAD` fills the temporary index with the checked-out commit.
3. `git add --all` adds every change and every untracked file. Ignored files stay out.
4. `git write-tree` prints the tree.
5. `git commit-tree <tree> -p HEAD -m "Reclaim backup of <path> before removing it"` makes the commit. Author and committer are `Reclaim <reclaim@localhost>`, set with `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME` and `GIT_COMMITTER_EMAIL`.
6. The temporary index file is removed, whether or not the commands worked.
7. `git show -s --format=%cd --date=format:%Y-%m-%d-%H%M%S <commit>` gives the date for the ref name.
8. `git update-ref refs/reclaim/backups/<folder>/<date>-<short commit> <commit> ""` creates the ref. `<short commit>` is the first 7 characters of the commit. The empty old value makes git refuse to replace a ref with the same name.

`<folder>` is the worktree's folder name with every character other than an ASCII letter, a digit, `-` or `_` turned into `-`. An empty name becomes `worktree`.

The result is a `Backup { repo, reference, restore }`. `restore` is a shell command that makes the worktree again:

```sh
git -C '<repo>' worktree add --detach '<path>' <reference> && git -C '<path>' reset --quiet HEAD~1 && { git -C '<path>' switch '<branch>' || git -C '<path>' switch -c '<branch>' || echo 'The changes are back, with no branch checked out: <branch> moved since.'; }
```

- `reset --quiet HEAD~1` steps back to the original commit and keeps the files, so the saved changes show as changes again.
- The part in braces is there only when the worktree was on a branch. `switch` goes back to the branch. When it fails, as when the user deleted the branch after its pull request merged, `switch -c` makes the branch again at the original commit. When both fail, the command says that the changes are back with no branch checked out. A review round of PR #13 added `switch -c`, because the restore command failed once the branch was gone.
- `removal::quote` puts the repo, the path and the branch in single quotes for the shell. The ref needs none, because `<folder>` holds only safe characters.

Before planning a backup, `removal::linked` asks `repo_filters` for the filters the repo's own config names (see [ADR 0021](0021-worktree-detection.md)). `git add` runs clean filters, so a repo with any, or one where git cannot tell, keeps the worktree out of the plan. Filters from the global or system config, such as Git LFS, are the user's and run.

Then `removal::remove` runs `git worktree remove --force <path>`. `StepOutcome.backup` carries the backup to the UI, and the history line gets a `backup` key with the same fields (see [ADR 0010](0010-history-as-json-lines.md)). After the run, `src/components/plan-dialog.tsx` lists each backup with its ref and its restore command.

## Alternatives considered

- **`git stash`.** Not chosen. It changes the user's stash list, and a later `git stash drop` or `git stash clear` can lose the backup.
- **A commit on the worktree's branch.** Not chosen. It changes the user's branch and index.
- **Start the temporary index empty with `git read-tree HEAD`.** Replaced in PR #13. `git add --all` then hashed every file of the worktree. A copy of the worktree's own index lets git hash only what changed. `read-tree HEAD` stays as the fallback.
- **Back up a worktree whose repo names its own filters.** Rejected in PR #13. Reclaim never runs a program that a repo's config names, so it keeps that worktree.
- **A Restore button.** Cut from PR #13. The dialog and the history show the restore command.

## Consequences

- The backup commit's parent is the checked-out commit, so the ref also keeps every commit of the branch, unpushed ones included, after the branch is deleted.
- Untracked files are copied into the repo's objects. A large untracked file still takes space after the removal. Freed space is measured from the disk (see [ADR 0009](0009-freed-space-with-statvfs.md)), so the number shows it.
- Staged changes come back unstaged.
- Ignored files are not saved. The plan warns about them (see [ADR 0030](0030-warn-about-ignored-files.md)).
- Reclaim never deletes a backup ref. `git update-ref -d <ref>` removes one. A plain `git push` does not send it.
- `backs_up_a_dirty_worktree_then_removes_it_and_the_backup_restores_it` makes a dirty worktree, backs it up, and removes it. It deletes the branch, as after a merge, and runs the restore command. The files and the branch come back, the ref ends with the short commit, the backup holds no ignored file, and the stash list stays empty.
