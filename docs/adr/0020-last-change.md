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

`Item.last_change` is the newest modification time of any file in the project, repos inside it included. Folder times do not count. It leaves out build junk, the folders and names the search skips, and links. Junk takes the date of its nearest repo or project.

## How it works

- `Search::visit` in `crates/core/src/discover.rs` passes each subfolder a list of `owners`. An owner is a counter, an `Arc<AtomicU64>`, for each folder around it where a detector found something. A folder where a detector finds something pushes a new counter before it looks at its entries.
- `Arc` is a pointer that several threads can own at once. `AtomicU64::fetch_max` raises the number in one step that no other thread can interrupt, so the threads need no lock. `Ordering::Relaxed` is enough, because the counters are read only after `rayon::scope` has waited for every task.
- Each folder reads `fs::symlink_metadata(path).modified()` for each of its files, one `lstat` per file, and keeps the newest as seconds since 1970. It then calls `fetch_max` with that time on every owner counter. So a file deep inside a project raises the date of the project and of every repo or project around it.
- File times are read only when the folder has at least one owner. Outside projects, the search reads folder entries but no file times.
- Left out: folders' own times, links, entries that match `[skip] names` (such as `.git`, `.DS_Store` and `node_modules`), `[skip] paths`, folders that a provider already lists, folders on another device, and items found as entries, such as junk folders.
- After the walk, a counter that is still 0 becomes `None`. `resolve` sets `last_change` on each owner item from its folder's counter. An item found as an entry, such as `node_modules`, takes the time of its nearest owner, so it carries its project's date.
- `Timestamp` is whole seconds since 1970 UTC.
- `src/components/section-view.tsx` offers "Unchanged for at least" with Any time, 1 month, 3 months, 6 months or 1 year as a filter on `lastChange`. It keeps items whose date is unknown, and it unselects the selected items that it hides. The items table and the details sheet show the date and its age.

## Alternatives considered

- **Last commit.** Rejected as the main date. It misses uncommitted work. It is still a fact on each repo.
- **Access time.** Rejected. APFS updates it lazily.
- **The project folder's own modification time.** Rejected. It only changes when its direct entries change.
- **The newest time of any file or folder.** Rejected in PR #9. A folder's own time moves when Finder writes a `.DS_Store` into it or a build adds junk to it. Then cleaning junk would make a project look active. The test `the_last_change_of_a_project_and_its_junk_is_its_newest_own_file` checks that folder times do not count.
- **Each folder returns its newest time up a recursive `par_iter` walk.** Rejected in PR #9. A 473-level folder tree aborted the app (see [ADR 0014](0014-search-the-home-folder.md)). Shared counters let the flat walk of `scope.spawn` add times to every project around a folder.
- **Spotlight's `kMDItemLastUsedDate`.** Rejected. It is meant for apps, and it was empty for many apps, Xcode included.

## Consequences

- The search runs one `lstat` per file inside projects. Discovery went from 1.11 to 1.28 s on `main` to 1.49 to 1.70 s with this and build junk together (PR #9).
- A package in a monorepo is as active as its repo, because junk takes the date of its nearest owner.
- Any tool that touches a file outside the skipped folders, such as an editor that rewrites a settings file, makes the project look active.
- A project whose files the search cannot read, or that holds only folders, has no date. The filter keeps it, so the user still sees it.
