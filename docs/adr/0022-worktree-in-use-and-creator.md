# 0022. A worktree is in use when a process works in it or a recent chat used it, and its creator comes from its path

## Status

Accepted. Landed in PR #10 (CMG-131). PR #11 gives "in use" a type.

Updated by [ADR 0027](0027-removal-policy-by-verdict.md) in PR #13. A worktree in use is left out of every removal plan.

## Context

Before a user deletes a worktree, two questions matter. Is anything working in it right now? And which tool made it? A worktree that an AI agent uses may have no file open at the moment, but the agent will come back to it. The creator tells the user whether a tool will clean the worktree up itself, or whether it was made by hand.

## Decision

- **In use** means that a process has its working folder inside the worktree, or that a chat of a known tool changed in the last 12 hours in the folder named after the worktree. When Reclaim cannot list working folders, the answer is unknown, not "no".
- **Created by** is the first catalog creator whose path pattern holds the worktree. With no match, the answer is "By hand".

## How it works

In use (`Facts::in_use` in `crates/core/src/worktree.rs`):

- `Platform::working_folders` runs `lsof -a -d cwd -n -P -w -F n` once per search (see [ADR 0008](0008-in-use-check-with-lsof.md)). `Discovery::discover` runs it on a scoped thread while the walk reads the disk. `Discovery::inspect` runs it again for the verdict.
- A worktree is `InUse::Process` when any working folder starts with its path.
- Otherwise Reclaim checks chats. `[worktrees.chats]` in `catalog/projects.toml` sets `tool = "Claude Code"`, `folder = "~/.claude/projects"` and `hours = 12`. The chat folder of a worktree is its path with each `/` and `.` turned into `-` (`chat_folder`). When any `.jsonl` file in that folder changed in the last 12 hours, the worktree is `InUse::Chat { tool, hours }`.
- Else it is `InUse::No`. When `lsof` failed, `in_use` returns `None` and the fact says `Unknown`.
- `InUse` is an enum, so the verdict reads the type and never parses the fact's text (PR #11).

Created by (`Facts::creator` and `Place`):

- `[[worktrees.creator]]` entries in `catalog/projects.toml`:

| Creator                       | Paths                 |
| ----------------------------- | --------------------- |
| T3 Code                       | `~/.t3/worktrees`     |
| Claude Code                   | `*/.claude/worktrees` |
| Codex                         | `~/.codex/worktrees`  |
| Cursor                        | `~/.cursor/worktrees` |
| A tool, in a temporary folder | `/tmp`, `$TMPDIR`     |

- A path that starts with `*/` is `Place::BelowAny`. It matches a folder whose path ends with those names, at any depth, so it finds `.claude/worktrees` inside any repo.
- Any other path is expanded like a catalog path and made canonical (`Place::Below`), so `/tmp` matches worktrees under its real location, `/private/tmp`.
- The first creator whose place holds the worktree wins.

## Alternatives considered

- **The full `lsof` list of open files.** Not used for worktrees. The working folder answers "does something work in it", and `-a -d cwd` keeps the output small.
- **Run `lsof` before the walk.** Rejected for speed. Discovery took 2.05 s that way, and 1.90 s with `lsof` running during the walk (PR #10).
- **Parse the `In use` fact text in the verdict.** Replaced in PR #11 by the typed `InUse`, so a change to the wording cannot change a verdict.

## Consequences

- Only Claude Code's chat folder naming is known. Other tools get a catalog entry when they need one.
- A terminal whose shell sits in the worktree counts as in use. That is the safe side.
- An agent that will return after 12 hours, with no process in the worktree, is not caught.
- A creator is a guess from the path. A worktree made by hand inside `~/.t3/worktrees` shows as made by T3 Code.
