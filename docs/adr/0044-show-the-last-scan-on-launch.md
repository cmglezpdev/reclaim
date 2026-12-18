# 0044. Keep the last complete scan on disk, show it on launch, and scan again on the first launch of each day

## Why

Reclaim scanned everything each time it opened. On the dev Mac a full scan takes about 87 s: discovery 7.5 s, measuring 1,041 items 70 s, and worktree verdicts 8.9 s. Each launch made the user wait for numbers Reclaim had already found. Most of what a scan finds is still true an hour later, but it goes wrong overnight. The next morning a developer has new worktrees, merged branches and new build output.

## Decision

- A scan that runs to the end becomes a snapshot of the items it listed and their sizes. The core keeps it on disk and in memory. On launch the page shows it at once, with its age.
- The page scans again on the first launch, or the first return to the window, of each calendar day in the Mac's time zone. Until then only **Rescan** scans. The old list stays on screen while the new scan runs.
- Rust decides whether the snapshot is stale, because decisions live in the core where tests can check them ([ADR 0002](0002-ui-shows-rust-decides.md)).
- Only a scan that runs to the end is kept. A scan that stops early, or that a search overtakes, keeps nothing.
- A cleanup that ran a step deletes the snapshot. A user who quits before the rescan then never sees the cleaned items as present.
- Verdicts are not kept. They depend on uncommitted changes and pull requests, which change by the hour.
- A snapshot from another version of Reclaim is ignored, because detectors and the catalog change between versions.
- A snapshot never authorizes an action. Reclaim trusts the file for what it shows, never for a program to run. Finding an item checks its folder again, a plan measures again, and a cleanup checks each step again ([ADR 0007](0007-safe-action-path.md)). Tool commands read back from the file are dropped, and **Start** takes its command from the built-in engine catalog.

## Rejected

- Keep the snapshot in the page's `localStorage`. The registry must know the items, so finding an item, plans and **Show in Finder** work before any search.
- Scan again 24 hours after the last scan. After a scan at 9 p.m., the next morning would show last night's list until 9 p.m. The first look of the day is the one that should be fresh.
- Scan again when the snapshot is a week old. A week-old list of worktrees and branches is mostly wrong for someone who makes worktrees daily.
- Decide the day in the page with JavaScript's `Date`. The decision belongs in the core.
- Scan on every launch and show the snapshot only while it runs. Every launch would still walk the whole disk.
- Keep verdicts in the snapshot. The inspection takes about 9 s, while the list and the sizes show at once.
- Read a snapshot from any version. A new detector would not show until the next scan, and an item the old version found could be gone.

## Limits

- Sizes and facts can be from earlier the same day. The header says how old they are.
- A page that reloads during a scan starts no new scan while the snapshot is fresh. The old scan finishes in the background and becomes the last scan, but the page shows the older snapshot until the next **Rescan** or launch.
- An update to a new version scans on its first launch.
