# 0002. The UI shows and asks, the Rust core decides and executes

## Status

Accepted. Landed in PR #1 (CMG-124).

Updated by [ADR 0038](0038-strict-csp-and-no-opener-access.md) in PR #19. The webview gets no plugin permissions, and release builds load it under a strict CSP.

## Context

Reclaim deletes files. Every safety rule, such as "re-check right before deleting" or "skip what is in use", must hold no matter what the UI does. A bug in a React component must not be able to delete the wrong folder.

The UI and the engine also share many types: items, plans, outcomes and scan events. Writing each type twice, once in Rust and once in TypeScript, lets the two drift apart.

## Decision

- Everything that measures, decides or deletes lives in `crates/core`. The TypeScript side shows data and asks the core to act.
- The UI names items by `ItemId` only. It never sends a path, and it never sends a plan back. `execute_plan` takes the ids again, each with the `identity` and `notes` the user reviewed, and plans again (see [ADR 0007](0007-safe-action-path.md) and [ADR 0028](0028-identity-token.md)).
- `tauri-specta` generates the TypeScript types and command wrappers from the Rust code. The generated file, `src/bindings.ts`, is committed and never edited by hand.

## How it works

- Core types derive `specta::Type` next to `serde::Serialize`. The two types the UI sends back derive `Deserialize`: `ItemId` in `crates/core/src/item.rs`, and `Approved { id, identity, notes }` in `crates/core/src/action.rs`.
- `run` in `src-tauri/src/lib.rs` builds a `tauri_specta::Builder` with `collect_commands![...]`. Debug builds export the bindings to `src/bindings.ts` when the app starts.
- Two builder options shape the output. `.dangerously_cast_bigints_to_number()` turns `u64` sizes into TypeScript `number`, which is exact because sizes stay far below 2^53. `.disable_serde_phases()` makes one TypeScript type per Rust type, because each type has the same shape in both directions.
- The `Registry` is Tauri managed state (`.manage(registry)`), and so is `LatestScan`, the number of the newest scan (see [ADR 0037](0037-only-the-newest-scan-runs.md)). A command receives managed state as `State<'_, T>` and calls one core function.
- Commands that take time are `#[tauri::command(async)]`, so they run off the main thread: `list_items`, `inspect_items`, `start_engine`, `plan_actions` and `execute_plan`. `measure_items` starts its own thread and streams `ScanEvent` values through a typed `Channel<ScanEvent>`.
- The webview gets no permission beyond `core:default` (`src-tauri/capabilities/default.json`). `reveal_item` checks that the item still exists and offers `Reveal`, then calls `tauri_plugin_opener::reveal_item_in_dir` from Rust, so no script in the page can show a raw path in Finder (see [ADR 0038](0038-strict-csp-and-no-opener-access.md)).
- `specta` is pinned to `=2.0.0-rc.29` and `tauri-specta` to `=2.0.0-rc.30`. Both are release candidates, so an exact pin keeps a minor update from changing the generated file.

## Alternatives considered

- **Rules in TypeScript, through Tauri's file system and shell plugins.** Rejected. The rules would live in two places, and the UI could skip them by mistake.
- **Hand-written TypeScript types.** Rejected. They drift from the Rust types, and the compiler cannot catch the drift.
- **Sending the reviewed plan back to `execute_plan`.** Rejected. The core would have to trust data from the page. See [ADR 0007](0007-safe-action-path.md).

## Consequences

- `src/bindings.ts` changes only when a debug build of the app starts. A PR that changes an exported type or command must run the debug app and commit the result.
- specta's limits shape some Rust code. For example, specta rejects `#[serde(try_from)]` when the serialize and deserialize shapes differ, so `ToolCommand` in `crates/core/src/tool.rs` has a hand-written `Deserialize`.
- `src-tauri/src/lib.rs` has no logic of its own. A CLI can call the same core functions and get the same rules.
