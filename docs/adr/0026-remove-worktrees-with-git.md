# 0026. Remove worktrees with git, through the same plan and execute path as folders

## Status

Accepted. Landed in PR #13 (CMG-133).

## Context

Until PR #13 a worktree offered only **Show in Finder**. Each of the three worktree states (see [ADR 0021](0021-worktree-detection.md)) needs a different way to go:

- A linked worktree has a folder and a record in its repo, `<repo>/.git/worktrees/<name>`. Deleting the folder alone leaves the record, and the next scan lists it again as prunable.
- A prunable worktree has a record and no folder. There is nothing to delete on disk, only the record.
- An orphan has a folder, and git no longer knows it. Git cannot remove it.

[ADR 0007](0007-safe-action-path.md) requires every cleanup to go through `plan` and `execute`, so worktrees must not get deletion code of their own.

## Decision

Worktrees go through `plan` and `execute` like every other item. Each state maps to one step kind, and git does the removal wherever git still knows the worktree.

| State    | `Item.actions`             | Step                                          | What runs                                        |
| -------- | -------------------------- | --------------------------------------------- | ------------------------------------------------ |
| Linked   | `Reveal`, `RemoveWorktree` | `StepAction::RemoveWorktree { repo, backup }` | `git -C <repo> worktree remove [--force] <path>` |
| Prunable | `RemoveWorktree`           | `StepAction::PruneWorktree { repo }`          | `git -C <repo> worktree remove <path>`           |
| Orphan   | `Reveal`, `Delete`         | `StepAction::Delete`                          | `fs::remove_dir_all(path)`                       |

## How it works

Planning (`crates/core/src/action.rs` and `crates/core/src/removal.rs`):

- `ActionKind::RemoveWorktree` has no fields. `cleaning` in `action.rs` cannot turn it into a step on its own.
- `plan` first calls `Registry::removals(items)`. It returns a `HashMap<ItemId, Result<Cleaning, String>>` with one entry per worktree among the planned items, and nothing for other items. `plan` takes each item's entry out of the map with `remove`, and falls back to `cleaning` for items that have none. An `Err` leaves the item out with its reason.
- `Discovery::removals` returns an empty map at once when no item is a worktree. Otherwise it lists working folders again, builds the worktree facts, runs `verdict::inspect` on the planned items only, and passes them to `removal::plan`. The verdict decides the step's risk and backup (see [ADR 0027](0027-removal-policy-by-verdict.md)).
- `Cleaning` holds what the step needs before it is measured: `action`, `risk`, `identity` (see [ADR 0028](0028-identity-token.md)), `notes` and `size`.

Running (`run` and `recheck` in `action.rs`):

- `Git::run(path, args, env, limit)` in `crates/core/src/git.rs` runs `git -C <path> <args>` with `GIT_TERMINAL_PROMPT=0` and the extra `env`. It returns what git printed, or `git <subcommand> failed:` and the last 500 characters of its error output. It is the only way the core changes a repo. `Git::ask` stays read-only (see [ADR 0017](0017-git-facts-from-the-git-cli.md)).
- `removal::remove` runs `git worktree remove` from the repo, with a 10 min limit (`TIME_LIMIT`). It passes `--force` only when it made a backup first (see [ADR 0029](0029-worktree-backups-as-commits.md)). Without `--force`, git refuses a worktree with changes or untracked files. That is a second guard if the verdict was wrong.
- A linked worktree gets the folder re-checks of ADR 0007 first: still a real folder at its real location, and no open file inside it.
- A prunable step is skipped with "Its folder is back, so it is more than a record now." when `fs::symlink_metadata` finds its path again. It reads free space on the repo's volume, because its own path is gone.

Prunable records:

- `git worktree remove <missing path>` drops the record of that one worktree.
- `Discovery::confirm` confirms a prunable item while its path is still missing and `git worktree list --porcelain` still lists it as `prunable` (`worktree::still_prunable`). Before PR #13, `confirm` never succeeded for it.

Orphans:

- An orphan step is a `Delete` with `Risk::High` and the note "Git no longer knows this folder, so Reclaim cannot back up what it holds. Everything in it is deleted, ignored files too."
- After the home search, `worktree::find_moved_repos` reads `.git/worktrees/*/gitdir` in every repo that the search found. When one of these files names the orphan's `.git` file, the repo moved and still keeps the record. The orphan then gets a `Repair` fact: "Its repo seems to have moved to <repo>. To link them again, run: git -C '<repo>' worktree repair '<path>'". The plan repeats it as a note. Reclaim never runs the command.

The UI needs no worktree code to offer these actions. `cleanable` in `src/lib/items.ts` treats any action other than `reveal` and `start` as cleanable. `src/components/plan-dialog.tsx` names the steps "Remove worktree", "Back up, then remove worktree" and "Drop git's record".

## Alternatives considered

- **Delete a linked worktree's folder with `remove_dir_all`.** Rejected. The repo keeps the record, and the worktree comes back as prunable.
- **`git worktree prune` for prunable records.** Rejected. It drops every stale record in the repo, also those the user did not select. `git worktree remove` on the missing path drops only the selected record.
- **A Repair button.** Cut from PR #13. An item would need a second cleaning action in the plan API. The fact and the plan note show the command instead.

## Consequences

- `git worktree remove` keeps the worktree's branch. Reclaim deletes no branch.
- Deleting an orphan deletes everything in it, ignored files too, and nothing backs it up.
- A worktree with a submodule is refused by `git worktree remove` unless forced. Only a backed-up worktree is forced.
- Planning runs `verdict::inspect`, so a plan that holds a worktree asks `gh` or `az` and takes a few seconds. `execute` plans again and asks again.
