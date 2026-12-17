# 0003. One generic `Item`, and sections are filters

## Status

Accepted. Landed in PR #1 (CMG-124). PRs #8 to #11 add fields.

Updated by [ADR 0031](0031-docker-items-path-and-size.md) in PR #15. `Item.size` comes back as an optional size that the item's source knows, and `ItemId::named` names items that are not folders.

## Context

Reclaim lists many kinds of things: app caches, tool caches, repos, projects, build folders, worktrees and Docker objects. Each kind has its own facts and actions. If the UI knew each kind, every new kind would need new screens and new branches in React code.

One folder can also be several things at once, such as a git repo that is also a Node project.

## Decision

The core turns everything into one struct, `Item` (`crates/core/src/item.rs`). The UI knows only items. A section of the sidebar is a filter on `Item.section`, not a screen of its own.

## How it works

The fields of `Item`:

| Field          | Type                | What it holds                                                                                                                                                                                                   |
| -------------- | ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `id`           | `ItemId`            | `ItemId::new(kind, path)`, the string `kind:path`. The UI sends it back to name the item. Since PR #15, an item that is not a folder uses `ItemId::named(kind, name)`.                                          |
| `kind`         | `String`            | What the item is, such as `app-cache`, `git-repo` or `node-modules`.                                                                                                                                            |
| `name`, `path` | `String`, `PathBuf` | What the UI shows, and where the item's bytes are: its folder, or for a Docker object, the disk file of Docker's VM.                                                                                            |
| `size`         | `Option<Bytes>`     | `None` for a folder. The size that the item's source knows, such as Docker's size of an image. PR #15, see [ADR 0031](0031-docker-items-path-and-size.md).                                                      |
| `section`      | `Section`           | `Caches`, `Projects`, `Worktrees` or `Docker`.                                                                                                                                                                  |
| `risk`         | `Risk`              | `Low`, `Medium` or `High`: how much the user could lose.                                                                                                                                                        |
| `facts`        | `Vec<Fact>`         | Labeled values. `FactValue` is `Text(String)` or `Bytes(Bytes)`.                                                                                                                                                |
| `actions`      | `Vec<ActionKind>`   | What the UI may offer. `Reveal` and `Delete` since PR #1, `RunTool { command, locate }` and `Unavailable { reason }` since PR #7, `RemoveWorktree` since PR #13, `Docker` and `Start { command }` since PR #15. |
| `parent`       | `Option<ItemId>`    | The nearest item whose folder holds this one. PR #8, see [ADR 0018](0018-item-nesting.md).                                                                                                                      |
| `last_change`  | `Option<Timestamp>` | PR #9, see [ADR 0020](0020-last-change.md).                                                                                                                                                                     |
| `group`        | `Option<String>`    | What the UI lists the item under, such as a worktree's repo. PR #10, see [ADR 0021](0021-worktree-detection.md).                                                                                                |
| `verdict`      | `Option<Verdict>`   | Whether removing it is safe. PR #11, see [ADR 0024](0024-safe-to-delete-verdict.md).                                                                                                                            |

- A folder's size is not on the item. It is known only after the scan measures the folder, so it travels in `ScanEvent` (see [ADR 0005](0005-measuring-folder-sizes.md)). PR #2 removed `Item.size`. PR #15 brought it back as `Option<Bytes>`, only for items whose source already knows the size, and the scan sends that size in a `ScanEvent` too.
- The React side filters by section (`items.filter((item) => item.section === view)` in `src/App.tsx`) and renders every section with the same components. It groups rows by `group` and nests them by `parent`. Neither needs to know the kind.
- Kind-specific details reach the UI as facts, such as `Last commit` or `Uncommitted changes`, and as actions.

## Alternatives considered

- **A type per kind.** In TypeScript that is a union with one member per kind, and in Rust an enum or one struct per kind. The UI would need a branch per kind, and a folder that is both a repo and a Node project would have to pick one type. Rejected.
- **A size field on `Item` for every item.** Rejected in PR #2. The list appears before any folder is measured, so the field would be empty or stale. The optional `size` of PR #15 holds only a size that is known when the item is listed.

## Consequences

- Adding a kind means producing items in the core. The UI changes only when it needs a new generic feature, such as grouping.
- Facts are text for people. Code must not parse them. When the verdict needed "in use", PR #11 added a typed `InUse` in `crates/core/src/worktree.rs` instead of reading the fact's text.
- `ItemId::new` builds the id from a path. An item that has no folder of its own, such as a Docker volume, gets its id from `ItemId::named` with a name from its source (PR #15).
