# 0018. Items can nest: `parent` links them, and every sum counts only the outermost

## Status

Accepted. Landed in PR #8 (CMG-129). PR #9 applies the rule to plans.

Updated by [ADR 0031](0031-docker-items-path-and-size.md) in PR #15. A Docker object's `parent` is its VM disk, set by Docker's listing and not by path. The plan's rule for nested items ignores Docker steps.

## Context

PR #2 kept items from nesting (see [ADR 0006](0006-app-caches-one-item-per-folder.md)). Repos break that rule. A repo can hold another repo, a worktree, or a `node_modules` folder. The size of a folder includes everything inside it, because that is what deleting the folder frees. If the UI adds up a repo and the repo inside it, the inner one counts twice.

## Decision

Each item knows the nearest item whose folder holds it, in `Item.parent`. Sizes stay whole: a repo's size includes its nested items. Every total adds up only items that have no ancestor in the same total. A plan applies the same rule, and the scan measures each folder once.

## How it works

- `link_parents` in `crates/core/src/registry.rs` runs in `Registry::merged`, which `Registry::items` and `Registry::find` call after they drop a second item at the same path. It sorts the items by path and walks them with a stack of open folders. Each item's `parent` is the top of the stack whose path is a prefix of its own. `Path::starts_with` compares whole components, so `/a/bc` is not inside `/a/b`.
- `parentsOf(all)` in `src/lib/items.ts` maps each item id to its parent id. `outermost(list, parents)` keeps the items of `list` that have no ancestor in `list`, following that map. The section totals and kind cards in `src/components/section-view.tsx`, the Overview in `src/components/overview.tsx`, the row totals in `src/components/items-table.tsx` and the selection total in `src/App.tsx` all use it.
- `tree(list, parents, order)` in the same file builds the rows of a section. An item hangs under its nearest ancestor that is in the list. A row's checkbox selects everything cleanable in the row and below it. When nothing there is cleanable the checkbox is off, and hovering it says why: for a repo or project, that nothing inside can be cleaned. A project's own Delete checkbox selects the project itself ([ADR 0047](0047-delete-whole-projects.md)).
- `plan` in `crates/core/src/action.rs` counts a repeated id once and sorts the items by path, so outer folders come first. Then:
  - The bulk high-risk check runs on every selected item, nested ones included (PR #9).
  - An item inside a step that deletes its whole folder (`StepAction::Delete` or `RemoveWorktree`) is left out with "It is inside X, which the plan deletes."
  - An item inside a tool's clean command stays a step of its own, because the command may keep part of the folder.
  - `Plan.total` adds only the steps that no other step holds, so a step inside a tool step counts once.
- `scan` in `crates/core/src/measure.rs` measures the deepest items first. An outer item adds the sizes of the items inside it instead of reading those folders again (PR #9). When the inner walk met a file with several hard links, such as a pnpm `node_modules`, the outer walk reads that folder again, so each linked file counts once.

## Alternatives considered

- **No nesting, as in PR #2.** Not possible once repos, worktrees and build folders are listed. They nest on disk.
- **Subtract each child's size from its parent.** Rejected. The parent's number would no longer be what deleting it frees.

## Consequences

- Sections do not add up to the Overview. A worktree inside its repo's folder counts in the repo's size in Projects and on its own in Worktrees. Each section total is right on its own.
- `parent` is a relation by path. `group` is a relation by git (see [ADR 0021](0021-worktree-detection.md)). A worktree can have both, and they can differ.
