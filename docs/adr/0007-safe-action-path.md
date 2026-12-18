# 0007. One safe path for every cleanup: plan by ids, re-check, delete, measure, record

## Status

Accepted. Landed in PR #6 (CMG-127). PR #7 adds tool commands as steps and the shared-folder check, and PR #9 adds the nesting rule.

Updated by [ADR 0028](0028-identity-token.md) in PR #13. Each step carries an identity, and `execute` takes `Approved { id, identity, notes }`. That closes the gap this ADR left open for worktrees. [ADR 0026](0026-remove-worktrees-with-git.md) and [ADR 0034](0034-remove-docker-objects-one-by-one.md) add the `RemoveWorktree`, `PruneWorktree` and `Docker` steps.

## Context

A cleanup can lose the user's data for good. Between the moment the user reviews a list and the moment they press **Clean**, a folder can vanish, become a symlink, or start being used. The UI could also hold a stale or wrong list. Each kind of item must not invent its own deletion code, with its own gaps.

## Decision

Every action that deletes or cleans goes through two functions in `crates/core/src/action.rs`:

- `plan(registry, ids)` says what would happen and touches nothing.
- `execute(registry, approved)` selects the items again from the approved ids, re-checks each step right before it runs, cleans, measures the freed space, and records the step.

Deleting removes the folder for good. It does not use the Trash.

## How it works

`plan`:

1. Drops repeated ids and finds each one again with `Registry::find`. An id that is gone is left out with "It no longer exists."
2. Picks how to clean each item. `Registry::removals` plans worktrees and Docker objects (see [ADR 0026](0026-remove-worktrees-with-git.md) and [ADR 0034](0034-remove-docker-objects-one-by-one.md)). For every other item, `cleaning` reads its actions. `ActionKind::Delete` becomes `StepAction::Delete`, and `ActionKind::RunTool` becomes `StepAction::RunTool { command, executable, locate }` with the program found in the user's `PATH`. `ActionKind::Unavailable { reason }` leaves the item out with that reason. An item with no cleaning action, such as one with only `Reveal`, is left out with "Reclaim cannot clean it yet." A missing tool leaves the item out too. Reclaim never deletes the folder in its place.
3. Sorts the items by path, so an outer folder comes before the folders inside it.
4. Fails with `PlanError::BulkHighRisk { names }` when a high-risk item would be cleaned together with any other item, nested items included. One high-risk item on its own is allowed. Whole projects are the exception ([ADR 0047](0047-delete-whole-projects.md)).
5. Leaves out an item inside the folder of an earlier step that deletes its whole folder (`Delete` or `RemoveWorktree`), with "It is inside X, which the plan deletes." An item inside a tool's clean command stays a step, because the command may keep part of the folder (PR #9, see [ADR 0018](0018-item-nesting.md)).
6. Leaves out a folder that Reclaim may not clean now (`off_limits`), so it is never measured. That is a folder that is or holds a shared folder (`holds_shared_folder`), a folder that moved (`changed`), or a mount point (`mounted_at`). The execute steps below say what each check tests.
7. Measures each other step now with `measure_whole`, or takes the size that the item's source knows (`Item.size`). Leaves out a worktree whose folder holds another repo or worktree (`holds_repo`), because neither git nor a backup would keep that repo's commits. Returns `Plan { steps, left_out, total }`. `total` counts a step inside another step once, in the outer step.

`execute`:

