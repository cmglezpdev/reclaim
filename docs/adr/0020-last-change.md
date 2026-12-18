# 0020. A project's last change is its newest file, leaving out junk

## Why

To clean build junk in bulk, the user wants to pick inactive projects, such as those unchanged for six months. That needs a date per project that means "when I last worked here". A `node_modules` reinstall or a build touches thousands of files without any work by the user, so that date must not count them.

## Decision

A project's last change is the newest modification time of any file in it, repos inside it included. Folder times do not count. The date leaves out build junk, the folders the search skips, and links. Junk takes the date of its nearest repo or project.

The age filter keeps items whose date is unknown, so the user still sees them.

## Rejected

- The last commit. It misses uncommitted work. It is still a fact on each repo.
- Access time. APFS updates it lazily, so it cannot be trusted.
- The project folder's own modification time. It changes only when an entry is added to the folder or removed from it, not when a file deeper inside changes.
- The newest time of any file or folder. A folder's own time moves when Finder writes a `.DS_Store` into it or a build adds junk to it. Cleaning junk would then make a project look active.
- Each folder returns its newest time up a recursive walk. A 473-level folder tree aborted the app (see [ADR 0014](0014-search-the-home-folder.md)). Shared counters let the flat walk add times to every project around a folder.
- Spotlight's `kMDItemLastUsedDate`. It is meant for apps, and it was empty for many apps, Xcode included.

## Limits

- The search reads the time of every file inside projects. With build junk, discovery on the test Mac went from 1.11 to 1.28 s to 1.49 to 1.70 s.
- Junk in a monorepo package takes the repo's date, so the package is as active as its repo.
- Any tool that touches a file outside the skipped folders, such as an editor that rewrites a settings file, makes the project look active.
- A project whose files the search cannot read, or that holds only folders, has no date.
