# 0026. Remove worktrees with git, through the same plan and execute path as folders

## Status

Accepted. Landed in PR #13 (CMG-133). PR #15 adds Docker objects to `Registry::removals` (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).

## Context

Until PR #13 a worktree offered only **Show in Finder**. Each of the three worktree states (see [ADR 0021](0021-worktree-detection.md)) needs a different way to go:

- A linked worktree has a folder and a record in its repo, `<repo>/.git/worktrees/<name>`. Deleting the folder alone leaves the record, and the next scan lists it again as prunable.
- A prunable worktree has a record and no folder. There is nothing to delete on disk, only the record.
- An orphan has a folder, and git no longer knows it. Git cannot remove it.

[ADR 0007](0007-safe-action-path.md) requires every cleanup to go through `plan` and `execute`, so worktrees must not get deletion code of their own.

## Decision

Worktrees go through `plan` and `execute` like every other item. Each state maps to one step kind, and git does the removal wherever git still knows the worktree.

| State    | `Item.actions`             | Step                                          | What runs                                      |
| -------- | -------------------------- | --------------------------------------------- | ---------------------------------------------- |
| Linked   | `Reveal`, `RemoveWorktree` | `StepAction::RemoveWorktree { repo, backup }` | `git -C <repo> worktree remove --force <path>` |
| Prunable | `RemoveWorktree`           | `StepAction::PruneWorktree { repo }`          | `git -C <repo> worktree remove --force <path>` |
| Orphan   | `Reveal`, `Delete`         | `StepAction::Delete`                          | `delete` in `action.rs`, `fs::remove_dir_all`  |

A linked worktree is removed with `--force` only after one of two things: the step made a backup, or a fresh count found no changes.

## How it works

Planning (`crates/core/src/action.rs` and `crates/core/src/removal.rs`):

- `ActionKind::RemoveWorktree` has no fields. `cleaning` in `action.rs` cannot turn it into a step on its own.
- `select` in `action.rs` first calls `Registry::removals(items)`. It returns a `HashMap<ItemId, Result<Cleaning, String>>` with one entry per worktree or Docker object among the planned items, and nothing for other items. `select` takes each item's entry out of the map with `remove`, and falls back to `cleaning` for items that have none. `HashMap::remove` hands back the owned value and deletes the entry, so the plan takes each `Cleaning` without a copy. An `Err` leaves the item out with its reason.
- `Discovery::removals` returns an empty map at once when no item is a worktree. Otherwise it lists working folders again, builds the worktree facts, runs `verdict::inspect` on the planned items only, and passes them to `removal::plan`. The verdict decides the step's risk and backup (see [ADR 0027](0027-removal-policy-by-verdict.md)).
- `removal::plan` runs on a rayon pool of its own, as the verdict does, so waits on git never hold up the threads that measure.
- A linked or prunable worktree whose path is not valid UTF-8 is left out, because Reclaim cannot hand the path to git.
- A prunable worktree becomes `PruneWorktree { repo }` at `Risk::Low`, with the repo taken from `Item.group`. At plan time and again at run time, `removal::folder_left` leaves it out when its folder is back or may still hold files, such as on a disk that is not connected. Dropping the record then would cut those files off from the repo.
- `Cleaning` holds what the step needs before it is measured: `action`, `risk`, `identity` (see [ADR 0028](0028-identity-token.md)), `notes` and `size`.

A worktree that holds another repo stays (`holds_repo` in `action.rs`):

- `measure` counts each `.git` entry below the folder's own in `Measurement.repos`. The plan and each step already measure the folder, so the check costs no extra walk. It also sees repos made after the last search and repos inside ignored folders.
- A `RemoveWorktree` step or an orphan with `repos > 0` is left out: "It holds a submodule, or another repo or worktree, whose commits removing it could lose. Deinit, move or remove that one first." `git worktree remove --force` would delete them, including the submodule commits git keeps under `.git/worktrees/<name>/modules`.

Running (`run` and `recheck` in `action.rs`):

