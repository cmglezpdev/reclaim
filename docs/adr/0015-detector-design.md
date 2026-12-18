# 0015. Detectors look at names, and return items or project kinds

## Status

Accepted. Landed in PR #8 (CMG-129). PR #9 adds `BuildJunk`, and PR #10 adds worktrees to `GitRepos`. Updated by [ADR 0047](0047-delete-whole-projects.md): project and repo items can be deleted whole.

## Context

The home search passes through about 150,000 folders (see [ADR 0014](0014-search-the-home-folder.md)). For each one, several pieces of code want to say what it is: a git repo, a Node project, a `node_modules` folder, a worktree. One folder can be several things at once. Reading files or running programs per folder would make the search far too slow.

## Decision

A `Detector` (`crates/core/src/detect.rs`) sees one folder as a `DirView`, the names and types of its entries, and returns a list of `Detection` values. It reads no file, except that `GitRepos` reads a `.git` file and checks the folder it points to. Expensive facts come later, outside the search.

## How it works

```rust
pub trait Detector: Send + Sync {
	fn id(&self) -> &'static str;
	fn detect(&self, dir: &DirView) -> Vec<Detection>;
}
```

- `DirView` holds `path`, `entries` (each an `Entry` with a `name: OsString` and a `kind: EntryKind`, which is `Folder`, `File` or `Link`) and `in_tool_folder`. `in_tool_folder` is true inside a hidden folder of home, such as `~/.vscode`, but not inside a worktree kept there (PR #10, see [ADR 0014](0014-search-the-home-folder.md)).
- `Detection` has two variants:
  - `Item(Box<Item>)`: the folder, or one of its entries, is an item. An item at the folder's own path owns everything found below it. An item at an entry's path, such as `node_modules`, is never entered.
  - `ProjectKind(String)`: the folder holds a project of this kind, such as `Node`.
- `Item` is boxed because an enum is as big as its largest variant, and clippy rejected the size once `Item` grew (PR #11).
- The detectors:
  - `GitRepos`: a `.git` folder makes a `git-repo` item, except in a tool folder. A `.git` file is read in Rust, without git (PR #10, see [ADR 0021](0021-worktree-detection.md)):
    - It makes a worktree item when it points into a repo's `.git/worktrees`, in a tool folder too.
    - It makes a `git-repo` item when it points to the repo's own git folder kept elsewhere, as `git init --separate-git-dir` makes (`worktree::has_separate_git_dir`). Tool folders are skipped.
    - A submodule's `.git` file, which points into a git folder's `modules`, makes nothing. The folder is part of the repo around it.
  - `ProjectMarkers`: each `[[marker]]` of `catalog/projects.toml` names a kind and the entries that give it away, such as `package.json` for `Node` or `*.csproj` for `.NET`. Links do not count. Tool folders are skipped.
  - `BuildJunk`: build folders next to their project's file (PR #9, see [ADR 0019](0019-build-junk-needs-a-marker.md)).
- `Discovery::parse` builds the detector list as `Vec<Box<dyn Detector>>` from the catalog. `Box<dyn Detector>` is a pointer to any type that implements `Detector`, so one list holds detectors of different types.
- `resolve` in `discover.rs` is a pure function from what the search found to items. It sorts folders by path and keeps a stack of owners:
  - An item at a folder's path becomes an owner.
  - When no item owns project kinds, they make a `project` item at the outermost folder that has markers. They used to become a `Project types` fact on the nearest owner; [ADR 0043](0043-languages-and-frameworks.md) replaced it with `Languages` and `Frameworks`.
  - Items found as entries take their section, group and last change from the nearest owner, so a worktree's `node_modules` is listed under the worktree.
- `folder_item` builds the item for a repo or project: section `Projects`, `Risk::High`, and only `Reveal`. Reclaim never deletes a repo or a project. [ADR 0047](0047-delete-whole-projects.md) changes this: `folder_item` adds `DeleteProject`, and the user can delete projects and repos with their own Delete checkbox. A worktree item starts from `folder_item` and gets the Worktrees section, its repo as `group`, and its own actions (`worktree::item`).

## Alternatives considered

- **`detect` returns `Option<Detection>`.** The architecture proposal had this. Rejected, because one .NET folder holds both `bin` and `obj`, which are two items.
- **One class per kind of folder.** Rust has no classes, and a folder that is both a repo and a Node project would have to pick one. Here each detector adds what it sees to the same folder.
- **Detectors that read files or run programs.** Rejected for the search. Facts that need `git` run once per item after the walk, and the network questions run after the list shows (see [ADR 0025](0025-background-inspection.md)).

## Consequences

- A new kind of project with only marker files is one catalog entry. A kind that needs logic is one more `Detector` in `Discovery::parse`.
- Detectors run again in `Discovery::confirm` before an action (see [ADR 0016](0016-discovery-cache-and-confirm.md)), so they must stay cheap.
- `resolve` decides ownership by path order only. A project inside a repo adds its kinds to the repo instead of becoming its own item.
