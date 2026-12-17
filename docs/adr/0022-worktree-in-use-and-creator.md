# 0022. A worktree is in use when a process works in it or a recent chat used it, and its creator comes from its path

## Status

Accepted. Landed in PR #10 (CMG-131). PR #11 gives "in use" a type.

Updated by [ADR 0027](0027-removal-policy-by-verdict.md) in PR #13. A worktree that a process or its own recent chat works in is left out of every removal plan. A recent chat of the repo around a linked worktree means a backup first.

## Context

Before a user deletes a worktree, two questions matter. Is anything working in it right now? And which tool made it? A worktree that an AI agent uses may have no file open at the moment, but the agent will come back to it. The creator tells the user whether a tool will clean the worktree up itself, or whether it was made by hand.

## Decision

- **In use** means that a process has its working folder inside the worktree, or that a chat of a known tool changed in the last 12 hours in the folder named after the worktree. When Reclaim cannot list working folders, the answer is unknown, not "no".
- A recent chat of the repo around a worktree makes the answer "maybe". Claude Code's agents work in worktrees inside the repo from the repo's own chat, so their worktrees have no chat folder of their own.
- **Created by** is the first catalog creator whose path pattern holds the worktree. With no match, the answer is "By hand".

## How it works

In use (`Facts::in_use` in `crates/core/src/worktree.rs`):

- `Platform::working_folders` runs `/usr/sbin/lsof -a -d cwd -n -P -w -F cRn` with a 10 s limit (see [ADR 0008](0008-in-use-check-with-lsof.md)). It shares the reader of `open_files`, so it leaves out Reclaim's own process and escapes names the same way. A name `lsof` printed that Reclaim cannot read for sure becomes `OpenFile::StartsWith`, and `OpenFile::may_be_in` treats it as a possible match.
- `Discovery::discover` runs it once per search, on a plain thread made with `thread::scope`, while `rayon::scope` walks the disk on the pool. Both scopes let the closures borrow local data, because neither returns before its threads finish. `Discovery::inspect` and `Discovery::removals` run it again for the verdict and for a removal plan.
- A worktree is `InUse::Process` when any working folder may be in it.
- Otherwise Reclaim checks chats. `[worktrees.chats]` in `crates/core/catalog/projects.toml` sets `tool = "Claude Code"`, `folder = "~/.claude/projects"` and `hours = 12`.
- `chat_folder` names the chat folder of a path the way Claude Code does. It turns each character other than an ASCII letter or digit into `-`, one `-` for each UTF-16 unit, because Claude Code counts characters as JavaScript does. A path with `_`, a space or an accent therefore maps to the right folder.
- When any `.jsonl` file in the worktree's chat folder changed in the last 12 hours, the worktree is `InUse::Chat { tool, hours }`.
- Else, when the worktree sits inside its repo's folder and the repo's chat folder has a recent `.jsonl` file, it is `InUse::RepoChat { tool, hours }`. The fact says "Maybe, a Claude Code chat worked in the repo around it in the last 12 hours".
- Else it is `InUse::No`. When `lsof` failed, `in_use` returns `None` and the fact says `Unknown`.
- `InUse` is an enum, so the verdict and the removal policy read the type and never parse the fact's text (PR #11). The verdict counts `RepoChat` as unknown (see [ADR 0024](0024-safe-to-delete-verdict.md)).

Created by (`Facts::creator` and `Place`):

- `[[worktrees.creator]]` entries in `crates/core/catalog/projects.toml`:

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
- **Run `lsof` before the walk.** Rejected for speed. In the first version of PR #10, discovery took 2.05 s that way and 1.90 s with `lsof` running during the walk. In the final PR #10, `lsof -a -d cwd` took 0.18-0.31 s while the walk took about 1.7 s, so it never holds up the search.
- **Turn only `/` and `.` into `-` for the chat folder.** Replaced in PR #10. Chats of paths with `_` or spaces were never found.
- **Count a chat of the repo as "no".** Replaced in PR #10. Agent worktrees inside a repo always read "In use: No" while an agent worked in them. "Maybe" is not "yes", because the repo's chat may not have touched that worktree.
- **Parse the `In use` fact text in the verdict.** Replaced in PR #11 by the typed `InUse`, so a change to the wording cannot change a verdict.

## Consequences

- Only Claude Code's chat folder naming is known. Other tools get a catalog entry when they need one.
- Claude Code shortens chat folder names over 200 characters with a hash. Reclaim does not find those chats.
- A terminal whose shell sits in the worktree counts as in use. That is the safe side.
- An agent that will return after 12 hours, with no process in the worktree, is not caught.
- A recent chat in a repo makes every worktree inside that repo "maybe" in use. On the test Mac in PR #11, that kept 10 merged worktrees at an unknown verdict.
- A creator is a guess from the path. A worktree made by hand inside `~/.t3/worktrees` shows as made by T3 Code.
