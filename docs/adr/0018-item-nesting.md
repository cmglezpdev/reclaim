# 0018. Items can nest: `parent` links them, and every sum counts only the outermost

## Status

Accepted. Landed in PR #8 (CMG-129). PR #9 applies the rule to plans.

Updated by [ADR 0031](0031-docker-items-path-and-size.md) in PR #15. A Docker object's `parent` is its VM disk, set by Docker's listing and not by path. The plan's rule for nested items ignores Docker steps.

## Context

PR #2 kept items from nesting (see [ADR 0006](0006-app-caches-one-item-per-folder.md)). Repos break that rule. A repo can hold another repo, a worktree, or a `node_modules` folder. The size of a folder includes everything inside it, because that is what deleting the folder frees. If the UI adds up a repo and the repo inside it, the inner one counts twice.

## Decision

Each item knows the nearest item whose folder holds it, in `Item.parent`. Sizes stay whole: a repo's size includes its nested items. Every total adds up only items that have no ancestor in the same total. A plan applies the same rule.

## How it works

- `link_parents` in `crates/core/src/registry.rs` runs at the end of `Registry::items`. It sorts the items by path and walks them with a stack of open folders. Each item's `parent` is the top of the stack whose path is a prefix of its own.
- `outermost(list, all)` in `src/lib/items.ts` keeps the items of `list` that have no ancestor in `list`, following `parent` through `all`. The section totals, the Overview totals and the selection total in `src/App.tsx` and `src/components/` all use it.
- `tree(list, all, order)` in the same file builds the rows of a section. An item hangs under its nearest ancestor that is in the list. A row's checkbox selects everything cleanable in the row and below it.
- `plan` in `crates/core/src/action.rs` counts a repeated id once. It sorts the items by path and leaves out any item inside another planned item, with "It is inside X, which the plan cleans already." The bulk high-risk check runs after this step (PR #9).

## Alternatives considered

- **No nesting, as in PR #2.** Not possible once repos, worktrees and build folders are listed. They nest on disk.
- **Subtract each child's size from its parent.** Rejected. The parent's number would no longer be what deleting it frees.

## Consequences

- Sections do not add up to the Overview. A worktree inside its repo's folder counts in the repo's size in Projects and on its own in Worktrees. Each section total is right on its own.
- `parent` is a relation by path. `group` is a relation by git (see [ADR 0021](0021-worktree-detection.md)). A worktree can have both, and they can differ.
