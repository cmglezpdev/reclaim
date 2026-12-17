# 0021. Find worktrees from their `.git` files and from `git worktree list`, grouped by repo

## Status

Accepted. Landed in PR #10 (CMG-131). PR #11 adds `prunable_folder`, so a prunable record whose folder is blocked or cannot be reached is `High` risk too.

Updated by [ADR 0026](0026-remove-worktrees-with-git.md) in PR #13. Linked and prunable worktrees offer `RemoveWorktree`, and orphans offer `Delete`. `Discovery::confirm` accepts a prunable record while git lists it. An orphan whose repo moved gets a `Repair` fact with the `git worktree repair` command, which Reclaim still never runs.

## Context

AI coding tools and `git worktree add` leave many worktrees behind, each with a full checkout and often its own `node_modules`. They live anywhere: inside the repo (`.claude/worktrees`), in tool folders (`~/.t3/worktrees`, `~/.codex/worktrees`), or in `/tmp`. Some outlive their repo. Some are gone from disk while the repo still keeps a record of them. The user needs to see all of them, grouped by the repo they came from.

## Decision

Reclaim finds worktrees two ways:

1. The home search reads each `.git` file in Rust, without running git, and recognizes linked and orphan worktrees anywhere under home, tool folders included.
2. Every repo that keeps worktree records runs `git worktree list --porcelain`. That covers every repo found and every repo a linked worktree points to. It adds what the walk cannot see: worktrees outside home or in skipped folders, and prunable records.

Each worktree is one of three states, and each state is its own item kind. `Item.group` holds the repo's folder.

## How it works

Reading a `.git` file (`link` in `crates/core/src/worktree.rs`):

- The first line of a linked worktree's `.git` file is `gitdir: <repo>/.git/worktrees/<name>`, the worktree's record. Reclaim joins a relative target to the folder and removes `..` without asking the disk (`normalize`).
- The record's parent must be named `worktrees`, and the record must hold a `commondir` file or be gone. A gone record is how an orphan looks. The `commondir` check keeps a submodule kept under a folder named `worktrees` from passing as a worktree.
- The folder above `worktrees` is the repo's git folder. When that folder is named `.git`, the repo is its parent. Otherwise it is a bare repo such as `app.git`, which is the repo itself.
- A submodule's `.git` file points into a git folder's `modules`, and an unreadable file returns nothing. Such a folder makes no item and stays part of the repo around it.
- Any other `.git` file that points to a folder is a repo whose git folder lives elsewhere, as `git init --separate-git-dir` makes. `has_separate_git_dir` lists it as a `git-repo` with git facts.

The three states (`State`):

| State      | Kind                | When                                                                 | Risk                                                               | Actions                    |
| ---------- | ------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------ | -------------------------- |
| `Linked`   | `git-worktree`      | The folder and the repo's record both exist.                         | `Medium` with no changes and no unpushed commits, else `High`      | `Reveal`, `RemoveWorktree` |
| `Orphan`   | `orphan-worktree`   | The folder exists, and the record its `.git` file points to is gone. | `High`                                                             | `Reveal`, `Delete`         |
| `Prunable` | `prunable-worktree` | The repo keeps a record, and git cannot reach the folder.            | `Low` when the folder is gone, `High` when it may still hold files | `RemoveWorktree`           |

Git calls a worktree prunable when it cannot reach its `.git` file, which does not always mean the folder is gone. `prunable_folder` reads the folder's metadata and tells the cases apart:

- Not found, or a path that runs through a file: the folder is gone.
- Still there without its `.git` file, on a disk under `/Volumes` that is not mounted (`on_missing_disk`), blocked by permissions or macOS privacy settings, or unreachable for another reason, such as a disk that fails to read. The folder may still hold the user's files, so the risk is `High` and the `Folder` fact says which case it is.

Asking git (`Facts::listed_elsewhere`):

- Reclaim asks only repos that have a `.git/worktrees` folder, or a `worktrees` folder for a bare repo. Git keeps a record for each worktree until it is pruned, so a repo without that folder has nothing to list. On the test Mac this saved about 50 git calls.
- Reclaim sorts and dedups the repos, then asks each one in parallel with rayon's `par_iter().flat_map_iter(...)`. Each repo returns a plain `Vec`, and `flat_map_iter` joins those lists into one stream without making each list parallel too.
- `parse_list` reads the porcelain output. Entries are separated by blank lines, and Reclaim skips the first, which is the repo's own folder. From each other entry it reads the `worktree <path>` line, the `branch refs/heads/<name>` line, and a `prunable` line.
- A worktree that the walk already found is not added twice. The old path in a found worktree's record counts as found too (`recorded_path`). A worktree moved by hand keeps its old path in its record, and git lists that path as prunable. Pruning it would cut the moved worktree off from its repo. Newer git can write the record's path relative to the record, as `worktree.useRelativePaths` does, and `recorded_path` reads both forms.

Grouping and facts:

