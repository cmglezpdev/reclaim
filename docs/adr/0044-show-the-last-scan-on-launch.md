# 0044. Keep the last complete scan on disk, show it on launch, and scan again on the first launch of each day

## Status

Accepted. Landed in PR #27.

## Context

Reclaim scanned everything each time it opened. On the dev Mac a full scan takes about 87 s: discovery 7.5 s, measuring 1,041 items 70 s, and worktree verdicts 8.9 s. Until it ends, the sizes count up from zero, so each launch made the user wait a minute and a half for numbers Reclaim had already found the last time.

Most of what a scan finds is still true an hour later. It goes wrong overnight. A developer works through the day, and the next morning has new worktrees, merged branches and new build output. A week-old list of worktrees and branches is mostly wrong.

## Decision

- A scan that runs to the end becomes a snapshot: when it ran, the items it listed, and the size of each. The core keeps it in memory and in `last-scan.json` in `Platform::data_dir`, next to `history.jsonl`.
- On launch the core reads the snapshot back, and the page shows it at once, with its age in the header: "1,041 items · scanned 3 hours ago".
- When the snapshot is from an earlier calendar day, in the Mac's own time zone, the page scans again at once, with the old list on screen until the new one is listed. A snapshot from today is not scanned again until the user clicks **Rescan**. A scan at 5 p.m. on the 15th is scanned again at the first launch on the 16th, at 9 a.m. or at noon, and not at every launch on the 15th.
- Verdicts are not in the snapshot. The page asks for them again on each launch.
- A snapshot from another version of Reclaim is ignored.

## How it works

- `crates/core/src/snapshot.rs` holds `Snapshot { taken_at, items, sizes }`, where `sizes` is a `Vec<Measured { id, size, files, unreadable }>`, and `LastScan { snapshot, stale }`. `Item` and every type inside it derive `Deserialize` to read the file back. No command takes an `Item` from the page, so this opens no new way for the page to name a path ([ADR 0002](0002-ui-shows-rust-decides.md)).
- `Snapshot::is_stale(now, zone)` turns `taken_at` and `now` into calendar days in `zone` and compares them. The registry passes `TimeZone::system()`, the Mac's time zone. The standard library knows nothing of time zones, so the core uses the `jiff` crate: `jiff::Timestamp::from_second` makes an instant from the seconds, and `TimeZone::to_datetime` gives the date and time on the clock in that zone, daylight saving time included. The `time` crate, already in the tree through Tauri, refuses to read the local offset on macOS in a program with more than one thread, and Reclaim always has several. `is_stale` takes `now` and `zone` as arguments instead of reading the clock, so tests check 5 p.m. against 11:59 p.m. the same day and 9 a.m. the next day, and the same two instants in two zones. A snapshot taken after `now` means the clock moved back, and it counts as stale.
- The file is the snapshot with one more field, `version`, set from `env!("CARGO_PKG_VERSION")` when the core is built. The workspace shares one version, so the core's version is the app's. A file whose `version` differs is ignored, because detectors and the catalog change between versions, and an old file would list items the new version would not find.
- `snapshot::write` writes `last-scan.json.tmp`, then renames it to `last-scan.json`. On one volume, `rename` swaps the name in a single step, so a reader sees the old file or the new one whole, never half of one. A crash during the write leaves only a stray `.tmp`. A write that fails is ignored: the snapshot is only a cache, and the next launch scans.
- `Registry::scan` replaces the free `scan` in `measure_items`. It takes `Registry::items` once, calls `scan` on them, and collects each `ScanEvent::Measured`. The callback of `scan` is an `Fn`, a closure that may only read what it captures, so it cannot push to a plain `Vec`. The `Vec` sits in a `RefCell`, which checks borrows when the program runs instead of when it compiles, so `borrow_mut` can change it from inside an `Fn`. Everything runs on one thread, so a `RefCell` is enough, and a `Mutex` is not needed.
- `Registry::scan` holds back `Finished`. Once `scan` returns, it writes the snapshot, keeps it, and only then sends `Finished` on. A page that reloads right after `finished` finds the new snapshot. A scan that stops with `Break` returns before that, so it keeps nothing ([ADR 0037](0037-only-the-newest-scan-runs.md)).
- `Registry::keep` holds the write lock of `last_scan` while it writes the file, so two scans that finish together cannot write `last-scan.json.tmp` at the same time.
- `Registry` counts searches and cleanups in `changes`, an `AtomicU64`, a number that several threads can change without a lock. `discover` adds one when it starts. `Registry::scan` reads the number before it takes its items, and `keep` saves the snapshot only if the number is the same. A scan that a search overtook measured a list that the search replaces, so it keeps nothing. That matters because the page runs `listItems` for about 7.5 s before `measureItems` stops the older scan ([ADR 0037](0037-only-the-newest-scan-runs.md)).
- When a cleanup ran at least one step, `execute` calls `Registry::forget_last_scan`. It adds one to `changes`, so a scan that is running cannot keep what it measured before the cleanup. It also deletes `last-scan.json` and drops the snapshot in memory. The page rescans after a cleanup, and if the user quits before that rescan ends, the next launch finds no snapshot and scans, instead of showing the cleaned items as still there.
- A new icon from `Registry::set_icon` is written into the kept scan too ([ADR 0041](0041-project-icons.md)), so the next launch shows the icon the user picked and not the one from the scan.
- `run` in `src-tauri/src/lib.rs` calls `Registry::restore` right after `Registry::with_defaults`. `restore` reads the file and puts each item back where a search would: `Projects` and `Worktrees` items in `discovered`, `Docker` items in `in_docker`. `Caches` items are left out, because providers list them fresh on each call. So `find`, `reveal_item`, `plan_actions`, `inspect_items` and `start_engine` work on the restored items before any search.
- The `last_scan` command returns `Registry::last_scan`: the snapshot, and whether it is stale at the current time.
- In `src/hooks/use-scan.ts`, the launch asks `commands.lastScan()`. With no snapshot, or when the call fails, it runs `rescan`. Otherwise it dispatches `restored`, which shows every item with its size done, and sets `scannedAt` to the snapshot's `takenAt`. Then it runs `rescan` when the snapshot is stale, or only the inspection when it is not, numbered like a rescan so a later **Rescan** drops its result. `finished` sets `scannedAt` to the current time.
- The page also asks `commands.lastScan()` each time the window comes back into focus while no scan runs, and rescans when the snapshot is stale. A Reclaim left open overnight therefore scans the first time the user comes back to it the next day, as a launch would.
- `ScannedAge` in `src/App.tsx` re-renders itself each minute with `setInterval`, so the age stays current without re-rendering the app. `formatAge` in `src/lib/format.ts` now reads "just now" below a minute, "N minutes ago" below an hour, and "N hours ago" below a day.
- Tests: `the_next_launch_lists_and_finds_what_a_finished_scan_measured`, `a_scan_stopped_early_keeps_nothing`, `a_snapshot_is_stale_from_the_next_calendar_day_or_when_taken_in_the_future`, `the_calendar_day_is_the_one_in_the_users_time_zone`, `the_next_launch_shows_an_icon_picked_after_the_scan`, `a_scan_that_a_search_overtook_keeps_nothing`, `a_cleanup_that_deletes_something_drops_the_last_scan`, `a_cleanup_that_skips_everything_keeps_the_last_scan`, `ignores_a_snapshot_from_another_version` and `ignores_a_file_that_is_not_a_snapshot`.

