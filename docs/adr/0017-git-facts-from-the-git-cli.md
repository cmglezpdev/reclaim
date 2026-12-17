# 0017. Read git facts with the user's `git`, asking only questions that change nothing

## Status

Accepted. Landed in PR #8 (CMG-129). PRs #10 and #11 add questions.

Superseded in part by [ADR 0026](0026-remove-worktrees-with-git.md) in PR #13. `Git::run` now changes repos, to remove worktrees and make backups. `Git::ask` stays read-only.

## Context

A repo row needs its last commit, its remote and its branch. A worktree also needs its uncommitted changes and unpushed commits. Reading these must never change the repo. Even `git status` normally refreshes the index file, which is a write.

## Decision

Reclaim runs the user's own `git` program for every git question, read-only and with a time limit. When git is missing, fails or runs too long, the fact says `Unknown`. That is never an error.

## How it works

- `Git::find` in `crates/core/src/git.rs` looks for `git` in the user's `PATH` (see [ADR 0013](0013-login-shell-environment.md)). On macOS, `/usr/bin/git` only hands over to the Command Line Tools, and without them it opens a dialog that offers to install them. So `Git::find` counts `/usr/bin/git` only when `xcode-select -p` succeeds (`has_developer_tools`).
- `Git::ask(path, args)` runs `git -C <path> -c core.fsmonitor=false --no-optional-locks -c log.showSignature=false <args>` through `user_command` and `process::run`, with `GIT_TERMINAL_PROMPT=0` and a 10 s limit (`GIT_TIME_LIMIT`).
  - `--no-optional-locks` stops git from taking optional locks, such as the one `git status` takes to refresh the index.
  - `log.showSignature=false` and `core.fsmonitor=false` stop `git log` and `git status` from running the signature program or the file monitor hook that the repo's own config may name (PRs #8 and #10). A cloned repo's config can name any program.
  - `GIT_TERMINAL_PROMPT=0` stops git from asking for credentials.
  - `Git::command` removes the variables in `REPO_ENV` from the environment, such as `GIT_DIR` and `GIT_WORK_TREE`. They are the list that `git rev-parse --local-env-vars` prints. The user's shell may set them, and they would point git at another repo than the one at `-C <path>`.
  - Exit code 0 is `Answer::Yes(stdout)`. Exit code 1 is `Answer::No`, git's way to say no, such as "no remote". Any other result is `None`, which becomes `Unknown`.
- The questions Reclaim asks:

| Question                                                 | Command                                                                                     | Where                            |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------- | -------------------------------- |
| Last commit on any local branch, or the checked-out one  | `git log -1 --format=%cs --branches --ignore-missing HEAD`                                  | `git::facts`                     |
| Remote hosts                                             | `git config --get-regexp ^remote\..*\.url$`                                                 | `git::facts`                     |
| Branch                                                   | `git symbolic-ref --quiet --short HEAD`                                                     | `git::head`                      |
| Worktrees a repo knows                                   | `git worktree list --porcelain`                                                             | `worktree.rs`, PR #10            |
| Filters the repo's own config names                      | `git config --show-scope --name-only --get-regexp ^filter\..*\.(clean\|process\|required)$` | `worktree::repo_filters`, PR #10 |
| Uncommitted changes                                      | `git status --porcelain=v1 -z --untracked-files=normal`                                     | `Facts::status`, PR #10          |
| Whether the branch tracks a remote branch                | `git rev-parse --verify --quiet @{upstream}`                                                | `Facts::unpushed`, PR #10        |
| Unpushed commits, with an upstream                       | `git rev-list --count @{upstream}..HEAD`                                                    | `Facts::unpushed`, PR #10        |
| The current branch and its upstream, without an upstream | `git for-each-ref --format=%(HEAD)%(refname:strip=2)\t%(upstream) refs/heads`               | `Facts::unpushed`, PR #10        |
| Unpushed commits, without an upstream                    | `git rev-list --count HEAD --not --remotes --exclude=<branch> --branches`                   | `Facts::unpushed`, PR #10        |
| Remote URL of the branch                                 | `git ls-remote --get-url`                                                                   | `verdict.rs`, PR #11             |
| The remote branch a push sends the branch to             | `git for-each-ref --format=%(push:remoteref) refs/heads/<branch>`                           | `verdict.rs`, PR #11             |
| Checked-out commit                                       | `git rev-parse --verify --quiet HEAD`                                                       | `verdict.rs`, PR #11             |
| Commits after a merged PR                                | `git merge-base --is-ancestor <commit> <pr head>`                                           | `verdict.rs`, PR #11             |
| Whether the PR's last commit is on this computer         | `git rev-parse --verify --quiet <pr head>^{commit}`                                         | `verdict.rs`, PR #11             |

- `--ignore-missing HEAD` adds the checked-out commit, so a clone of a tag with no local branch still has a last commit. In a repo with no commits yet, `HEAD` names nothing, and `--ignore-missing` keeps `git log` from failing.
- `git status` runs the clean filters that the repo's config names on files whose times changed. `Facts::status` first switches off each filter that the repo's own config names. It passes `-c` to set each `clean` or `process` setting to nothing and each `required` setting to `false` (PR #10). Filters the user set up for every repo, with `global` or `system` scope, such as Git LFS, stay, so LFS files do not count as changes. A filter name that holds `=` cannot be set that way, and a worktree with a `.gitmodules` file would run its submodules' filters, so then git is not asked and the fact says `Unknown`.
- Without an upstream, a commit counts as unpushed only when no remote and no other local branch holds it, because removing a worktree keeps every branch.
- `git ls-remote --get-url` with no remote name only prints the URL of the remote the branch tracks, or of `origin`. It connects to nothing.
- `Discovery::discover` asks for the facts of every repo in parallel with rayon's `par_iter_mut`. On the test Mac, facts for 56 repos took about 0.30 s (PR #8).

## Alternatives considered

- **A git library linked into Reclaim.** Not chosen. The user's own `git` reads the same config and repo format as the user's terminal, and Reclaim adds no native dependency.
- **`git fetch` before checking.** Rejected. It writes to the repo and goes to the network. Reclaim never runs it, so facts reflect what is already on this computer.

## Consequences

- On a Mac without the Command Line Tools, `/usr/bin/git` counts as missing, so every git fact says `Unknown` until the user installs them or puts another `git` on the `PATH`.
- Without git, every git fact says `Unknown`, and worktree risk stays `High`.
- Each question is a child process, so the cost grows with the number of repos and worktrees.
