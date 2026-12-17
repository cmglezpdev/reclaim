# 0020. A project's last change is its newest file, leaving out junk

## Status

Accepted. Landed in PR #9 (CMG-130).

## Context

To clean build junk in bulk, the user wants to pick inactive projects: "unchanged for six months". That needs a date per project that means "when I last worked here". The obvious dates are wrong:

- The last commit misses uncommitted work.
- macOS updates a file's access time lazily on APFS, so access times cannot be trusted.
- A folder's own modification time changes only when an entry is added to it or removed from it, not when a file deeper inside changes.
- A `node_modules` reinstall or a build touches thousands of files without any work by the user.

## Decision

`Item.last_change` is the newest modification time of any file or folder in the project. It leaves out build junk, the folders the search skips, and links. Junk takes the date of its nearest repo or project.

## How it works

- `Search::visit` in `crates/core/src/discover.rs` returns `Option<SystemTime>`, the newest change below a folder. Each folder computes it bottom-up: `entries.par_iter()` maps each entry to its time and takes `.max()`. `Option` orders `None` below any `Some`, so unknown times never win.
- The time is `fs::symlink_metadata(path).modified()`, one `lstat` per entry.
- File times are read only inside a folder where a detector found something (`in_found`). Outside projects, the search reads folder entries but no file times.
- Left out: links, entries that match `[skip] names` (such as `.git`, `.DS_Store` and `node_modules`), `[skip] paths`, folders on another device, and items found as entries, such as junk folders.
- `resolve` sets `last_change` on each owner item from its folder's newest time. An item found as an entry, such as `node_modules`, takes the newest time of its nearest owner, so it carries its project's date.
- `Timestamp` is whole seconds since 1970 UTC.
- `src/components/section-view.tsx` offers "Unchanged for at least" 1 month, 3 months, 6 months or 1 year as a filter on `lastChange`. The details sheet shows the date.

## Alternatives considered

- **Last commit.** Rejected as the main date. It misses uncommitted work. It is still a fact on each repo.
- **Access time.** Rejected. APFS updates it lazily.
- **The folder's own modification time.** Rejected. It only changes when its direct entries change.
- **Spotlight's `kMDItemLastUsedDate`.** Rejected. It is meant for apps, and it was empty for many apps, Xcode included.

## Consequences

- The search runs one `lstat` per file inside projects. Discovery went from 1.26 s to between 1.61 and 1.78 s with this and build junk together (PR #9).
- A package in a monorepo is as active as its repo, because junk takes the date of its nearest owner.
- Any tool that touches a file outside the skipped folders, such as an editor that rewrites a settings file, makes the project look active.
