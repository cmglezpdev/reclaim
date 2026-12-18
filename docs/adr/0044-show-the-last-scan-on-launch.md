# 0044. Keep the last complete scan on disk, show it on launch, and scan again only when it is a day old

## Status

Accepted. Landed in PR #27.

## Context

Reclaim scanned everything each time it opened. On the dev Mac a full scan takes about 87 s: discovery 7.5 s, measuring 1,041 items 70 s, and worktree verdicts 8.9 s. Until it ends, the sizes count up from zero, so each launch made the user wait a minute and a half for numbers Reclaim had already found the last time.

Most of what a scan finds is still true an hour later. It goes wrong with time. Someone who makes worktrees every day finds a week-old list of worktrees and branches mostly wrong.

## Decision

- A scan that runs to the end becomes a snapshot: when it ran, the items it listed, and the size of each. The core keeps it in memory and in `last-scan.json` in `Platform::data_dir`, next to `history.jsonl`.
- On launch the core reads the snapshot back, and the page shows it at once, with its age in the header: "1,041 items · scanned 3 hours ago".
- When the snapshot is more than 24 hours old, the page scans again at once, with the old list on screen until the new one is listed. A younger snapshot is not scanned again until the user clicks **Rescan**.
- Verdicts are not in the snapshot. The page asks for them again on each launch.
- A snapshot from another version of Reclaim is ignored.

## How it works

- `crates/core/src/snapshot.rs` holds `Snapshot { taken_at, items, sizes }`, where `sizes` is a `Vec<Measured { id, size, files, unreadable }>`, and `LastScan { snapshot, stale }`. `Item` and every type inside it derive `Deserialize` to read the file back. No command takes an `Item` from the page, so this opens no new way for the page to name a path ([ADR 0002](0002-ui-shows-rust-decides.md)).
- `STALE_AFTER` is a `Duration` of 24 hours. `Duration` is the standard library's span of time. `Snapshot::is_stale(now)` compares the snapshot's age in seconds with it. It takes `now` as an argument instead of reading the clock, so tests can check 23 h, 25 h and a snapshot from the future without waiting. A snapshot taken after `now` means the clock moved back, and it counts as stale.
- The file is the snapshot with one more field, `version`, set from `env!("CARGO_PKG_VERSION")` when the core is built. The workspace shares one version, so the core's version is the app's. A file whose `version` differs is ignored, because detectors and the catalog change between versions, and an old file would list items the new version would not find.
- `snapshot::write` writes `last-scan.json.tmp`, then renames it to `last-scan.json`. On one volume, `rename` swaps the name in a single step, so a reader sees the old file or the new one whole, never half of one. A crash during the write leaves only a stray `.tmp`. A write that fails is ignored: the snapshot is only a cache, and the next launch scans.
- `Registry::scan` replaces the free `scan` in `measure_items`. It takes `Registry::items` once, calls `scan` on them, and collects each `ScanEvent::Measured`. The callback of `scan` is an `Fn`, a closure that may only read what it captures, so it cannot push to a plain `Vec`. The `Vec` sits in a `RefCell`, which checks borrows when the program runs instead of when it compiles, so `borrow_mut` can change it from inside an `Fn`. Everything runs on one thread, so a `RefCell` is enough, and a `Mutex` is not needed.
- `Registry::scan` holds back `Finished`. Once `scan` returns, it writes the snapshot, keeps it, and only then sends `Finished` on. A page that reloads right after `finished` finds the new snapshot. A scan that stops with `Break` returns before that, so it keeps nothing ([ADR 0037](0037-only-the-newest-scan-runs.md)).
- `Registry::keep` holds the write lock of `last_scan` while it writes the file, so two scans that finish together cannot write `last-scan.json.tmp` at the same time.
- `run` in `src-tauri/src/lib.rs` calls `Registry::restore` right after `Registry::with_defaults`. `restore` reads the file and puts each item back where a search would: `Projects` and `Worktrees` items in `discovered`, `Docker` items in `in_docker`. `Caches` items are left out, because providers list them fresh on each call. So `find`, `reveal_item`, `plan_actions`, `inspect_items` and `start_engine` work on the restored items before any search.
- The `last_scan` command returns `Registry::last_scan`: the snapshot, and whether it is stale at the current time.
- In `src/hooks/use-scan.ts`, the launch asks `commands.lastScan()`. With no snapshot, or when the call fails, it runs `rescan`. Otherwise it dispatches `restored`, which shows every item with its size done, and sets `scannedAt` to the snapshot's `takenAt`. Then it runs `rescan` when the snapshot is stale, or only the inspection when it is not, numbered like a rescan so a later **Rescan** drops its result. `finished` sets `scannedAt` to the current time.
- `ScannedAge` in `src/App.tsx` re-renders itself each minute with `setInterval`, so the age stays current without re-rendering the app. `formatAge` in `src/lib/format.ts` now reads "just now" below a minute, "N minutes ago" below an hour, and "N hours ago" below a day.
- Tests: `the_next_launch_lists_and_finds_what_a_finished_scan_measured`, `a_scan_stopped_early_keeps_nothing`, `a_snapshot_is_stale_after_a_day_or_when_taken_in_the_future`, `ignores_a_snapshot_from_another_version` and `ignores_a_file_that_is_not_a_snapshot`.

## Alternatives considered

- **Keep the snapshot in the page's `localStorage`.** Rejected. The registry must know the items, so that `find`, plans and **Show in Finder** work on them before any search. A list only the page knows would name ids that the core cannot find.
- **Scan again when the snapshot is a week old.** Rejected. A list of worktrees and branches from a week ago is mostly wrong for someone who makes worktrees daily. A rescan once a day costs about 90 s in the background while the old list stays on screen.
- **Scan on every launch, as before, and show the snapshot only while it runs.** Not chosen. It saves no time: every launch still walks the whole disk.
- **Keep verdicts in the snapshot.** Rejected. A verdict depends on uncommitted changes and on pull requests, which change by the hour. [ADR 0016](0016-discovery-cache-and-confirm.md) and [ADR 0025](0025-background-inspection.md) already ask again on each scan, and a cleanup makes the verdict again anyway. The inspection takes about 9 s, while the list and the sizes show at once.
- **Read a snapshot from any version.** Rejected. A new detector or catalog entry would not show until the next scan, and an item an old version found could be gone from the new one.

## Consequences

- A launch within a day of the last scan shows the list and every size at once, and only the verdicts arrive later. On the dev Mac the file holds 1,042 items in 0.8 MB, and `restore` reads it in 1.9 ms in a release build.
- Sizes and facts can be up to a day old. The header says how old, and **Rescan** refreshes them.
- A stale snapshot never authorizes an action. `find` checks each found folder again ([ADR 0016](0016-discovery-cache-and-confirm.md)), a plan measures each step again, and a cleanup checks each step again ([ADR 0007](0007-safe-action-path.md)).
- The file lives in the user's own data folder, next to `history.jsonl`, and Reclaim trusts it as it trusts the user's other files. `find` checks that a found folder is still what the file says, but until the next search an item's actions, and a Docker engine's **Start** command, come from the file as written. Something that can change the file can already run any program as the user, and every action still waits for the user's click.
- An update to a new version scans on its first launch.
- A page that reloads during a scan starts no new scan while the snapshot is fresh. Only a newer scan stops a scan ([ADR 0037](0037-only-the-newest-scan-runs.md)), so the old one runs to its end in the background and becomes the last scan. Only one walk runs, but the reloaded page shows the snapshot from before it until the next **Rescan** or launch.
