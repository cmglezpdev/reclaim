# 0030. The plan names the ignored files that removing a worktree deletes, leaving out what tools make again

## Why

`git worktree remove` deletes the files git ignores without a word, and the backup does not save them ([ADR 0029](0029-worktree-backups-as-commits.md)). Some are the user's own and exist nowhere else, such as `.env`, `.mcp.json` or local notes. Most are build output and dependencies that a tool makes again. A list of every ignored file would bury the few that matter.

## Decision

When it plans a worktree removal, Reclaim lists the worktree's ignored entries and names them in a note on the step, minus what a tool makes again. The note informs and does not block the step. Running compares the notes, so a new ignored file after the review skips the step ([ADR 0028](0028-identity-token.md)).

An entry counts as made again only by the full build-junk rule of [ADR 0019](0019-build-junk-needs-a-marker.md): a low-risk junk name with its marker file next to it. The names the catalog ignores in every worktree, such as `.DS_Store`, count too. Only the entry itself counts, not a folder above it.

## Rejected

- Backing up ignored files. They are mostly dependencies and build output that can take gigabytes.
- Listing every ignored entry. On a JavaScript worktree, `node_modules` and the build folders fill the note.
- Dropping an entry when any name in its path is a junk name. That hid files made by hand inside folders named `build` or `bin`, such as `build/release.key`.
- Matching junk names without their marker file. A `node_modules` or `build/` with no project file next to it may be the user's own.
- Counting every junk entry as made again, whatever its risk. That hid a Python `.venv`, which may hold packages installed by hand.

## Limits

- An ignored `build/` next to a Gradle file is not named, even when it holds a file made by hand. The rule trusts the catalog's low risk.
- A worktree with submodules always gets a note that Reclaim could not list its ignored files.
- An orphan has no git to ask. Its note says that everything in it is deleted, ignored files too.
