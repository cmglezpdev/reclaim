# 0017. Read git facts with the user's `git`, asking only questions that change nothing

## Status

Accepted. Landed in PR #8 (CMG-129). PRs #10 and #11 add questions.

Superseded in part by [ADR 0026](0026-remove-worktrees-with-git.md) in PR #13. `Git::run` now changes repos, to remove worktrees and make backups. `Git::ask` stays read-only.

## Context

A repo row needs its last commit, its remote and its branch. A worktree also needs its uncommitted changes and unpushed commits. Reading these must never change the repo. Even `git status` normally refreshes the index file, which is a write.

## Decision

Reclaim runs the user's own `git` program for every git question, read-only and with a time limit. When git is missing, fails or runs too long, the fact says `Unknown`. That is never an error.

## How it works

- `Git::find` in `crates/core/src/git.rs` looks for `git` in the user's `PATH` (see [ADR 0013](0013-login-shell-environment.md)).
- `Git::ask(path, args)` runs `git -C <path> --no-optional-locks <args>` through `user_command` and `process::run`, with `GIT_TERMINAL_PROMPT=0` and a 10 s limit (`GIT_TIME_LIMIT`).
  - `--no-optional-locks` stops git from taking optional locks, such as the one `git status` takes to refresh the index.
  - `GIT_TERMINAL_PROMPT=0` stops git from asking for credentials.
  - Exit code 0 is `Answer::Yes(stdout)`. Exit code 1 is `Answer::No`, git's way to say no, such as "no remote". Any other result is `None`, which becomes `Unknown`.
- The questions Reclaim asks:

| Question                                  | Command                                                                                                      | Where                     |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------ | ------------------------- |
| Last commit on any local branch           | `git log -1 --format=%cs --branches`                                                                         | `git::facts`              |
| Remote hosts                              | `git config --get-regexp ^remote\..*\.url$`                                                                  | `git::facts`              |
| Branch                                    | `git symbolic-ref --quiet --short HEAD`                                                                      | `git::head`               |
| Worktrees a repo knows                    | `git worktree list --porcelain`                                                                              | `worktree.rs`, PR #10     |
| Uncommitted changes                       | `git status --porcelain=v1 -z`                                                                               | `Facts::changes`, PR #10  |
| Whether the branch tracks a remote branch | `git rev-parse --verify --quiet @{upstream}`                                                                 | `Facts::unpushed`, PR #10 |
| Unpushed commits                          | `git rev-list --count @{upstream}..HEAD`, or `git rev-list --count HEAD --not --remotes` without an upstream | `Facts::unpushed`, PR #10 |
| Remote URL of the branch                  | `git ls-remote --get-url`                                                                                    | `verdict.rs`, PR #11      |
| Checked-out commit                        | `git rev-parse --verify --quiet HEAD`                                                                        | `verdict.rs`, PR #11      |
| Commits after a merged PR                 | `git merge-base --is-ancestor <commit> <pr head>`                                                            | `verdict.rs`, PR #11      |

- `git ls-remote --get-url` with no remote name only prints the URL of the remote the branch tracks, or of `origin`. It connects to nothing.
- `Discovery::discover` asks for the facts of every repo in parallel with rayon's `par_iter_mut`. On the test Mac, facts for 56 repos took about 0.30 s (PR #8).

## Alternatives considered

- **A git library linked into Reclaim.** Not chosen. The user's own `git` reads the same config and repo format as the user's terminal, and Reclaim adds no native dependency.
- **`git fetch` before checking.** Rejected. It writes to the repo and goes to the network. Reclaim never runs it, so facts reflect what is already on this computer.

## Consequences

- On a Mac without the Command Line Tools, `/usr/bin/git` may offer to install them. Reclaim does not handle that yet.
- Without git, every git fact says `Unknown`, and worktree risk stays `High`.
- Each question is a child process, so the cost grows with the number of repos and worktrees.
