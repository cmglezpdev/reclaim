# Architecture decision records

An architecture decision record (ADR) is a short file that records one decision: the problem, what Reclaim does, how it does it, what else was tried, and what follows. Code shows what Reclaim does today. An ADR keeps why, so a later change can tell a deliberate limit from an accident. ADRs are numbered in the order the decisions were made. A decision that changes gets a new ADR that replaces the old one, and the old one stays. When a later ADR changes only part of an older one, the older one's status gets an "Updated by" or "Superseded in part by" line that links to it.

For how the pieces fit together, read [the architecture document](../architecture.md).

## Template

Copy this into `docs/adr/NNNN-kebab-case-title.md` and add a row to the index.

```markdown
# NNNN. The decision, as a sentence

## Status

Accepted. Landed in PR #N (CMG-NNN).
or: Proposed — PR #N (CMG-NNN).
or: Superseded by ADR NNNN.
and, when a later ADR changes part of it: Updated by ADR NNNN in PR #N. What changed.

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

| ADR                                                   | Title                                                                                                                             | Status   | PR               |
| ----------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- | -------- | ---------------- |
| [0001](0001-tauri-with-a-rust-core.md)                | Tauri v2 with a Rust core, not Electron                                                                                           | Accepted | first commit, #1 |
| [0002](0002-ui-shows-rust-decides.md)                 | The UI shows and asks, the Rust core decides and executes                                                                         | Accepted | #1               |
| [0003](0003-one-generic-item.md)                      | One generic `Item`, and sections are filters                                                                                      | Accepted | #1               |
| [0004](0004-platform-trait.md)                        | Everything that differs between systems goes through `Platform`                                                                   | Accepted | #1               |
| [0005](0005-measuring-folder-sizes.md)                | Measure folders with a parallel walk, in apparent size, one item at a time                                                        | Accepted | #2               |
| [0006](0006-app-caches-one-item-per-folder.md)        | List each app cache folder as its own item                                                                                        | Accepted | #2               |
| [0007](0007-safe-action-path.md)                      | One safe path for every cleanup: plan by ids, re-check, delete, measure, record                                                   | Accepted | #6               |
| [0008](0008-in-use-check-with-lsof.md)                | Check "in use" with one `lsof` call right before each step                                                                        | Accepted | #6               |
| [0009](0009-freed-space-with-statvfs.md)              | Report freed space from the disk's free space, read with `statfs`                                                                 | Accepted | #6               |
| [0010](0010-history-as-json-lines.md)                 | Record every cleanup step as one JSON line                                                                                        | Accepted | #6               |
| [0011](0011-toml-catalog.md)                          | Keep data-only knowledge in a TOML catalog built into the binary                                                                  | Accepted | #7               |
| [0012](0012-locate-and-clean-caches-with-the-tool.md) | Ask each tool where its cache is, and clean it with the tool's own command                                                        | Accepted | #7               |
| [0013](0013-login-shell-environment.md)               | Run tools with the environment of the user's login shell                                                                          | Accepted | #7               |
| [0014](0014-search-the-home-folder.md)                | Find repos and projects with one parallel search of the home folder                                                               | Accepted | #8               |
| [0015](0015-detector-design.md)                       | Detectors look at names, and return items or project kinds                                                                        | Accepted | #8               |
| [0016](0016-discovery-cache-and-confirm.md)           | Keep the last search in memory, and confirm a found folder before acting on it                                                    | Accepted | #8               |
| [0017](0017-git-facts-from-the-git-cli.md)            | Read git facts with the user's `git`, asking only questions that change nothing                                                   | Accepted | #8               |
| [0018](0018-item-nesting.md)                          | Items can nest: `parent` links them, and every sum counts only the outermost                                                      | Accepted | #8               |
| [0019](0019-build-junk-needs-a-marker.md)             | A build folder counts as junk only next to the file that proves its project                                                       | Accepted | #9               |
| [0020](0020-last-change.md)                           | A project's last change is its newest file, leaving out junk                                                                      | Accepted | #9               |
| [0021](0021-worktree-detection.md)                    | Find worktrees from their `.git` files and from `git worktree list`, grouped by repo                                              | Accepted | #10              |
| [0022](0022-worktree-in-use-and-creator.md)           | A worktree is in use when a process works in it or a recent chat used it, and its creator comes from its path                     | Accepted | #10              |
| [0023](0023-forge-trait-and-remote-urls.md)           | Ask forges through their CLIs behind a `Forge` trait, and parse remote URLs in Rust                                               | Accepted | #11              |
| [0024](0024-safe-to-delete-verdict.md)                | A worktree is safe to delete only when every check passes, and unknown is never safe                                              | Accepted | #11              |
| [0025](0025-background-inspection.md)                 | Inspect worktrees in the background, after the list appears                                                                       | Accepted | #11              |
| [0026](0026-remove-worktrees-with-git.md)             | Remove worktrees with git, through the same plan and execute path as folders                                                      | Accepted | #13              |
| [0027](0027-removal-policy-by-verdict.md)             | Safe worktrees go in bulk, unsafe ones alone after a backup, and in-use or locked ones stay                                       | Accepted | #13              |
| [0028](0028-identity-token.md)                        | Each step carries an identity, and running skips a step whose item changed since the user reviewed it                             | Accepted | #13              |
| [0029](0029-worktree-backups-as-commits.md)           | Back up a worktree as a commit under `refs/reclaim/backups`, built with an index of its own                                       | Accepted | #13              |
| [0030](0030-warn-about-ignored-files.md)              | The plan names the ignored files that removing a worktree deletes, leaving out what tools make again                              | Accepted | #13              |
| [0031](0031-docker-items-path-and-size.md)            | A Docker item's `path` is the VM disk that holds its bytes, and its size comes from its source in `Item.size`                     | Accepted | #15              |
| [0032](0032-list-docker-once-per-search.md)           | List Docker once per search, on a thread of its own, not as a `Provider`                                                          | Accepted | #15              |
| [0033](0033-docker-engine-and-listing.md)             | Find the current engine with `docker context inspect`, list it with `docker system df` and `docker image ls`, and never run `orb` | Accepted | #15              |
| [0034](0034-remove-docker-objects-one-by-one.md)      | Remove each Docker object with its own `docker ... rm` command, never with `-f` or a bulk prune                                   | Accepted | #15              |
| [0035](0035-start-engine-on-click.md)                 | Start a stopped engine only when the user clicks Start, through a command of its own                                              | Accepted | #15              |
| [0036](0036-ci-and-releases.md)                       | Check every PR in CI, and release with release-please from the version in `Cargo.toml`                                            | Accepted | #12, #16         |
| [0037](0037-only-the-newest-scan-runs.md)             | Only the newest scan runs, and a scan stops when its callback returns `Break`                                                     | Accepted | #18              |
| [0038](0038-strict-csp-and-no-opener-access.md)       | The webview gets no plugin permissions, and release builds load it under a strict CSP                                             | Accepted | #19              |
| [0039](0039-update-in-place-from-github-releases.md)  | Reclaim updates itself from a signed feed on the newest GitHub release, driven only from Rust                                     | Proposed | —                |
| [0040](0040-install-with-a-curl-script.md)            | Install with a `curl \| sh` script, so the app opens without a Gatekeeper warning                                                 | Proposed | #22              |
| [0041](0041-project-icons.md)                         | Show an icon for each project, repo and worktree, from an image inside its folder, served through an `icon:` protocol             | Proposed | —                |
| [0042](0042-zoom-with-tauri-hotkeys.md)               | Text is bigger by default, and Cmd + / Cmd − / Cmd 0 zoom with Tauri's own hotkeys                                                | Proposed | —                |
| [0043](0043-languages-and-frameworks.md)              | Show a project's languages and frameworks, from the files it commits                                                              | Proposed | —                |
| [0044](0044-show-the-last-scan-on-launch.md)          | Keep the last complete scan on disk, show it on launch, and scan again on the first launch of each day                            | Proposed | —                |
| [0045](0045-view-tabs-in-the-top-bar.md)              | The views are tabs centered in a top bar, not a sidebar                                                                           | Proposed | —                |
| [0046](0046-overview-by-what-can-go-and-by-kind.md)   | The Overview splits the space by what can go, and groups it by kind                                                               | Proposed | —                |
| [0047](0047-delete-whole-projects.md)                 | Delete whole projects and repos, picked one by one in the table                                                                   | Proposed | —                |
| [0048](0048-choose-light-dark-or-system-theme.md)     | Choose a light, dark or system theme, set through Tauri's `setTheme`                                                              | Proposed | —                |
