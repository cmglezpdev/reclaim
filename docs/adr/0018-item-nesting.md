# 0018. Items can nest: `parent` links them, and every sum counts only the outermost

## Why

Repos nest. A repo can hold another repo, a worktree, or a `node_modules` folder. A folder's size includes everything inside it, because that is what deleting the folder frees. If the UI adds up a repo and the repo inside it, the inner one counts twice.

## Decision

Each item knows the nearest item whose folder holds it, compared by whole path components. Sizes stay whole, so a repo's size includes its nested items. Every total adds up only items that have no ancestor in the same total.

A plan applies the same rule. An item inside a folder that the plan deletes whole is left out. An item inside a tool's clean command stays a step of its own, because the command may keep part of the folder. The scan measures each folder once (see [ADR 0005](0005-measuring-folder-sizes.md)).

## Rejected

- No nesting. Repos, worktrees and build folders nest on disk, so Reclaim cannot list them without it.
- Subtract each child's size from its parent. The parent's number would no longer be what deleting it frees.

## Limits

- Sections do not add up to the Overview. A worktree inside its repo's folder counts in the repo's size in Projects and on its own in Worktrees. Each section total is right on its own.
- `parent` is a relation by path, and `group` is a relation by git (see [ADR 0021](0021-worktree-detection.md)). A worktree can have both, and they can differ.
- A Docker object's parent comes from Docker's listing, not from a folder that holds it.
