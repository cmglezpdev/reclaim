# 0023. Ask forges through their CLIs behind a `Forge` trait, and parse remote URLs in Rust

## Why

Whether a worktree is safe to delete depends on its pull request, and that answer lives on the forge that hosts the repo. Each forge has its own URL forms, its own API and its own sign-in. More forges, such as GitLab, Bitbucket or Gitea, may come later. An SSH remote such as `git@work:team/app.git` can name a host alias from `~/.ssh/config`, not the real host.

## Decision

A `Forge` trait hides each forge, so a new forge is one more implementation. GitHub and Azure DevOps implement it today.

Reclaim asks each forge through its own CLI, `gh` or `az`, with the user's existing session. It stores no token. The tools run with no input, so they can never prompt. The host is part of the repo that Reclaim passes to `gh`, so `GH_HOST` cannot send the question to another server.

Reclaim parses remote URLs itself. When no forge knows an SSH host, `ssh -G` resolves the alias. It reads the SSH settings and connects to nothing. A host that starts with `-` is refused, so it can never reach `ssh` as an option.

The branch Reclaim asks about is the one `git push` sends to. The local branch name is the fallback when git cannot say. Pull requests from forks are dropped. Among several, an open one wins, because work on the branch goes on. Otherwise the newest wins.

## Rejected

- Calling the forges' web APIs directly. Reclaim would need to store and refresh tokens, and `gh` and `az` already hold the user's session.
- Asking with the name of the upstream branch. A worktree made with `git worktree add -b feat <path> origin/main` tracks `main` until it is pushed, so Reclaim would ask about `main`'s pull requests. The ancestry check in [ADR 0024](0024-safe-to-delete-verdict.md) catches a wrong match.
- Asking with the local branch name only. A branch can be pushed under another name.

## Limits

- GitHub means `github.com` only, not GitHub Enterprise.
- An Azure DevOps token saved only with `az devops login` is not detected. Those worktrees show as unknown, with the sign-in hint.
- When `origin` is a fork, or the tracked and push remotes differ, pull requests on the upstream repo are not found. The verdict then stays not safe or unknown, and that verdict keeps the worktree.
