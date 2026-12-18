# 0016. Keep the last search in memory, and confirm a found folder before acting on it

## Status

Accepted. Landed in PR #8 (CMG-129). PR #9 extends the confirm step to the parent folder.

Updated by [ADR 0026](0026-remove-worktrees-with-git.md) in PR #13. `confirm` accepts a prunable worktree while git still lists it. Updated by [ADR 0032](0032-list-docker-once-per-search.md) in PR #15. Docker items are kept from the last search too, and `find` returns them without asking Docker.

Updated by [ADR 0044](0044-show-the-last-scan-on-launch.md). The last complete scan is kept on disk, and `Registry::restore` puts its found items back on launch. The search runs on launch only when that scan is from an earlier calendar day, or missing.

## Context

The home search takes one to two seconds. Commands such as `reveal_item`, `plan_actions` and `execute_plan` need to find an item by id, and they cannot afford a new search each time. But a remembered search can be stale. A repo may have been deleted, or a folder replaced by a symlink, since the search ran. A stale list must never authorize an action.

## Decision

The `Registry` keeps what the last search found. `Registry::items` and `Registry::find` read it. `find` checks a found item's folder again before it returns it. Folder identity is current, while facts are as of the last search.

## How it works

- `Registry` in `crates/core/src/registry.rs` holds `discovered: RwLock<Vec<Item>>`. Tauri hands commands a shared `&Registry`, so the field needs a lock to change. `RwLock` allows many readers or one writer.
- `Registry::discover` runs the search and replaces the list. `list_items` calls it, so the search runs on launch and on every **Rescan**.
- One search runs at a time. `discover` holds the `searching` mutex while it runs. A call that finds the mutex taken (`TryLockError::WouldBlock`) waits for the running search and keeps its result instead of starting another (PR #8). Two searches at once had run every git question twice. A search that panicked leaves the mutex poisoned, and `into_inner` takes it anyway, so one panic does not stop every later search.
- `Registry::items` returns the providers' items, which are listed fresh on each call, and the remembered ones. It keeps one item per path, and the first source wins.
- `Registry::find(id)` returns a provider's item as is, because providers list fresh on each call. For a found item, it calls `Discovery::confirm`, which:
  1. Checks that the path is still a real folder (`fs::symlink_metadata(...).is_dir()`).
  2. Reads the entries of the folder and of its parent folder, and runs every detector on them again, with `in_tool_folder` set as the search sets it.
  3. Runs `resolve` on each of the two results and checks that the same id comes out of one of them.
- The parent folder matters because build junk is recognized from its parent: a `node_modules` is junk only next to a `package.json` (PR #9).
- A prunable worktree has no folder. In PR #10, `confirm` never succeeded for it. Since PR #13, `confirm` accepts it while its folder is still gone and `git worktree list --porcelain` in its repo still lists it as prunable (`worktree::still_prunable`, see [ADR 0026](0026-remove-worktrees-with-git.md)). It offers no `Reveal`, so **Show in Finder** still refuses it.

## Alternatives considered

- **Search again for every command.** Rejected. It takes seconds, and a plan for one item does not need the whole home folder.
- **Trust the remembered list.** Rejected. A folder deleted or swapped for a link after the search could be revealed or planned.

## Consequences

- Facts such as "Last commit" or "Uncommitted changes" are as old as the last search. **Rescan** refreshes them.
- Verdicts are not kept in the `Registry`. Each scan asks again (see [ADR 0025](0025-background-inspection.md)).
- Found items that the user can clean are build junk, worktrees and orphan worktrees (PR #13). Repos and projects offer only `Reveal`.
