# 0047. Delete a whole project or repo, one at a time, from its details

## Status

Proposed.

## Context

Until now Reclaim only showed a project or a repo ([ADR 0015](0015-detector-design.md)). It cleaned the junk inside, such as `node_modules`, `bin` or `obj`, but never the folder itself. Users keep old projects they no longer need, and those folders are often the biggest items in Projects. Deleting one by hand means leaving Reclaim for Finder or a terminal, and nothing tells the user what of their work only that folder holds.

A whole project is different from junk:

- It holds the user's own files, which no tool makes again.
- A repo can hold work that is nowhere else: uncommitted changes, commits on no remote, and stashes.
- A repo's git folder holds the commits of its linked worktrees. Deleting the repo breaks every worktree and loses their commits.
- A project folder can hold other repos or worktrees, each with work of its own.

## Decision

- `project` and `git-repo` items offer a new action, `ActionKind::DeleteProject`, next to `Reveal`. Worktree items do not.
- The UI offers it only as a **Delete project** button in the item's details. It plans that one item. Checkboxes never select it, so a project's checkbox still selects only its junk.
- Planning it makes an ordinary `StepAction::Delete` step at `Risk::High`, so it runs through the same safe path as every other folder ([ADR 0007](0007-safe-action-path.md)).
- The step's notes say that the folder skips the Trash, and count the repo's uncommitted changes, commits on no remote, and stashes.
- A repo that linked worktrees use, or a folder that holds another repo or worktree, is left out with its reason.

## How it works

The action (`crates/core/src/item.rs`, `crates/core/src/detect.rs`):

- `ActionKind::DeleteProject` has no fields. It is separate from `Delete`, so the UI can tell it apart and keep checkboxes off it.
- `folder_item` gives every project and repo item `[Reveal, DeleteProject]`. `worktree::item` starts from `folder_item` and then replaces the actions of a worktree item, so worktrees keep their own actions ([ADR 0026](0026-remove-worktrees-with-git.md)).
- `cleaning` in `action.rs` turns `DeleteProject` into no step. Only `Registry::removals` plans it, so an item that it misses is left out with "Reclaim cannot clean it yet." and is never deleted by accident.

Planning (`Discovery::removals` in `crates/core/src/discover.rs`, and `crates/core/src/project.rs`):

- `Discovery::removals` now handles two groups: worktrees, as before, and items whose kind `project::is_whole` accepts (`project` and `git-repo`). It returns an empty map at once only when the plan holds neither.
- `project::deletion` returns `Result<Cleaning, String>`. `Ok` is a `Delete` step at `Risk::High` with no identity and no known size, so the plan measures the folder. `Err` leaves the item out with its reason.
- Every step gets the note "Reclaim deletes the whole folder, your own files included. It skips the Trash, so Reclaim cannot bring it back."
- A repo is left out when linked worktrees use it: "Its worktrees keep their commits in it. Remove them in Worktrees first." `worktree::git_dir` finds the git folder: the `.git` folder, or the folder that a `.git` file names, as `git init --separate-git-dir` makes. Any entry in its `worktrees` folder counts, also the record of a worktree whose folder is gone, until git prunes it. When the folder cannot be read, the repo is left out too.
- For a repo, `project::unsaved_work` asks git three questions through `Git::ask`, which runs no hook, file monitor or signature program the repo's config names ([ADR 0017](0017-git-facts-from-the-git-cli.md)):
  - Uncommitted changes: `worktree::Facts::changes`, the same count worktrees use. It runs `git status --porcelain=v1 -z --untracked-files=normal --ignore-submodules=dirty`, with the repo's clean filters turned off, and leaves out the names `[worktrees] ignore_changes` lists, such as `.DS_Store`.
  - Commits on no remote: `git rev-list --count --ignore-missing HEAD --branches --not --remotes`. It counts the commits that the checked-out commit or any local branch reaches and no remote-tracking branch does. With no remote it counts every commit.
  - Stashes: `git rev-list --walk-reflogs --count --ignore-missing refs/stash`. Each stash is one entry of the `refs/stash` reflog.
  - `--ignore-missing` makes git count 0 for a repo with no commits yet, or with no stash, where `HEAD` or `refs/stash` names nothing. Without it git fails.
  - A count above 0 adds a note, such as "Commits on no remote: 2. Only this folder holds them." When git is missing or one question fails, one note says "Reclaim could not check all of its uncommitted changes, unpushed commits and stashes. Check them yourself before you delete it." `status` refuses a repo with a `.gitmodules` file, so such a repo always gets this note.
