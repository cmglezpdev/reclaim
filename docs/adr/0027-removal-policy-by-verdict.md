# 0027. Safe worktrees go in bulk, unsafe ones alone after a backup, and in-use or locked ones stay

## Why

The verdict ([ADR 0024](0024-safe-to-delete-verdict.md)) says whether a worktree's work already landed, but a delete must check again right before it runs. Some worktrees must not go at all, because an agent or a terminal still works in them. Others hold work that exists nowhere else, and the user may still want to remove them. The user also opens Reclaim to learn how much space can go now without a check.

## Decision

A safe verdict removes the worktree with no backup, at `Medium` risk, so many can go at once. A verdict that is not safe or unknown, or no verdict at all, means a backup first ([ADR 0029](0029-worktree-backups-as-commits.md)) at `High` risk. A high-risk step is planned alone ([ADR 0007](0007-safe-action-path.md)), so the user reviews each unsafe worktree on its own.

These worktrees stay out of every plan:

- One that a process or its own recent chat works in.
- One where Reclaim cannot tell whether a process works in it.
- One that is locked.
- One that holds another repo ([ADR 0026](0026-remove-worktrees-with-git.md)).
- One that needs a backup while its repo's own config names git filters. The backup would run them, and Reclaim never runs a program a repo's config names.

A recent chat of the repo around the worktree does not keep it out. It forces a backup.

The verdict is made again when the plan is made and again when it runs. When one worktree of a bulk plan turned `High` since the review, only that one is skipped, and the rest run. When the backup fails, the removal is skipped.

An item that can be cleaned is ready, and counts as space that can go without a check, when its verdict is safe. An item with no verdict is ready when its risk is low, such as a cache its tool fills again or build output.

## Rejected

- Backing up unsafe worktrees and removing them in bulk. They hold work that exists nowhere else, so the user reviews each one alone.
- Keeping a worktree that a recent chat of its repo used. Every agent worktree inside a repo with a recent chat would then stay. The backup keeps that work instead.
- Taking the step's risk from the item's risk. Item risk says how much the worktree could lose, not whether its work landed. A clean worktree whose pull request is still open is `Medium` in the list and must be `High` in the plan.
- Reusing the verdict from the background inspection. It is not stored, and one made minutes earlier can be stale.
- Failing the whole bulk run when one worktree turned risky. Only that worktree changed, so the rest run and the user cleans it on its own.
- Counting only items with a safe verdict as ready. Only worktrees get verdicts, so caches and build output, the easiest space to free, would never count.

## Limits

- An agent that left more than 12 hours ago, with no process in the worktree, no longer counts as in use. Its worktree can be removed, after a backup unless it is safe.
- The ready amount trusts the risk the core gives each item. An item whose risk is wrongly low shows as ready. The plan still shows every item, its risk and its notes before anything is deleted.
