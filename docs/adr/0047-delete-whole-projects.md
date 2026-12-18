# 0047. Delete whole projects and repos, picked one by one in the table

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
- The table offers it as a **Delete** checkbox on each project and repo row. That checkbox selects the project itself. The row's select checkbox still selects only the junk inside, and **Select all** never takes a project.
- Planning it makes an ordinary `StepAction::Delete` step at `Risk::High`, so it runs through the same safe path as every other folder ([ADR 0007](0007-safe-action-path.md)).
- A plan can delete several whole projects, and clean other items with them. Every other high-risk item is still planned alone.
- The review plan groups the steps by project. Each project has a **Clean** | **Delete project** switch, and a project it deletes shows its notes in red.
- The step's notes say that the folder skips the Trash, and count the repo's uncommitted changes, commits on no remote, and stashes.
- A repo that linked worktrees use, or a folder that holds another repo or worktree, is left out with its reason.

## How it works

The action (`crates/core/src/item.rs`, `crates/core/src/detect.rs`):

- `ActionKind::DeleteProject` has no fields. It is separate from `Delete`, so the UI can tell it apart and keep the select checkboxes off it.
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

Several projects in one plan (`risky_in_bulk` in `action.rs`):

- A plan with a high-risk item and any other item fails with `PlanError::BulkHighRisk`. A `Delete` step of a `project` or `git-repo` item is exempt, in `plan` and in `execute`. Worktrees, and every other high-risk item, keep the one-at-a-time rule.
- The exemption is safe because the user picks each project with its own checkbox, never with **Select all** or a kind card, and the review shows each project apart with its own notes.
- A project together with its own `node_modules` plans as one step. `plan` leaves the `node_modules` out with "It is inside app, which the plan deletes."
- A project together with a high-risk worktree still fails, and names the worktree.

The table (`src/components/items-table.tsx`):

- `cleanable` in `src/lib/items.ts` leaves out `deleteProject`, along with `reveal` and `start`. The select checkboxes, **Select all** and the kind cards use it, so they never take a whole project.
- A **Delete** column shows when a row of the table offers `deleteProject`. It sits right after the select checkbox, so a row's two checkboxes sit together at its start, and its header is a red trash icon. On such a row it holds a shadcn `Checkbox`, red when checked, with the tooltip "Delete the whole project". It adds or takes the project's id in the same selection as every other checkbox, so **Review plan** plans it with the rest.
- A project is either cleaned or deleted, never both. `pick` in `src/lib/plan.ts` applies every checkbox to the selection, and the last one checked wins. Checking a project's Delete box drops what is selected inside it, and checking anything inside drops the project. **Select all** works the same way, so it turns the selected projects back to cleaning.
- The header row sticks to the top of the view while its table scrolls past, so the column names stay in sight in a long list. Sticky cells need no scrolling box between them and the view, so the table drops the `overflow-x-auto` of the shadcn `Table` container, and the view's top padding moves inside the scrolling box, so the header sticks flush to the top.

The review plan (`src/components/plan-dialog.tsx`, `src/lib/plan.ts`):

- `groupSteps` puts each step under the outermost item that offers `deleteProject` and whose folder holds it. A group is in Delete mode when the project's own step is in the plan. Steps in no project, such as caches, worktrees or Docker, come last, under **Outside projects**.
- One table shows the groups. A group's header has the project's icon, name, the size of its steps, its full path, and a shadcn `ToggleGroup` with **Clean** and **Delete project**. The path wraps rather than cuts off, because two projects can share a name.
- In Clean mode the rows are the junk, named by their path inside the project, such as `web/node_modules`. In Delete mode one row, named by the project, says "Delete whole folder", with the project's size and High risk, and the step's notes follow in red: the Trash note and the counts of uncommitted changes, unpushed commits and stashes.
- Switching a group calls `switchTo`. Delete adds the project's id and takes away the junk inside it. Clean takes the project away and adds every cleanable item inside the project, in its section. `App` applies the change to the selection, so the table shows it too, and to the dialog's ids. The dialog plans again in Rust ([ADR 0002](0002-ui-shows-rust-decides.md)) and keeps showing the old plan with a spinner on the switch until the new one comes. **Clean** waits meanwhile.
- When the plan keeps a project it was asked to delete, such as a repo with worktrees, its group says why under the header.
- Other notes, such as pnpm's note on `node_modules`, show behind an info icon on their row, once per group. The **Before you clean** banner is gone.
- **Left out** lists the rest at the bottom, except what lies inside a project the plan deletes.

