# 0022. A worktree is in use when a process works in it or a recent chat used it, and its creator comes from its path

## Why

Before a user deletes a worktree, two questions matter. Is anything working in it right now? And which tool made it? An AI agent's worktree may have no file open at the moment, but the agent will come back to it. The creator tells the user whether a tool will clean the worktree up itself, or whether someone made it by hand.

## Decision

A worktree is in use when a process has its working folder inside it, or when a known tool's chat for that folder changed in the last 12 hours. A terminal whose shell sits in the worktree counts as in use. That is the safe side. When Reclaim cannot list working folders, the answer is unknown, never "no".

A recent chat of the repo around the worktree makes the answer "maybe". Claude Code's agents work in worktrees inside the repo from the repo's own chat, so those worktrees have no chat of their own. "Maybe" is not "yes", because the repo's chat may not have touched that worktree.

The creator is the first catalog creator whose path holds the worktree, or "By hand" when none does. It is a guess from the path.

## Rejected

- The full list of open files. The working folder answers whether something works in the worktree, and its output stays small.
- Listing working folders before the walk. The list takes 0.18 to 0.31 s against a walk of about 1.7 s, so taking it during the walk never holds up the search.
- Counting a recent chat of the repo as "no". Agent worktrees inside a repo then read "In use: No" while an agent worked in them.
- Turning only `/` and `.` into `-` to name the chat folder. Chats of paths with `_` or spaces were never found.
- Reading the text of the "In use" fact in the verdict. A change to the wording could then change a verdict, so "in use" has its own type.

## Limits

- An agent that returns after more than 12 hours, with no process in the worktree, is not caught.
- Only Claude Code's chat folder naming is known. Claude Code shortens folder names over 200 characters with a hash, and Reclaim does not find those chats.
- A recent chat in a repo makes every worktree inside that repo "maybe" in use.
- A worktree made by hand inside a tool's folder, such as `~/.t3/worktrees`, shows as made by that tool.
