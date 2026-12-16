# 0003. One generic `Item`, and sections are filters

## Status

Accepted. Landed in PR #1 (CMG-124). PRs #8 to #11 add fields.

Updated by [ADR 0031](0031-docker-items-path-and-size.md) in PR #15. `Item.size` comes back as an optional size that the item's source knows, and `ItemId::named` names items that are not folders.

## Context

Reclaim lists many kinds of things: app caches, tool caches, repos, projects, build folders and worktrees, with Docker next. Each kind has its own facts and actions. If the UI knew each kind, every new kind would need new screens and new branches in React code.

One folder can also be several things at once, such as a git repo that is also a Node project.

## Decision

The core turns everything into one struct, `Item` (`crates/core/src/item.rs`). The UI knows only items. A section of the sidebar is a filter on `Item.section`, not a screen of its own.

## How it works

The fields of `Item`:

| Field          | Type                | What it holds                                                                                                    |
| -------------- | ------------------- | ---------------------------------------------------------------------------------------------------------------- |
| `id`           | `ItemId`            | `ItemId::new(kind, path)`, the string `kind:path`. The UI sends it back to name the item.                        |
| `kind`         | `String`            | What the item is, such as `app-cache`, `git-repo` or `node-modules`.                                             |
| `name`, `path` | `String`, `PathBuf` | What the UI shows, and the folder.                                                                               |
| `section`      | `Section`           | `Caches`, `Projects`, `Worktrees` or `Docker`.                                                                   |
| `risk`         | `Risk`              | `Low`, `Medium` or `High`: how much the user could lose.                                                         |
| `facts`        | `Vec<Fact>`         | Labeled values. `FactValue` is `Text(String)` or `Bytes(Bytes)`.                                                 |
| `actions`      | `Vec<ActionKind>`   | `Reveal`, `Delete` or `RunTool { command }`.                                                                     |
| `parent`       | `Option<ItemId>`    | The nearest item whose folder holds this one. PR #8, see [ADR 0018](0018-item-nesting.md).                       |
| `last_change`  | `Option<Timestamp>` | PR #9, see [ADR 0020](0020-last-change.md).                                                                      |
| `group`        | `Option<String>`    | What the UI lists the item under, such as a worktree's repo. PR #10, see [ADR 0021](0021-worktree-detection.md). |
| `verdict`      | `Option<Verdict>`   | Whether removing it is safe. PR #11, see [ADR 0024](0024-safe-to-delete-verdict.md).                             |

- Sizes are not a field. A size is known only after the scan measures the item, so it travels in `ScanEvent` (see [ADR 0005](0005-measuring-folder-sizes.md)). PR #2 removed `Item.size`.
- The React side filters by section (`items.filter((item) => item.section === view)` in `src/App.tsx`) and renders every section with the same components. It groups rows by `group` and nests them by `parent`. Neither needs to know the kind.
- Kind-specific details reach the UI as facts, such as `Last commit` or `Uncommitted changes`, and as actions.

## Alternatives considered

- **A type per kind.** In TypeScript that is a union with one member per kind, and in Rust an enum or one struct per kind. The UI would need a branch per kind, and a folder that is both a repo and a Node project would have to pick one type. Rejected.
- **A size field on `Item`.** Rejected in PR #2. The list appears before any folder is measured, so the field would be empty or stale.

## Consequences

- Adding a kind means producing items in the core. The UI changes only when it needs a new generic feature, such as grouping.
- Facts are text for people. Code must not parse them. When the verdict needed "in use", PR #11 added a typed `InUse` in `crates/core/src/worktree.rs` instead of reading the fact's text.
- `ItemId` is built from a path. An item that has no folder needs a different key.