- `Git::run(path, args, env, limit)` in `crates/core/src/git.rs` runs `git -C <path> -c core.fsmonitor=false <args>` with `GIT_TERMINAL_PROMPT=0` and the extra `env`. It returns what git printed, or `git <subcommand> failed:` and the last 500 characters of its error output.
- `Git::run` and `Git::ask` share `Git::command`. It removes `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE` and the other variables that point git at another repo, so a write never lands in a repo the user's shell names. `Git::run` is the only way the core changes a repo. `Git::ask` stays read-only (see [ADR 0017](0017-git-facts-from-the-git-cli.md)).
- `removal::remove` runs `git worktree remove --force` from the repo, with a 10 min limit (`TIME_LIMIT`). A single `--force` still refuses a locked worktree, and Reclaim never passes it twice.
- `recheck` checks a linked worktree in this order. Any failed check skips the step:
  1. The identity and the notes still match what the user approved (see [ADR 0028](0028-identity-token.md)).
  2. The folder re-checks of ADR 0007: not a shared folder, still a real folder at its real location, and no disk mounted at it or inside it.
  3. `holds_repo` on the fresh measurement.
  4. No open file inside it. When `lsof` fails, this step and every later step are skipped.
  5. `removal::identity` read once more from git.
  6. For a step without a backup, `Registry::changes` counts the changes again. It must find none but the names `[worktrees] ignore_changes` leaves out, such as `.DS_Store`, or the step is skipped with "It may have uncommitted changes since you reviewed the plan, and it has no backup. Review it again."
- A step with a backup then runs `removal::back_up` (see [ADR 0029](0029-worktree-backups-as-commits.md)), and skips the removal when the backup fails.
- A prunable step runs `removal::folder_left` again, and skips the open-file check, because a gone folder holds nothing open. It reads free space on the repo's volume, because its own path is gone.

Prunable records:

- `git worktree remove <missing path>` drops the record of that one worktree.
- `Discovery::confirm` confirms a prunable item while its path is still missing and `git worktree list --porcelain` still lists it as `prunable` (`worktree::still_prunable`). Before PR #13, `confirm` never succeeded for it.

Orphans:

- An orphan whose record is on a disk under `/Volumes` that is not mounted is left out: "Its repo is on a disk that is not connected. Connect it to check this worktree." Its repo still knows it.
- An orphan that a process, a chat of its own, or a chat of its repo may work in is left out. So is one whose working folders Reclaim cannot list. Nothing can back up an orphan, so a "maybe" keeps it.
- Any other orphan step is a `Delete` with `Risk::High` and the note "Git no longer knows this folder, so Reclaim cannot back up what it holds. Everything in it is deleted, ignored files too."
- After the home search, `worktree::find_moved_repos` reads `.git/worktrees/*/gitdir` in every repo that the search found. When one of these files names the orphan's `.git` file, the repo moved and still keeps the record. A worktree inside its repo moves with it, so a record that names the same place inside the old repo folder counts too. The orphan then gets a `Repair` fact: "Its repo seems to have moved to <repo>. To link them again, run: git -C '<repo>' worktree repair '<path>'". `removal::quote` puts each path in single quotes for the shell. The plan repeats the fact as a note. Reclaim never runs the command.

The UI needs no worktree code to offer these actions. `cleanable` in `src/lib/items.ts` treats any action other than `reveal`, `start` and `deleteProject` ([ADR 0047](0047-delete-whole-projects.md)) as cleanable. `src/components/plan-dialog.tsx` names the steps "Remove worktree", "Back up, then remove worktree" and "Drop git's record".

## Alternatives considered

- **Delete a linked worktree's folder with `remove_dir_all`.** Rejected. The repo keeps the record, and the worktree comes back as prunable.
- **`git worktree prune` for prunable records.** Rejected. It drops every stale record in the repo, also those the user did not select. `git worktree remove` on the missing path drops only the selected record.
- **Remove a safe worktree without `--force`, and let git refuse one with changes.** Replaced in PR #13. A safe worktree that held only an untracked `.DS_Store` failed to remove. Without `--force`, git refuses any untracked file, even one the catalog ignores. A fresh count that leaves out the catalog's names, then `--force`, removes it and still keeps a worktree with real changes.
- **Remove a locked worktree with `--force --force`.** Rejected. The user locked it on purpose, and Claude Code locks its agent worktrees while they run. The plan leaves it out (see [ADR 0027](0027-removal-policy-by-verdict.md)).
- **Remove a worktree that holds another repo.** Rejected in PR #13. On the test Mac a worktree held 3 cloned repos under `repos/`. Removing it would have deleted them.
- **A Repair button.** Cut from PR #13. An item would need a second cleaning action in the plan API. The fact and the plan note show the command instead.

## Consequences

- `git worktree remove` keeps the worktree's branch. Reclaim deletes no branch.
- Deleting an orphan deletes everything in it, ignored files too, and nothing backs it up.
- A worktree with an initialized submodule, or with a repo cloned inside it, can never be removed by Reclaim. The reason tells the user what to deinit, move or remove.
- A window of milliseconds stays between the last check and `git worktree remove --force`. Deleting a folder has the same window.
- Planning runs `verdict::inspect`, so a plan that holds a worktree asks `gh` or `az`. `execute` plans again and asks again. On the test Mac in PR #13, plans took about 1.9 s per worktree: 47 worktrees in 88 s.
