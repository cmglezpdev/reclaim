# Architecture decision records

An architecture decision record (ADR) is a short file that records one decision: the problem, what Reclaim does, how it does it, what else was tried, and what follows. Code shows what Reclaim does today. An ADR keeps why, so a later change can tell a deliberate limit from an accident. ADRs are numbered in the order the decisions were made. A decision that changes gets a new ADR that replaces the old one, and the old one stays.

For how the pieces fit together, read [the architecture document](../architecture.md).

## Template

Copy this into `docs/adr/NNNN-kebab-case-title.md` and add a row to the index.

```markdown
# NNNN. The decision, as a sentence

## Status

Accepted. Landed in PR #N (CMG-NNN).
or: Proposed — PR #N (CMG-NNN).
or: Superseded by ADR NNNN.

## Context

The problem and the forces behind it. No solution yet.

## Decision

What Reclaim does, in a few sentences.

## How it works

The exact commands, flags, system calls, crates and files, with a pointer to the source.

## Alternatives considered

Each option, and why it was rejected, with measured numbers where there are any.

## Consequences

Limits, known gaps, and what later work must keep in mind.
```

## Index

`Accepted` means the PR is merged into `main`. `Proposed` means the PR is open in the stack.

| ADR                                                   | Title                                                                                                         | Status   | PR               |
| ----------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | -------- | ---------------- |
| [0001](0001-tauri-with-a-rust-core.md)                | Tauri v2 with a Rust core, not Electron                                                                       | Accepted | first commit, #1 |
| [0002](0002-ui-shows-rust-decides.md)                 | The UI shows and asks, the Rust core decides and executes                                                     | Accepted | #1               |
| [0003](0003-one-generic-item.md)                      | One generic `Item`, and sections are filters                                                                  | Accepted | #1               |
| [0004](0004-platform-trait.md)                        | Everything that differs between systems goes through `Platform`                                               | Accepted | #1               |
| [0005](0005-measuring-folder-sizes.md)                | Measure folders with a parallel walk, in apparent size, one item at a time                                    | Accepted | #2               |
| [0006](0006-app-caches-one-item-per-folder.md)        | List each app cache folder as its own item                                                                    | Accepted | #2               |
| [0007](0007-safe-action-path.md)                      | One safe path for every cleanup: plan by ids, re-check, delete, measure, record                               | Proposed | #6               |
| [0008](0008-in-use-check-with-lsof.md)                | Check "in use" with one `lsof` call per cleanup                                                               | Proposed | #6               |
| [0009](0009-freed-space-with-statvfs.md)              | Report freed space from the disk's free space, read with `statvfs`                                            | Proposed | #6               |
| [0010](0010-history-as-json-lines.md)                 | Record every cleanup step as one JSON line                                                                    | Proposed | #6               |
| [0011](0011-toml-catalog.md)                          | Keep data-only knowledge in a TOML catalog built into the binary                                              | Proposed | #7               |
| [0012](0012-locate-and-clean-caches-with-the-tool.md) | Ask each tool where its cache is, and clean it with the tool's own command                                    | Proposed | #7               |
| [0013](0013-login-shell-environment.md)               | Run tools with the environment of the user's login shell                                                      | Proposed | #7               |
| [0014](0014-search-the-home-folder.md)                | Find repos and projects with one parallel search of the home folder                                           | Proposed | #8               |
| [0015](0015-detector-design.md)                       | Detectors look at names, and return items or project kinds                                                    | Proposed | #8               |
| [0016](0016-discovery-cache-and-confirm.md)           | Keep the last search in memory, and confirm a found folder before acting on it                                | Proposed | #8               |
| [0017](0017-git-facts-from-the-git-cli.md)            | Read git facts with the user's `git`, asking only questions that change nothing                               | Proposed | #8               |
| [0018](0018-item-nesting.md)                          | Items can nest: `parent` links them, and every sum counts only the outermost                                  | Proposed | #8               |
| [0019](0019-build-junk-needs-a-marker.md)             | A build folder counts as junk only next to the file that proves its project                                   | Proposed | #9               |
| [0020](0020-last-change.md)                           | A project's last change is its newest file, leaving out junk                                                  | Proposed | #9               |
| [0021](0021-worktree-detection.md)                    | Find worktrees from their `.git` files and from `git worktree list`, grouped by repo                          | Proposed | #10              |
| [0022](0022-worktree-in-use-and-creator.md)           | A worktree is in use when a process works in it or a recent chat used it, and its creator comes from its path | Proposed | #10              |
| [0023](0023-forge-trait-and-remote-urls.md)           | Ask forges through their CLIs behind a `Forge` trait, and parse remote URLs in Rust                           | Proposed | #11              |
| [0024](0024-safe-to-delete-verdict.md)                | A worktree is safe to delete only when every check passes, and unknown is never safe                          | Proposed | #11              |
| [0025](0025-background-inspection.md)                 | Inspect worktrees in the background, after the list appears                                                   | Proposed | #11              |

Deleting worktrees (CMG-133) and Docker (CMG-134) get their ADRs, numbered from 0026, when their PRs open.