## Alternatives considered

- **Keep the snapshot in the page's `localStorage`.** Rejected. The registry must know the items, so that `find`, plans and **Show in Finder** work on them before any search. A list only the page knows would name ids that the core cannot find.
- **Scan again when the snapshot is a week old.** Rejected. A list of worktrees and branches from a week ago is mostly wrong for someone who makes worktrees daily. A rescan once a day costs about 90 s in the background while the old list stays on screen.
- **Scan again 24 hours after the last scan.** Rejected. After a scan at 9 p.m., the next morning would show last night's list until 9 p.m. The first look of the day is the one that should be fresh, and a rescan costs about 90 s in the background while the old list stays on screen.
- **Decide the day in the page, with JavaScript's `Date`.** Not chosen. It would need no crate, but whether to measure again is a decision, and decisions live in the core ([ADR 0002](0002-ui-shows-rust-decides.md)), where tests can check it.
- **Scan on every launch, as before, and show the snapshot only while it runs.** Not chosen. It saves no time: every launch still walks the whole disk.
- **Keep verdicts in the snapshot.** Rejected. A verdict depends on uncommitted changes and on pull requests, which change by the hour. [ADR 0016](0016-discovery-cache-and-confirm.md) and [ADR 0025](0025-background-inspection.md) already ask again on each scan, and a cleanup makes the verdict again anyway. The inspection takes about 9 s, while the list and the sizes show at once.
- **Read a snapshot from any version.** Rejected. A new detector or catalog entry would not show until the next scan, and an item an old version found could be gone from the new one.

## Consequences

- A launch on the same day as the last scan shows the list and every size at once, and only the verdicts arrive later. On the dev Mac the file holds 1,042 items in 0.8 MB, and `restore` reads it in 1.9 ms in a release build.
- Sizes and facts can be from earlier the same day. The header says how old, and **Rescan** refreshes them.
- A stale snapshot never authorizes an action. `find` checks each found folder again ([ADR 0016](0016-discovery-cache-and-confirm.md)), a plan measures each step again, and a cleanup checks each step again ([ADR 0007](0007-safe-action-path.md)).
- The file lives in the user's own data folder, next to `history.jsonl`, and Reclaim trusts it as it trusts the user's other files. `find` checks that a found folder is still what the file says, but until the next search an item's actions, and a Docker engine's **Start** command, come from the file as written. Something that can change the file can already run any program as the user, and every action still waits for the user's click.
- An update to a new version scans on its first launch.
- A page that reloads during a scan starts no new scan while the snapshot is fresh. Only a newer scan stops a scan ([ADR 0037](0037-only-the-newest-scan-runs.md)), so the old one runs to its end in the background and becomes the last scan. Only one walk runs, but the reloaded page shows the snapshot from before it until the next **Rescan** or launch.
