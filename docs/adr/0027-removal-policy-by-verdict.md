# 0027. Safe worktrees go in bulk, unsafe ones alone after a backup, and in-use or locked ones stay

## Status

Accepted. Landed in PR #13 (CMG-133).

## Context

The verdict (see [ADR 0024](0024-safe-to-delete-verdict.md)) says whether a worktree's work already landed. ADR 0024 left one condition for deleting: check again right before the delete. Some worktrees must not go at all, because an agent or a terminal still works in them. Others hold work that exists nowhere else, and the user may still want to remove them.

## Decision

`removal::linked` in `crates/core/src/removal.rs` turns each linked worktree's fresh verdict into a step, or keeps the worktree out of the plan:

| Worktree                                                  | Plan                                                                  | Risk     | Backup first |
| --------------------------------------------------------- | --------------------------------------------------------------------- | -------- | ------------ |
| Verdict `Safe`                                            | `RemoveWorktree { backup: false }`                                    | `Medium` | No           |
| Verdict `NotSafe` or `Unknown`, or no verdict             | `RemoveWorktree { backup: true }`                                     | `High`   | Yes          |
| In use: a process works in it, or a recent chat used it   | Left out: "It is in use: ..."                                         |          |              |
| Locked: its record holds a `locked` file                  | Left out: "It is locked. Run git worktree unlock first to remove it." |          |              |
| Git cannot read its checked-out commit, or git is missing | Left out with the reason                                              |          |              |

A high-risk step can only be planned alone, by the bulk rule of [ADR 0007](0007-safe-action-path.md). So safe worktrees can go many at a time, and each unsafe one is reviewed on its own.

## How it works

- `Registry::removals` makes the verdict again for the planned worktrees only (see [ADR 0026](0026-remove-worktrees-with-git.md)). `execute` plans again, so the verdict is made a second time right before the steps run.
- The locked check reads `<record>/locked`, the file that `git worktree lock` writes in `<repo>/.git/worktrees/<name>`. Claude Code locks its agent worktrees while they run.
- In use comes from `Facts::in_use` (see [ADR 0022](0022-worktree-in-use-and-creator.md)). `InUse::Process` and `InUse::Chat { tool, hours }` leave the worktree out. `InUse::No` and an unknown answer do not. An unknown answer already makes the verdict `Unknown`, so the step is backed up.
- `backup` is `verdict.is_none_or(|verdict| verdict.safety() != Safety::Safe)`. A missing verdict counts as not safe.
- A backed-up step gets a note that names the checks that did not pass, such as "Its branch has no pull request", and where the backup goes: "Reclaim first saves its uncommitted work and its commits under refs/reclaim/backups/<folder> in <repo>, so you can restore them." With no failed checks the note says "Reclaim could not check whether it is safe to delete".
- When the backup fails, the step is skipped with "Reclaim could not back it up, so it kept it." and the error.

## Alternatives considered

- **Take the step's risk from `Item.risk`.** Rejected. `Item.risk` says how much the worktree could lose (see [ADR 0021](0021-worktree-detection.md)), not whether its work landed. A clean worktree whose pull request is still open is `Medium` in the list and `High` in the plan.
- **Use the verdict from the background inspection.** Rejected. Verdicts are not stored (see [ADR 0025](0025-background-inspection.md)), and one made minutes earlier can be stale.
- **Back up unsafe worktrees and remove them in bulk.** Rejected. A worktree that is not safe holds work that exists nowhere else, so the user reviews each one alone.

## Consequences

- On the test Mac in PR #13, a dry plan of 15 worktrees gave 8 removals after a backup, with reasons such as no pull request, a pull request still open, or an uncommitted change. It left out 2 as in use and 2 as locked, and planned 3 orphans as deletes. Nothing ran.
- The verdict is made at plan time and again at execute time, so `gh` or `az` is asked twice. Each costs a few seconds.
- If one worktree of a bulk plan turns unsafe between review and execute, the bulk rule rejects the whole run. It fails closed.
- A worktree an agent left more than 12 hours ago, with no process in it, is not in use. It can be removed, after a backup unless its verdict is safe.
