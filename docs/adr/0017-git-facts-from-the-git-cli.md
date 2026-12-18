# 0017. Read git facts with the user's `git`, asking only questions that change nothing

## Why

A repo row needs its last commit, its remote and its branch. A worktree also needs its uncommitted changes and unpushed commits. Reading these must never change the repo, yet even `git status` normally refreshes the index file, which is a write. A cloned repo's config can also name any program, such as a signature program, a file monitor hook, or clean and process filters.

## Decision

Reclaim runs the user's own `git` for every git question, read-only and with a time limit. Git never asks for credentials. When git is missing, fails or runs too long, the fact says `Unknown`. That is never an error.

For each question, Reclaim switches off every program that the repo's own config names. Filters that the user set up for every repo, such as Git LFS, stay, so LFS files do not count as changes. When the repo's filters cannot be switched off safely, as with a filter name that holds `=` or a worktree with submodules, git is not asked and the fact says `Unknown`.

Without an upstream, a commit counts as unpushed only when no remote and no other local branch holds it, because removing a worktree keeps every branch.

On macOS, `/usr/bin/git` without the Command Line Tools opens a dialog that offers to install them. Reclaim counts that `git` as missing until the tools are installed.

## Rejected

- A git library linked into Reclaim. The user's own `git` reads the same config and repo format as the user's terminal, and Reclaim adds no native dependency.
- `git fetch` before checking. It writes to the repo and goes to the network. Reclaim never runs it, so facts reflect what is already on this computer.

## Limits

- Without git, every git fact says `Unknown`, and a worktree's risk stays high.
- Each question is a child process, so the cost grows with the number of repos and worktrees.
- Removing worktrees and making backups do write to repos (see [ADR 0026](0026-remove-worktrees-with-git.md)). Only the questions stay read-only.
