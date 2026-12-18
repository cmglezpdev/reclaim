# 0026. Remove worktrees with git, through the same plan and execute path as folders

## Why

Each worktree state needs a different way to go. A linked worktree has a folder and a record in its repo, and deleting the folder alone leaves the record. A prunable worktree has only the record. An orphan has a folder that git no longer knows, so git cannot remove it. [ADR 0007](0007-safe-action-path.md) requires every cleanup to go through one plan and execute path, so worktrees get no deletion code of their own.

## Decision

- Git removes a linked worktree. Reclaim passes `--force` only after a backup, or after a fresh count finds no changes beyond the names the catalog ignores, such as `.DS_Store`.
- For a prunable worktree, `git worktree remove` on the missing path drops only that record. A record whose folder is back, or may still hold files, is kept, because dropping it would cut those files off from the repo.
- An orphan is a plain folder delete at `High` risk, and nothing backs it up, ignored files included. An orphan that may be in use, or whose repo is on a disk that is not connected, is kept. Nothing can back up an orphan, so a "maybe" keeps it.
- A worktree or orphan that holds a submodule, or another repo or worktree, is kept. Removing it would delete their commits.
- Reclaim never deletes a branch.
- Reclaim never runs `git worktree repair`. When an orphan's repo seems to have moved, Reclaim shows the command.

## Rejected

- Deleting a linked worktree's folder. The repo keeps the record, and the worktree comes back as prunable.
- `git worktree prune` for prunable records. It drops every stale record in the repo, including records the user did not select.
- Removing without `--force` and letting git refuse a worktree with changes. Git also refuses any untracked file, so a safe worktree that held only an untracked `.DS_Store` failed to remove.
- `--force --force` on a locked worktree. The user locked it on purpose, and Claude Code locks its agent worktrees while they run.
- Removing a worktree that holds another repo. On the test Mac one worktree held 3 cloned repos, and removing it would have deleted them.
- A Repair button. The plan allows one cleaning action per item, and removal is already that action.

## Limits

- Reclaim can never remove a worktree with an initialized submodule or a repo cloned inside it. The reason tells the user what to deinit, move or remove.
- A window of milliseconds stays between the last check and `git worktree remove --force`. Deleting a folder has the same window.
- A plan that holds a worktree asks the forge, and running the plan asks again.
