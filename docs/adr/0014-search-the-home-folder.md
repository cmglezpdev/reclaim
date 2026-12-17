# 0014. Find repos and projects with one parallel search of the home folder

## Status

Accepted. Landed in PR #8 (CMG-129). PRs #9 and #10 extend the search.

## Context

Developers keep their code in many places: `~/Dev`, `~/code`, `~/Documents/GitHub`, or folders that tools create. Reclaim should find repos and projects without asking where they are. A search of the whole home folder must still finish in a couple of seconds, and it must not wander into folders that hold no projects, such as the Photos library.

## Decision

`Discovery::discover` in `crates/core/src/discover.rs` searches the home folder once, in parallel on a thread pool of its own, and shows each folder to every detector (see [ADR 0015](0015-detector-design.md)). It skips what cannot hold the user's projects. It never follows links and never enters another disk.

## How it works

- **Where it starts.** The walk starts at `platform.home_dir()` and stays there. Folders outside home are not searched. Worktrees outside home are found another way (see [ADR 0021](0021-worktree-detection.md)).
- **What it skips.** `Search::visit` skips an entry when any of these holds:
  - It is a symlink. `read_entries` reads entry types with `DirEntry::file_type`, which does not follow links.
  - Its name matches `[skip] names` in `catalog/projects.toml`. These are dependency and build folders (`node_modules`, `bower_components`, `.venv`, `venv`, `vendor`, `Pods`, `.build`, `.terraform` and `target`), which hold other people's code, often as git clones. The list also has `.git`, `.DS_Store`, `*.app`, `*.photoslibrary`, `*.musiclibrary` and `*.tvlibrary`. The names apply at any depth.
  - Its path is in `[skip] paths.macos`: `~/Library` and `~/.Trash`.
  - Its path is a folder that a provider already lists, such as a catalog cache. `Registry::discover` passes those paths in as `listed`.
  - It is a folder on another device. The search compares `MetadataExt::dev` with the home folder's device.
  - A detector made it an item of its own, such as a `node_modules` or a `bin` (PR #9). The scan measures those folders, and nothing inside them is the user's work.
- **What it enters.** It keeps going inside repos, so it finds nested repos, worktrees inside a repo folder, and build folders.
- **The home folder itself** is never shown to detectors, so it never becomes an item.
- **Tool folders.** A folder whose first component under home starts with `.`, such as `~/.vscode` or `~/.local/share/nvim/lazy`, is a tool folder (`in_tool_folder`). The search still enters it, because AI tools keep worktrees in `~/.t3/worktrees` and `~/.codex/worktrees`. But repos, project markers and build junk found there are not listed. `DirView.in_tool_folder` tells each detector.
- **Worktrees in tool folders.** A folder inside a worktree is not a tool folder, even under `~/.t3` (PR #10). `visit` passes `in_worktree` down to each subfolder, and `confirm` uses `in_worktree` the same way. A worktree holds the user's project, so its `node_modules` and project types are listed like any project's.
- **Parallel.** `Discovery::discover` builds a rayon pool with `rayon::ThreadPoolBuilder` and runs the search inside it with `pool.install`. `visit` reads a folder's entries, shows them to the detectors, and queues each subfolder as a task with `scope.spawn` on a `rayon::scope`. `scope.spawn` queues the task and returns, so the stack stays flat at any depth (PR #9). The scope waits for every task, so the tasks may borrow the shared `Search`. Folders where a detector found something go into a `Mutex<Vec<Pending>>`, which becomes a `Vec<Found>` after the walk.
- **Working folders in parallel.** A scoped thread runs `platform.working_folders()` (an `lsof` call, about 0.3 s) while the walk reads the disk (PR #10).
- **After the walk.** `resolve` turns what the detectors found into items. Git facts and worktree facts are added in parallel with `par_iter_mut` (see [ADR 0017](0017-git-facts-from-the-git-cli.md)). Then `listed_elsewhere` adds the worktrees that each repo's `git worktree list` names outside the search, and `find_moved_repos` adds a `Repair` fact to an orphan worktree whose repo moved (PR #10, see [ADR 0021](0021-worktree-detection.md)).

## Alternatives considered

- **A list of project roots the user configures.** Not now. Reclaim should work on first launch without setup. Project roots are planned as a user rule, and they are also how a dotfiles repo in a top-level hidden folder could be listed.
- **Listing repos in tool folders too.** Rejected. Before the tool-folder rule, the search found 182 repos and 199 projects on the test Mac. After it, 56 repos and 12 projects. The rule removed 126 tool clones and 187 extension or plugin folders.
- **Not entering tool folders at all.** Rejected. It would miss the worktrees that AI coding tools keep there.
- **Search on rayon's global pool.** Rejected in PR #8. While a search waits on `git`, it holds the pool's threads. A measurement on the global pool gives up when no thread is free for a second, so it read nothing. The test `a_search_waiting_on_git_leaves_measuring_its_threads` checks this.
- **Recursion with `par_iter`.** Rejected in PR #9. Each folder level added stack frames, and a thread that waits in a rayon `join` runs other tasks on top of its own stack. A 473-level folder tree aborted the app. The test `searches_the_deepest_folder_a_path_can_reach` checks this.

## Consequences

- On the test Mac, the search read about 149,412 folders in about 0.95 s, about half of them in tool folders. With git facts for 56 repos it took 1.23 to 1.30 s (PR #8, release build, warm disk cache). Build junk and worktrees raised the total to a median of 1.90 s (PR #10).
- `list_items` waits for the search, so in PR #8 the caches appeared about 1.3 s later than before.
- The first search from the app makes macOS ask for access to Desktop, Documents and Downloads. Any search of home does.
- A dotfiles repo in a top-level hidden folder, such as `~/.dotfiles`, is not listed.
- On a Mac without the Command Line Tools, `Git::find` treats `/usr/bin/git` as missing when `xcode-select -p` fails, so the search never opens the install dialog. Git facts then say `Unknown`.
- A user's own folder named `vendor` or `target` is not searched, because the skip names apply at any depth.
