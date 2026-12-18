# 0021. Find worktrees from their `.git` files and from `git worktree list`, grouped by repo

## Why

AI coding tools and `git worktree add` leave many worktrees behind, each with a full checkout and often its own `node_modules`. They live inside the repo, in tool folders such as `~/.t3/worktrees`, or in `/tmp`. Some outlive their repo. Some are gone from disk while the repo still keeps a record of them. The user needs to see all of them, grouped by the repo they came from.

## Decision

Reclaim finds worktrees two ways, because neither is enough alone. The home search reads each `.git` file without running git, so it finds linked and orphan worktrees anywhere under home and starts no child process for each file. Then Reclaim runs `git worktree list` in each repo that keeps worktree records. That second source adds worktrees outside home or in skipped folders, and prunable records. A repo with no worktree record folder has nothing to list, so git is not asked there. On the test Mac that filter saved about 50 git calls.

Git calls a worktree prunable when it cannot reach its `.git` file, which does not mean the folder is gone. A prunable record is `Low` risk only when its folder is gone. When the folder may still hold files, such as on a disk that is not connected or behind macOS privacy settings, it is `High`.

A worktree moved by hand keeps its old path in its record, and git lists that old path as prunable. Reclaim counts the old path as already found, because pruning it would cut the moved worktree off from its repo.

Before `git status`, Reclaim turns off only the clean filters that the repo's own config names. Filters from the global or system config, such as Git LFS, stay, because the user set them up for every repo. When the answer cannot be trusted, the count of changes is unknown and the risk is `High`. A `.gitmodules` file is one such case, because each submodule brings its own filters.

With no upstream, an unpushed commit is one on no remote and on no other local branch. Removing a worktree keeps every branch, so a commit that another branch holds is not lost. Without this rule, every worktree of a repo with no remote showed all of `main` as unpushed.

## Rejected

- Only `git worktree list`. It needs the repo first, so it misses an orphan whose repo is gone or no longer lists it.
- Only the walk. It misses worktrees outside home, in skipped folders such as `/tmp`, and prunable records.
- Running git on every `.git` file during the walk. Reading one small file in Rust keeps the walk free of child processes.
- Turning off every clean filter. Git LFS files then read as changed when only their times changed, so clean worktrees read `High`.
- Every prunable record at `Low` risk. A record git cannot reach can still have a folder full of the user's files.

## Limits

- A worktree with submodules always reads unknown changes, so it is `High` risk.
- A worktree moved by hand outside the search leaves a prunable record. Removing that record drops only git's record, never the folder or the branch. `git worktree repair` links the worktree again.