Rust idioms in `project.rs`:

- `git?.ask(repo, args)?` inside a closure that returns `Option<u64>`. Each `?` returns `None` from the closure at once when its value is `None`, so "git is missing" and "git failed" need no `if`.
- `worktree::git_dir(repo).ok_or(unreadable)?` turns an `Option` into a `Result` with `unreadable` as the error, and `?` returns it. The function returns `Result<(), String>` and `unreadable` is a `&str`. `?` calls `From::from` on the error, and `String` implements `From<&str>`, so it converts by itself.
- `matches!(kind, "project" | "git-repo")` is a `match` that returns `true` when a pattern fits and `false` otherwise.

Rust idioms in `risky_in_bulk`:

- `move |(item, cleaning)| { ... }` is a closure whose parameter pattern takes the `(Item, Cleaning)` tuple apart, so the body names each half. `move` makes the closure own `count`, so it can outlive the function that made it.
- `cleaning.action == StepAction::Delete` compares two enum values with `==`, which works because `StepAction` derives `PartialEq`.

## Alternatives considered

- **Move the folder to the Trash instead.** Rejected. Reclaim exists to free space at once, and space in the Trash is not free until the user empties it. `statfs` would measure 0 bytes freed for every such step, so the outcome would report nothing. Every other Reclaim step deletes without the Trash, and the plan says so.
- **Offer it through the row's select checkbox, like junk.** Rejected. That checkbox selects the junk inside. If it also selected the project, the user who meant to clean `node_modules` would delete their work. A second checkbox, in its own column, makes the intent explicit.
- **A Delete project button in the item's details, one project per plan.** Replaced in the same PR. Users delete several old projects at once, and opening each one's details to delete it alone was slow. The button also gave two ways to do one thing.
- **Keep the one-at-a-time rule for projects too.** Rejected. The rule keeps a risky item from hiding in a long list. The grouped review shows each project apart, with its notes, so a project cannot hide there.
- **A flat review list, as before.** Rejected. Rows like `app/node_modules` from four projects read the same, and the notes sat in a banner apart from their rows.
- **Reuse `ActionKind::Delete` for projects.** Rejected. The UI could not tell a whole project from junk, so checkboxes and the **Clean** button would offer it.
- **Let git remove the repo, or delete its linked worktrees with it.** Rejected. Git has no command that deletes a repo, and the worktrees have their own facts and verdicts in Worktrees. Asking the user to remove them there first keeps each removal reviewed.

## Consequences

- Reclaim now deletes the user's own work, which nothing can bring back. The safeguards are the separate Delete checkbox, the grouped review with each project's notes, the re-check of the notes before the step runs, and the checks that leave out repos with worktrees or with repos inside.
- A plan can delete many projects at once. The user still checks each one by hand.
- Switching a group to Clean adds every cleanable item inside the project, also those the user had not selected.
- A repo whose git folder is kept elsewhere (`--separate-git-dir`) keeps that git folder. Only the work tree and its `.git` file are deleted, so its commits and stashes survive, and the notes overstate the loss.
- A repo with a checked-out submodule is always left out, and one with a `.gitmodules` file always gets the "could not check" note.
- Untracked files that git ignores, such as `.env`, get no note. They are part of "your own files" in the always-on note.
- Tags that no remote holds get no note.
- A window of milliseconds stays between the last check and the delete, as for every folder.
