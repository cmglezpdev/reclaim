# 0007. One safe path for every cleanup: plan by ids, re-check, delete, measure, record

## Status

Proposed — PR #6 (CMG-127). PR #7 adds tool commands as steps, and PR #9 adds the nesting rule.

Updated by [ADR 0028](0028-identity-token.md) in PR #13. Each step carries an identity, and `execute` takes `Approved { id, identity }`. That closes the gap this ADR left open for worktrees. [ADR 0026](0026-remove-worktrees-with-git.md) and [ADR 0034](0034-remove-docker-objects-one-by-one.md) add the `RemoveWorktree`, `PruneWorktree` and `Docker` steps.

## Context

A cleanup can lose the user's data for good. Between the moment the user reviews a list and the moment they press **Delete**, a folder can vanish, become a symlink, or start being used. The UI could also hold a stale or wrong list. Each kind of item must not invent its own deletion code, with its own gaps.

## Decision

Every action that deletes or cleans goes through two functions in `crates/core/src/action.rs`:

- `plan(registry, ids)` says what would happen and touches nothing.
- `execute(registry, ids)` plans again from the same ids, re-checks each step right before it runs, cleans, measures the freed space, and records the step.

Deleting removes the folder for good. It does not use the Trash.

## How it works

`plan`:

1. Drops repeated ids and finds each one again with `Registry::find`. An id that is gone is left out with "It no longer exists."
2. Picks how to clean each item from its actions (`cleaning`): `ActionKind::Delete` becomes `StepAction::Delete`, and `ActionKind::RunTool` becomes `StepAction::RunTool { command, executable }` with the program found in the user's `PATH`. An item with only `Reveal` is left out with "Reclaim cannot clean it yet." A missing tool leaves the item out. Reclaim never deletes the folder in its place.
3. Sorts by path and leaves out any item inside another planned item, with "It is inside X, which the plan cleans already." (PR #9, see [ADR 0018](0018-item-nesting.md)).
4. Fails with `PlanError::BulkHighRisk { names }` when a high-risk item would be cleaned together with any other item. One high-risk item on its own is allowed.
5. Measures each step now (`measure`) and returns `Plan { steps, left_out, total }`.

`execute`:

1. Calls `plan` again. The UI never sends a plan, only ids.
2. Lists open files once (see [ADR 0008](0008-in-use-check-with-lsof.md)) and opens the history file (see [ADR 0010](0010-history-as-json-lines.md)). If either fails, every step is skipped with the reason.
3. For each step, `run` checks with `changed` that the path still exists, is still a folder and not a link (`fs::symlink_metadata`), and still sits at its real location (`fs::canonicalize(path) == path`). Then it checks that no open file is inside the folder. Any failed check skips the step and touches nothing.
4. Reads free space, runs `fs::remove_dir_all` or the tool command, and reads free space again (see [ADR 0009](0009-freed-space-with-statvfs.md)).
5. Records the step and its `StepResult`: `Done { freed }`, `Skipped { reason }` or `Failed { error, freed }`.

The `plan_actions` and `execute_plan` commands in `src-tauri/src/lib.rs` call these two functions. `src/components/plan-dialog.tsx` shows the plan, its risks and the left-out items, then the outcome.

## Alternatives considered

- **Move to the Trash.** Rejected. The macOS Trash frees nothing until it is emptied, and Reclaim exists to free space. The plan dialog says "Deleted folders skip the Trash, so the space comes back at once." A Reclaim Trash that empties itself after some days came up in research and is not built.
- **Execute the plan the user reviewed.** Rejected. The core would trust data from the page. Planning again from ids means the checks always run on what is on disk now.
- **Store the plan and compare inodes at execute time.** Not done. Re-checks test what the item must be now, not what it was at review. A cache folder deleted and rebuilt in between gets deleted, which is harmless for a cache. PR #6 flags this for worktree deletion (CMG-133).
- **One action type per kind of item, each with its own `plan` and `execute`.** The architecture proposal sketched an `Action` trait. A `StepAction` enum with one `match` in `run` keeps every check in one function instead.

## Consequences

- Deletes cannot be undone. Only items that regenerate offer `Delete` today: app caches, catalog caches without a clean command, and build junk.
- If `~/Library/Caches` itself is a symlink, every delete in it is skipped as "Its real location changed". The check fails closed.
- `remove_dir_all` never follows symlinks, but it would descend into a volume mounted inside a folder it deletes.
- Selecting many items with one high-risk item among them fails the whole plan. The user must clean that item alone.