- `holds_repo` in `action.rs` now also covers whole projects. `measure` counts each `.git` entry below the folder in `Measurement.repos`, but not the folder's own `.git`, which sits at depth 1 of the walk (`entry.depth > 1`). So a repo does not count itself, and a project or repo that holds another repo or worktree is left out: "It holds a submodule, or another repo or worktree, whose commits removing it could lose. Deinit, move or remove that one first." A checked-out submodule has a `.git` file, so it counts too.

Running (`execute`, `run` and `recheck` in `action.rs`) adds nothing:

- `execute` plans again from the ids, so `project::deletion` runs again. A worktree added since the review leaves the repo out.
- `recheck` compares the notes with the ones the user approved. A new commit, file or stash changes a count, so the step is skipped with "What Reclaim found about it changed since you reviewed the plan."
- Then the checks every folder gets: not a shared folder, still a real folder at its real location, no disk mounted at it or inside it, `holds_repo` on a fresh measurement, and no open file inside it (`lsof`, [ADR 0008](0008-in-use-check-with-lsof.md)).
- `delete` removes the folder with `fs::remove_dir_all`, and fixes read-only folders without following links. `statfs` measures what it freed ([ADR 0009](0009-freed-space-with-statvfs.md)), and the history records the step ([ADR 0010](0010-history-as-json-lines.md)).

Bulk is ruled out by the risk, not by new code. A plan with a high-risk item and any other item fails with `PlanError::BulkHighRisk` (`risky_in_bulk`). A project together with its own `node_modules` fails the same way. The UI never sends that pair, because the button plans one item.

The UI (`src/`):

- `cleanable` in `src/lib/items.ts` leaves out `deleteProject`, along with `reveal` and `start`. Checkboxes, the **Select all** box and the kind totals use it, so they never take a whole project.
- `src/components/item-details.tsx` shows **Delete project**, a shadcn `Button` with the `destructive` variant, when the item offers `deleteProject`. It calls the same `onClean(item)` as **Clean**, which opens the plan dialog for that one item. The **Clean** button still checks only `delete`, `runTool`, `removeWorktree` and `docker`.
- `src/components/plan-dialog.tsx` needs no change. The step is a `delete`, so the dialog says "Delete folder" and "Deleted folders skip the Trash, so the space comes back at once." It lists the notes under **Before you clean**.

Rust idioms in `project.rs`:

- `git?.ask(repo, args)?` inside a closure that returns `Option<u64>`. Each `?` returns `None` from the closure at once when its value is `None`, so "git is missing" and "git failed" need no `if`.
- `worktree::git_dir(repo).ok_or(unreadable)?` turns an `Option` into a `Result` with `unreadable` as the error, and `?` returns it. The function returns `Result<(), String>` and `unreadable` is a `&str`. `?` calls `From::from` on the error, and `String` implements `From<&str>`, so it converts by itself.
- `matches!(kind, "project" | "git-repo")` is a `match` that returns `true` when a pattern fits and `false` otherwise.

## Alternatives considered

- **Move the folder to the Trash instead.** Rejected. Reclaim exists to free space at once, and space in the Trash is not free until the user empties it. `statfs` would measure 0 bytes freed for every such step, so the outcome would report nothing. Every other Reclaim step deletes without the Trash, and the plan says so.
- **Offer it through the row checkbox, like junk.** Rejected. A project row's checkbox selects the junk inside it. If it also selected the project, the user who meant to clean `node_modules` would delete their work. The bulk rule would also reject any selection with more than one project. A separate button, in the details of one item, makes the intent explicit.
- **Reuse `ActionKind::Delete` for projects.** Rejected. The UI could not tell a whole project from junk, so checkboxes and the **Clean** button would offer it.
- **Let git remove the repo, or delete its linked worktrees with it.** Rejected. Git has no command that deletes a repo, and the worktrees have their own facts and verdicts in Worktrees. Asking the user to remove them there first keeps each removal reviewed.

## Consequences

- Reclaim now deletes the user's own work, which nothing can bring back. The safeguards are the single-item plan, the notes, the re-check of the notes before the step runs, and the checks that leave out repos with worktrees or with repos inside.
- A repo whose git folder is kept elsewhere (`--separate-git-dir`) keeps that git folder. Only the work tree and its `.git` file are deleted, so its commits and stashes survive, and the notes overstate the loss.
- A repo with a checked-out submodule is always left out, and one with a `.gitmodules` file always gets the "could not check" note.
- Untracked files that git ignores, such as `.env`, get no note. They are part of "your own files" in the always-on note.
- Tags that no remote holds get no note.
- A window of milliseconds stays between the last check and the delete, as for every folder.
