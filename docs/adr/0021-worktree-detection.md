# 0021. Find worktrees from their `.git` files and from `git worktree list`, grouped by repo

## Status

Accepted. Landed in PR #10 (CMG-131).

Updated by [ADR 0026](0026-remove-worktrees-with-git.md) in PR #13. Linked and prunable worktrees offer `RemoveWorktree`, and orphans offer `Delete`. `Discovery::confirm` accepts a prunable record while git lists it. An orphan whose repo moved gets a `Repair` fact with the `git worktree repair` command, which Reclaim still never runs.

## Context

AI coding tools and `git worktree add` leave many worktrees behind, each with a full checkout and often its own `node_modules`. They live anywhere: inside the repo (`.claude/worktrees`), in tool folders (`~/.t3/worktrees`, `~/.codex/worktrees`), or in `/tmp`. Some outlive their repo. Some are gone from disk while the repo still keeps a record of them. The user needs to see all of them, grouped by the repo they came from.

## Decision

Reclaim finds worktrees two ways:

1. The home search reads each `.git` file in Rust, without running git, and recognizes linked and orphan worktrees anywhere under home, tool folders included.
2. Every repo found, and every repo a linked worktree points to, runs `git worktree list --porcelain`. That adds what the walk cannot see: worktrees outside home or in skipped folders, and prunable records.

Each worktree is one of three states, and each state is its own item kind. `Item.group` holds the repo's folder.

## How it works

Reading a `.git` file (`link` in `crates/core/src/worktree.rs`):

- The first line of a linked worktree's `.git` file is `gitdir: <repo>/.git/worktrees/<name>`. Reclaim joins a relative target to the folder and removes `..` without asking the disk (`normalize`).
- The target's parent must be named `worktrees`. The folder above that is the repo's git folder. When that folder is named `.git`, the repo is its parent. Otherwise it is a bare repo such as `app.git`, which is the repo itself.
- A submodule's `.git` file points into `.git/modules`, and an unreadable file returns nothing. Such a folder makes no item and stays part of the repo around it.

The three states (`State`):

| State      | Kind                | When                                                                 | Risk                                                          | Actions  |
| ---------- | ------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------- | -------- |
| `Linked`   | `git-worktree`      | The folder and the repo's record both exist.                         | `Medium` with no changes and no unpushed commits, else `High` | `Reveal` |
| `Orphan`   | `orphan-worktree`   | The folder exists, and the record its `.git` file points to is gone. | `High`                                                        | `Reveal` |
| `Prunable` | `prunable-worktree` | The repo keeps a record, and the folder is gone.                     | `Low`                                                         | None     |

Asking git (`Facts::listed_elsewhere`):

- Reclaim sorts and dedups the repos, then asks each one in parallel with rayon's `par_iter().flat_map_iter(...)`.
- `parse_list` reads the porcelain output. Entries are separated by blank lines, and Reclaim skips the first, which is the repo's own folder. From each other entry it reads the `worktree <path>` line, the `branch refs/heads/<name>` line, and a `prunable` line.
- A worktree that the walk already found is not added twice.

Grouping and facts:

- `Item.group` is the repo folder as text. `src/components/section-view.tsx` lists one tree per group with its count and size, through `groups` in `src/lib/items.ts`. The UI never knows these are worktrees.
- Items found inside a worktree, such as its `node_modules`, take the worktree's section and group, so they hang under it.
- `Facts::describe` puts the facts first: `Branch`, `Uncommitted changes`, `Unpushed commits`, `In use`, `Created by` and `Repo` for a linked worktree, with fewer for the other states. The git questions are in [ADR 0017](0017-git-facts-from-the-git-cli.md). `In use` and `Created by` are in [ADR 0022](0022-worktree-in-use-and-creator.md).
- `Facts::changes` ignores names that match `[worktrees] ignore_changes`: `.watchman-cookie-*` and `.pnpm-store`. A rename or copy in `git status -z` output has a second path entry, which the count skips.
- A prunable worktree measures 0 B, because `measure` treats a missing root as empty. `Discovery::confirm` never succeeds for it, so plans and **Show in Finder** refuse it.

## Alternatives considered

- **Only `git worktree list`.** Rejected. It needs the repo first, so it cannot see an orphan whose repo is gone or no longer lists it.
- **Only the walk.** Rejected. It cannot see worktrees outside home, in skipped folders such as `/tmp`, or prunable records.
- **Run git on every `.git` file during the walk.** Rejected. Reading one small file in Rust keeps the walk free of child processes.

## Consequences

- On the test Mac, PR #10 found 11 worktrees in 5 repo groups: 8 linked and 3 orphans. The discovery median went from 1.77 s to 1.90 s.
- A worktree folder moved by hand is listed as linked at its new path and as prunable at its old one. `git worktree repair` fixes that. Reclaim never runs it.
- A worktree inside its repo's folder has `parent` set to the repo by path and `group` set to the repo by git (see [ADR 0018](0018-item-nesting.md)).
- Worktrees in tool folders such as `~/.t3` are listed with their facts. Their `node_modules` and project types are not, because those detectors skip tool folders.
- Deleting worktrees comes with CMG-133. Today a worktree offers only `Reveal`.
