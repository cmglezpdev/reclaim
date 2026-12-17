# 0030. The plan names the ignored files that removing a worktree deletes, leaving out what tools make again

## Status

Accepted. Landed in PR #13 (CMG-133).

## Context

`git worktree remove` deletes the files that git ignores without a word, and the backup does not save them (see [ADR 0029](0029-worktree-backups-as-commits.md)). Some of them are the user's own and exist nowhere else, such as `.env`, `.mcp.json` or local notes. Most are build output and dependencies that a tool makes again, such as `node_modules` or `target`. A list of every ignored file would bury the few that matter.

## Decision

At plan time, Reclaim asks git for the ignored entries of each linked worktree it removes. It leaves out the names that a tool makes again, and adds a note to the step that names the rest. The note informs. It does not block the step.

## How it works

- `ignored_note` in `crates/core/src/removal.rs` runs `git status --ignored --porcelain=v1 -z --untracked-files=normal` with `Git::ask`, so it is read-only and has a 10 s limit (see [ADR 0017](0017-git-facts-from-the-git-cli.md)).
- It keeps the entries that start with `!! `. With `--untracked-files=normal`, git folds an ignored folder into one entry, such as `dist/`.
- It drops an entry when any part of its path matches a name in `Discovery.regenerated`. `Discovery::parse` builds that list from every `[[junk]]` `names` in `catalog/projects.toml` (see [ADR 0019](0019-build-junk-needs-a-marker.md)) and from `[worktrees] ignore_changes`. PR #13 adds `.DS_Store` to `ignore_changes`, which now holds `.watchman-cookie-*`, `.pnpm-store` and `.DS_Store`.
- The note names the first 5 entries (`IGNORED_SHOWN`), then "and N more": "Git ignores .env, .mcp.json, so they are deleted too, and nothing backs them up."
- When git fails, the note says "Reclaim could not list the files git ignores in it. They are deleted too, and nothing backs them up."
- The note goes into `PlanStep.notes`. `src/components/plan-dialog.tsx` lists every step's notes under **Before you clean**.

## Alternatives considered

- **Back up ignored files too.** Not chosen. `git add --all` leaves them out by design, and they are mostly dependencies and build output that can take gigabytes.
- **List every ignored entry.** Rejected. On a JavaScript worktree, `node_modules` and the build folders would fill the note.
- **Use the full build-junk rule, name and marker file.** Not done. The filter matches names only.

## Consequences

- The filter matches junk names without their `next_to` files. An ignored `build/` that holds no Gradle build is not named in the note.
- On the test Mac in PR #13, the notes named files such as `.mcp.json`, `.workspace/` and `dist/`.
- An orphan has no git to ask. Its plan note says that everything in it is deleted, ignored files too (see [ADR 0026](0026-remove-worktrees-with-git.md)).
