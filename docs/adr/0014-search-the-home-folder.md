# 0014. Find repos and projects with one parallel search of the home folder

## Why

Developers keep their code in many places, such as `~/Dev`, `~/code`, `~/Documents/GitHub`, or folders that tools create. Reclaim should find repos and projects on first launch without asking where they are. A search of the whole home folder must still finish in a couple of seconds, and it must not wander into folders that hold no projects, such as the Photos library.

## Decision

Reclaim searches the home folder once, in parallel, on a thread pool of its own. It never follows links and never enters another disk. It skips `~/Library`, `~/.Trash`, and dependency and build folders, which hold other people's code, often as git clones. The skip names apply at any depth.

Tool folders are the hidden folders directly under home. The search enters them, because AI coding tools keep worktrees there, such as `~/.t3/worktrees` and `~/.codex/worktrees`. Repos, projects and build junk found in a tool folder are not listed. A worktree kept in a tool folder is listed like any project.

## Rejected

- A list of project roots that the user configures. Not now. Reclaim should work on first launch without setup. Project roots are planned as a user rule.
- List repos in tool folders too. Before the tool-folder rule, the search found 182 repos and 199 projects on the test Mac. After it, 56 repos and 12 projects. The rule removed 126 tool clones and 187 extension or plugin folders.
- Skip tool folders entirely. The search would miss the worktrees that AI coding tools keep there.
- Search on the global thread pool. While a search waits on `git`, it holds the pool's threads. A measurement on the same pool found no free thread and read nothing.
- Recurse into each folder level. A 473-level folder tree aborted the app. The search queues each subfolder as a flat task instead.

## Limits

- A user's own folder named `vendor` or `target` is not searched.
- A dotfiles repo in a top-level hidden folder, such as `~/.dotfiles`, is not listed.
- The first search makes macOS ask for access to Desktop, Documents and Downloads. Any search of the home folder does.