- `Item.group` is the repo folder as text. `src/components/section-view.tsx` lists one tree per group with its count and size, through `groups` in `src/lib/items.ts`. The UI never knows these are worktrees.
- Items found inside a worktree, such as its `node_modules`, take the worktree's section and group, so they hang under it.
- Inside a worktree, the search treats tool folders such as `~/.t3/worktrees` as the user's own. Detectors run there, so a worktree's `node_modules` and project types are listed like any project's. `Discovery::confirm` does the same.
- `Facts::describe` puts the worktree facts before any others:
  - A linked worktree gets `Branch`, `Uncommitted changes`, `Unpushed commits`, `In use`, `Created by` and `Repo`.
  - An orphan gets `Repo`, `In use` and `Created by`. `Repo` says whether the repo no longer lists it, is on a disk that is not connected, or is gone.
  - A prunable worktree gets `Folder`, `Created by`, `Repo`, and the `Branch` from `git worktree list`.
- The git questions are in [ADR 0017](0017-git-facts-from-the-git-cli.md). `In use` and `Created by` are in [ADR 0022](0022-worktree-in-use-and-creator.md).

Uncommitted changes (`Facts::changes` and `Facts::status`):

- Reclaim runs `git status --porcelain=v1 -z --untracked-files=normal --ignore-submodules=dirty`. `--untracked-files=normal` counts new files even when the repo sets `status.showUntrackedFiles=no`.
- `git status` runs the clean filters the config names on files whose times changed. `repo_filters` lists the filters from the repo's own config with `git config --show-scope --name-only --get-regexp '^filter\..*\.(clean|process|required)$'`. Each one is set to nothing with `-c filter.<name>.<setting>=` before `status`, and `required` is set to `false`. Filters from the global or system config, such as Git LFS, stay, because the user set them up for all repos.
- The answer is unknown when the worktree has a `.gitmodules` file, since git would run each submodule's own filters. It is also unknown when a filter name holds `=`, which `-c` cannot set.
- The count leaves out names that match `[worktrees] ignore_changes` in `crates/core/catalog/projects.toml`: `.watchman-cookie-*`, `.pnpm-store` and `.DS_Store`. A rename or copy in `git status -z` output has a second path entry, which the count skips. The loop is `while let Some(entry) = entries.next()` and not a `for` loop, because a `for` loop borrows the iterator for the whole loop and so cannot call `entries.next()` inside it to skip that entry.

Unpushed commits (`Facts::unpushed`):

- With an upstream, Reclaim counts `git rev-list --count @{upstream}..HEAD`.
- Without one, it counts the commits on no remote and on no other local branch: `git rev-list --count HEAD --not --remotes --exclude=<branch> --branches`. The `--exclude=<branch>` part is there only when a branch is checked out. Removing a worktree keeps every branch, so a commit that another branch holds is not lost. Without the `--branches` part, every worktree of a repo with no remote showed all of `main`'s commits as unpushed.
- The fact says why there is no upstream: the branch never had one, the remote branch it tracked is gone (as after a merged pull request whose branch was deleted), or no branch is checked out.

A prunable worktree measures 0 B, because `measure` treats a missing root as empty.

## Alternatives considered

- **Only `git worktree list`.** Rejected. It needs the repo first, so it cannot see an orphan whose repo is gone or no longer lists it.
- **Only the walk.** Rejected. It cannot see worktrees outside home, in skipped folders such as `/tmp`, or prunable records.
- **Run git on every `.git` file during the walk.** Rejected. Reading one small file in Rust keeps the walk free of child processes.
- **Turn off every clean filter before `git status`.** Rejected in PR #10. Git LFS files then read as changed when only their times changed, so clean worktrees read `High`. Only the repo's own filters are turned off.
- **Call every prunable record `Low` risk.** Rejected in PR #10. A record git cannot reach can still have a folder full of the user's files, such as one on a disk that is not connected.

## Consequences

- On the test Mac, the final PR #10 found 23 worktrees, 20 linked and 3 orphans, in 56 repos. Discovery went from 1.77-2.12 s on `main` to 2.55-2.68 s. `git status` took at most 0.05 s per worktree. The extra time is likely the count of git calls (inferred): about six in a row per worktree, each at least 20 ms because `process::run` checks for a finished child every 20 ms.
- A worktree moved by hand inside the search is listed once, as linked, at its new path. One moved outside the search still leaves a `Low` risk prunable record. Removing that record deletes only git's record, never the folder or the branch. `git worktree repair` links it again. Reclaim never runs it.
- A worktree inside its repo's folder has `parent` set to the repo by path and `group` set to the repo by git (see [ADR 0018](0018-item-nesting.md)).
- A worktree of a submodule, or of a repo whose git folder lives elsewhere, is grouped under that git folder and not under the repo folder.
- A worktree with submodules reads `Unknown` for uncommitted changes, so it is `High` risk.
- Removing worktrees is in [ADR 0026](0026-remove-worktrees-with-git.md).