1. Selects the items again from the approved ids, with plan steps 1 to 3, and does not measure them yet. The UI never sends a plan. It sends each id with the `identity` and `notes` the user reviewed.
2. Leaves out an item that is high risk now and was selected with others, with "It is high risk now, but was not when you reviewed the plan. Clean it on its own." (PR #13). An item that this step or step 1 leaves out comes back as `Skipped` and gets no history line.
3. Opens the history file (see [ADR 0010](0010-history-as-json-lines.md)). If that fails, every step is skipped with the reason.
4. Takes the steps in path order. A folder that `off_limits` already refuses is not measured. Every other folder is measured again now, right before its step, unless the item's source knows its size.
5. Runs `recheck`, which makes these checks in this order. A failed check skips the step and touches nothing.
   - The step's `identity` and `notes` must match what the user approved (see [ADR 0028](0028-identity-token.md) and [ADR 0030](0030-warn-about-ignored-files.md)).
   - A Docker step asks Docker again and skips the folder checks (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).
   - A step that only drops a worktree's record checks that the worktree's folder is still gone, and nothing else (see [ADR 0026](0026-remove-worktrees-with-git.md)).
   - `holds_shared_folder` refuses a folder that is or holds one of `SHARED_FOLDERS`, or the cache, temp or `$XDG_CACHE_HOME` folder. It compares each at its own and its real location, so `/tmp` also protects `/private/tmp`.
   - `changed` checks that the path still exists, is still a folder and not a link (`fs::symlink_metadata`), and still sits at its real location (`fs::canonicalize(path) == path`).
   - `mounted_at` refuses a folder whose device differs from its parent's, which is a mount point.
   - The measure walk must have found no other volume inside the folder (`Measurement.other_volumes`), because `remove_dir_all` would cross into it.
   - A worktree must hold no other repo (`holds_repo`).
   - For a tool command, `Locate::still_reports` asks the tool again where its cache is. The step runs only when the tool still names this folder (PR #7, see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).
   - No open file may be inside the folder (see [ADR 0008](0008-in-use-check-with-lsof.md)). When `lsof` fails, this step and every later step are skipped.
   - For a worktree, git reads its identity once more, and a worktree without a backup must still have no uncommitted changes besides the files the catalog ignores, such as `.DS_Store` (see [ADR 0028](0028-identity-token.md)).
6. Reads free space (see [ADR 0009](0009-freed-space-with-statvfs.md)). If that fails, it skips the step.
7. Runs the cheap `off_limits` checks once more, right before the action.
8. Deletes the folder with `delete`, runs the tool command with a 10-minute limit (`CLEAN_TIME_LIMIT`), or removes the worktree with git. Then it reads free space again.
9. Records the step and its `StepResult`: `Done { freed }`, `Skipped { reason }` or `Failed { error, freed }`.

`SHARED_FOLDERS` lists the folders that hold the user's files or the system's, or that other apps share. Among them are the home folder, `~/Desktop`, `~/Documents`, `~/Downloads`, `~/Library`, `~/Library/Caches`, `~/.ssh`, `/`, `/usr`, `/opt/homebrew` and `/private`. PR #7 added the table because a tool's answer, or a variable such as `HOMEBREW_CACHE=~/Downloads`, could otherwise aim a low-risk delete at the user's files.

`delete` calls `fs::remove_dir_all`. When that fails with `PermissionDenied`, as it does on Go's read-only module cache, `delete` adds owner read, write and execute permission to the folder and to every folder inside it, and tries once more. It opens each folder from its parent's file descriptor with `O_NOFOLLOW | O_DIRECTORY` and changes it with `fchmod`, so it never follows a link and never changes a folder outside (PR #7).

The `plan_actions` and `execute_plan` commands in `src-tauri/src/lib.rs` call these two functions. `src/components/plan-dialog.tsx` shows the plan, its risks, its notes and the left-out items, then the outcome.

## Alternatives considered

- **Move to the Trash.** Rejected. The macOS Trash frees nothing until it is emptied, and Reclaim exists to free space. The plan dialog says "Deleted folders skip the Trash, so the space comes back at once." A Reclaim Trash that empties itself after some days came up in research and is not built.
- **Execute the plan the user reviewed.** Rejected. The core would trust data from the page. Selecting again from ids means the checks always run on what is on disk now.
- **Store the plan and compare inodes at execute time.** Not done for folders. Re-checks test what a folder must be now, not what it was at review. A cache folder deleted and rebuilt in between gets deleted, which is harmless for a cache. PR #6 flagged this for worktree deletion (CMG-133). PR #13 gives worktrees an identity per step, and PR #15 uses the same field for Docker objects (see [ADR 0028](0028-identity-token.md)).
- **Close the gap between the last check and `remove_dir_all`.** Declined in the review of PR #6. A process could swap the folder for a link after `changed` and before the delete. Such a process runs as the same user, so it can already delete the target itself.
- **One action type per kind of item, each with its own `plan` and `execute`.** The architecture proposal sketched an `Action` trait. A `StepAction` enum keeps every check in `recheck` and every action in one `match` in `run`.

## Consequences

- Deletes cannot be undone. These items offer `Delete` today: app caches, catalog caches without a clean command or whose tool is missing, build junk, and orphan worktrees. An orphan worktree is high risk, because git no longer knows it and nothing can back it up (PR #13).
- `MacOs::at` canonicalizes the home, cache and temp folders, so a home reached through a link, or written in another case, still passes the `canonicalize` check. If canonicalizing fails, the raw path is used and the check fails closed.
- `remove_dir_all` never follows symlinks. A folder that is a mount point, or has another volume mounted inside it, is skipped, so the delete never crosses into another volume.
- Each folder is measured twice, once for the plan and once right before its step. The second size is the one `estimated` and the history report.
- Selecting many items with one high-risk item among them fails the whole plan. The user must clean that item alone.
- `execute` runs only the steps the user approved. When an outer delete is skipped at run time, for example because a file in it is open, the items that the plan left out inside it are not tried.
