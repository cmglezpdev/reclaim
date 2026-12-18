# 0037. Only the newest scan runs, and a scan stops when its callback returns `Break`

## Status

Accepted. Landed in PR #18.

Updated by [ADR 0044](0044-show-the-last-scan-on-launch.md). The page no longer scans each time it loads: it shows the last complete scan and scans again only when that scan is from an earlier calendar day. A scan runs through `Registry::scan`, which keeps a scan that finishes and nothing from one that stops.

## Context

The page starts a scan each time it loads, and `measure_items` runs it on a thread of its own (see [ADR 0005](0005-measuring-folder-sizes.md)). Before PR #18, that thread ran until it had walked every item, even after its page was gone, and nothing stopped a second scan from starting beside it. A reload during a long scan left two full disk walks reading at the same time.

`measure` checked for progress only after it counted a file. A walk through folders or unreadable entries alone never reported, so nothing could have stopped it either.

## Decision

`scan` and `measure` take a callback that returns `ControlFlow<()>`, and they stop as soon as it returns `Break`. The `measure_items` command numbers each scan, and a scan's callback returns `Break` once a newer scan has started. The page also drops what an older scan still sends.

## How it works

- `ControlFlow<B, C>` is a standard Rust enum with two variants: `Continue(C)` to go on and `Break(B)` to stop. The `?` operator works on it as it does on `Result`. It returns early on `Break` and unwraps `Continue`.
- `measure_every` in `crates/core/src/measure.rs` checks before each walk entry, of any kind, whether `PROGRESS_INTERVAL` (100 ms) has passed. When it has, it calls the callback. On `Break` it returns, which drops the `jwalk` iterator and stops its worker threads.
- `scan` passes each `ScanEvent` to its callback. On `Break` it returns at once and sends nothing more, not even `Finished`. `measure_whole`, which plans use, passes a callback that never breaks.
- `LatestScan` in `src-tauri/src/lib.rs` wraps an `AtomicU64` that Tauri manages. An `AtomicU64` is a number that several threads can read and change without a lock. `measure_items` takes its number with `fetch_add(1, Ordering::SeqCst) + 1`, because `fetch_add` returns the old value.
- Before each event, the scan's callback compares `LatestScan` with its own number and returns `Break` when they differ. It also returns `Break` when `Channel::send` fails, which happens only once the app is shutting down.
- In `src/hooks/use-scan.ts`, `rescan` numbers each scan in the `latestScan` ref. The list, the verdicts, the scan events and a failure reach the reducer only while `isLatest()` is true.
- Tests: `scan_sends_every_item_then_finished`, `scan_stops_when_told_to` and `measure_stops_partway_when_told_to`.

## Alternatives considered

- **Drop old events in the page, and let old scans finish.** Rejected. The old walk would keep reading the disk beside the new one, which is the problem.
- **Stop when sending on the channel fails.** Not enough on its own. `send` fails only when the app shuts down, so a reload would not stop the old scan.
- **A command that the page calls to stop its scan.** Not chosen. A page that reloads or closes may never call it. The next scan's start always reaches Rust, because the page starts a scan on every load.

## Consequences

- A scan stops at its next check. A folder that is slow to read holds the walk between entries, so it delays the stop.
- One last event from an old scan can still go out as a new scan starts. The page drops it.
- Any new scan stops the one before it. The app has one window, so the newest scan is the one the user sees.
- This changes the progress rule of ADR 0005: the check runs before each entry, not after each counted file, and it still runs at most every 100 ms.
