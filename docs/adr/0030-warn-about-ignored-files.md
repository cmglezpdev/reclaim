# 0030. The plan names the ignored files that removing a worktree deletes, leaving out what tools make again

## Status

Accepted. Landed in PR #13 (CMG-133).

## Context

`git worktree remove` deletes the files that git ignores without a word, and the backup does not save them (see [ADR 0029](0029-worktree-backups-as-commits.md)). Some of them are the user's own and exist nowhere else, such as `.env`, `.mcp.json` or local notes. Most are build output and dependencies that a tool makes again, such as `node_modules` or `target`. A list of every ignored file would bury the few that matter.

## Decision

At plan time, Reclaim asks git for the ignored entries of each linked worktree it removes. It leaves out the names that a tool makes again, and adds a note to the step that names the rest. The note informs. It does not block the step.

## How it works

- `ignored_note` in `crates/core/src/removal.rs` calls `Facts::status` with `--ignored=matching`. Git runs `git status --porcelain=v1 -z --untracked-files=normal --ignored=matching` through `Git::ask`, so it is read-only and has a 10 s limit (see [ADR 0017](0017-git-facts-from-the-git-cli.md)).
- `Facts::status` turns off the clean filters of the repo's own config first, the same way as the count of changes (see [ADR 0021](0021-worktree-detection.md)). It gives no answer for a worktree with a `.gitmodules` file, or with a filter name that holds `=`.
- It keeps the entries that start with `!! `. With `--ignored=matching`, git lists each path that an ignore pattern matches. A matched folder is one entry, such as `dist/`, and a matched file inside a folder that is not ignored is its own entry, such as `build/release.key`.
- It drops an entry when the entry itself, not a folder above it, is something a tool makes again. `Regenerated::holds` decides that from `Discovery.regenerated`, which `Discovery::parse` builds from two sources:
  - Every `[[junk]]` entry in `crates/core/catalog/projects.toml` with `risk = "low"` (see [ADR 0019](0019-build-junk-needs-a-marker.md)). The entry's name must match the junk's `names`, and one of its `next_to` files must sit next to it. `node_modules` next to `package.json` is dropped, and a `tools/node_modules/` with no `package.json` beside it is named.
  - `[worktrees] ignore_changes`, which matches anywhere: `.watchman-cookie-*`, `.pnpm-store` and `.DS_Store`. PR #13 adds `.DS_Store`.
- Junk that may hold files made by hand is not `low` risk, so the note names it. A Python `.venv` is `medium`, because packages installed by hand are lost.
- The note names the first 5 entries (`IGNORED_SHOWN`), then "and N more". With one entry it says "Git ignores .env, so it is deleted too, and nothing backs it up." With more it says "Git ignores .env, .mcp.json, so they are deleted too, and nothing backs them up."
- When git gives no answer, the note says "Reclaim could not list the files git ignores in it. They are deleted too, and nothing backs them up."
- The note goes into `PlanStep.notes`. `src/components/plan-dialog.tsx` shows every step's notes, behind an info icon on its row ([ADR 0047](0047-delete-whole-projects.md)). `execute` compares the notes with the ones the user approved, so a new ignored file after the review skips the step (see [ADR 0028](0028-identity-token.md)).

## Alternatives considered

- **Back up ignored files too.** Not chosen. `git add --all` leaves them out by design, and they are mostly dependencies and build output that can take gigabytes.
- **List every ignored entry.** Rejected. On a JavaScript worktree, `node_modules` and the build folders would fill the note.
- **Drop an entry when any name in its path is a junk name.** Replaced in PR #13. It hid files made by hand inside folders named `build` or `bin`, such as `build/release.key`.
- **Match junk names without their marker file.** Replaced in PR #13. A `node_modules` or `build/` with no project file next to it may be the user's own, so the filter uses the full build-junk rule of ADR 0019: name and marker file.
- **Count every `[[junk]]` entry as made again.** Replaced in PR #13. It hid a `.venv`, which may hold packages installed by hand.

## Consequences

- An ignored `build/` next to a Gradle file is not named, even when it holds a file made by hand. The rule trusts the catalog's `low` risk.
- Tests cover the edge cases: `warns_about_ignored_files_that_only_share_a_name_with_build_output` and `warns_about_an_ignored_venv_that_may_hold_packages_installed_by_hand`.
- On the test Mac, the first version of PR #13 named files such as `.mcp.json`, `.workspace/` and `dist/`.
- A worktree with submodules always gets the "could not list" note.
- An orphan has no git to ask. Its plan note says that everything in it is deleted, ignored files too (see [ADR 0026](0026-remove-worktrees-with-git.md)).
