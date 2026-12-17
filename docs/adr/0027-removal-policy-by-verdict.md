# 0027. Safe worktrees go in bulk, unsafe ones alone after a backup, and in-use or locked ones stay

## Status

Accepted. Landed in PR #13 (CMG-133).

## Context

The verdict (see [ADR 0024](0024-safe-to-delete-verdict.md)) says whether a worktree's work already landed. ADR 0024 left one condition for deleting: check again right before the delete. Some worktrees must not go at all, because an agent or a terminal still works in them. Others hold work that exists nowhere else, and the user may still want to remove them.

## Decision

`removal::linked` in `crates/core/src/removal.rs` turns each linked worktree's fresh verdict into a step, or keeps the worktree out of the plan. The plan in `action.rs` adds one more rule, for a worktree that holds another repo.

| Worktree                                                                               | Plan                                                                  | Risk     | Backup first |
| -------------------------------------------------------------------------------------- | --------------------------------------------------------------------- | -------- | ------------ |
| Verdict `Safe`                                                                         | `RemoveWorktree { backup: false }`                                    | `Medium` | No           |
| Verdict `NotSafe` or `Unknown`, or no verdict                                          | `RemoveWorktree { backup: true }`                                     | `High`   | Yes          |
| In use: a process works in it, or its own recent chat used it                          | Left out: "It is in use: ..."                                         |          |              |
| Reclaim cannot list the folders processes work in                                      | Left out: "Reclaim could not check whether a process works in it."    |          |              |
| Locked: its record holds a `locked` file                                               | Left out: "It is locked. Run git worktree unlock first to remove it." |          |              |
| Needs a backup, and its repo's own config names git filters, or git cannot tell        | Left out: the backup's `git add` would run those filters              |          |              |
| Holds a submodule, or another repo or worktree, below its top folder                   | Left out (see [ADR 0026](0026-remove-worktrees-with-git.md))          |          |              |
| Git cannot read its checked-out commit, git is missing, or its path is not valid UTF-8 | Left out with the reason                                              |          |              |

A high-risk step can only be planned alone, by the bulk rule of [ADR 0007](0007-safe-action-path.md). So safe worktrees can go many at a time, and each unsafe one is reviewed on its own.

## How it works

- `Registry::removals` makes the verdict again for the planned worktrees only (see [ADR 0026](0026-remove-worktrees-with-git.md)). `execute` plans again, so the verdict is made a second time right before the steps run.
- `linked` checks in this order: git is there, the folder is still a linked worktree, it is not locked, it is not in use, git can read its identity (see [ADR 0028](0028-identity-token.md)), and then whether it needs a backup.
- The locked check reads `<record>/locked`, the file that `git worktree lock` writes in `<repo>/.git/worktrees/<name>`. Claude Code locks its agent worktrees while they run.
- In use comes from `Facts::in_use` through `not_in_use` (see [ADR 0022](0022-worktree-in-use-and-creator.md)).
  - `InUse::Process` and `InUse::Chat { tool, hours }` leave the worktree out.
  - An unknown answer leaves it out too. Reclaim cannot tell whether a process works in it.
  - `InUse::RepoChat`, a recent chat of the repo around it, does not. That chat may not have worked in this worktree. The verdict counts it as `Unknown`, so the step is backed up first. The `Some(InUse::RepoChat { .. }) if backed_up => Ok(())` arm in `not_in_use` is a match guard. It matches only when `backed_up` is true, and otherwise falls through to the arm that refuses.
  - `InUse::No` passes.
- `backup` is `verdict.is_none_or(|verdict| verdict.safety() != Safety::Safe)`. `Option::is_none_or` is true when the option is empty or its value passes the test, so a missing verdict counts as not safe.
- A worktree that needs a backup is left out when `repo_filters` finds filters in the repo's own config, or cannot tell. The backup's `git add --all` would run those filters, as `git status` would (see [ADR 0021](0021-worktree-detection.md)). Filters from the global or system config, such as Git LFS, are the user's and still run.
- A backed-up step gets a note that names the checks that did not pass, such as "Its branch has no pull request", and where the backup goes: "Reclaim first saves its uncommitted work and its commits under refs/reclaim/backups/<folder> in <repo>, so you can restore them." With no failed checks the note says "Reclaim could not check whether it is safe to delete".
- The step also gets the ignored-files note of [ADR 0030](0030-warn-about-ignored-files.md).
- When the backup fails, the step is skipped with "Reclaim could not back it up, so it kept it." and the error.
- `execute` keeps the bulk rule per item. When a worktree of a bulk plan turned `High` since the review, `execute` skips that one with "It is high risk now, but was not when you reviewed the plan. Clean it on its own." The other steps run. `risky_in_bulk` returns a closure that captures the item count. `plan` uses it to refuse, and `execute` hands it to `partition`, which splits one `Vec` into two in one pass.

## Alternatives considered

- **Take the step's risk from `Item.risk`.** Rejected. `Item.risk` says how much the worktree could lose (see [ADR 0021](0021-worktree-detection.md)), not whether its work landed. A clean worktree whose pull request is still open is `Medium` in the list and `High` in the plan.
- **Use the verdict from the background inspection.** Rejected. Verdicts are not stored (see [ADR 0025](0025-background-inspection.md)), and one made minutes earlier can be stale.
- **Back up unsafe worktrees and remove them in bulk.** Rejected. A worktree that is not safe holds work that exists nowhere else, so the user reviews each one alone.
- **Keep a worktree that a chat of its repo used.** Rejected in PR #13. Every agent worktree inside a repo with a recent chat would then stay. The backup keeps that work instead.
- **Fail the whole bulk run when one worktree turned risky.** Replaced in PR #13. `execute` skips that item and runs the rest, so `execute` returns `Outcome`, not `Result`.

## Consequences

- On the test Mac in the final PR #13, plans of 47 worktrees, one at a time, gave 32 removals after a backup and 1 safe removal with no backup. They planned 3 orphans as deletes, left out 10 as in use, and left out 1 that holds 3 cloned repos. Nothing ran.
- The verdict is made at plan time and again at execute time, so `gh` or `az` is asked twice. Each costs a few seconds.
- If one worktree of a bulk plan turns unsafe between review and execute, `execute` skips it and runs the rest. The user cleans it on its own.
- A worktree an agent left more than 12 hours ago, with no process in it, is not in use. It can be removed, after a backup unless its verdict is safe.
