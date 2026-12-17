# 0010. Record every cleanup step as one JSON line

## Status

Accepted. Landed in PR #6 (CMG-127).

Updated by [ADR 0029](0029-worktree-backups-as-commits.md) in PR #13. A line has a `backup` key when its step made a backup.

## Context

After a cleanup, the user may ask what Reclaim deleted, when, and how much it freed. A future history view and a future undo need the same record. The record must survive a crash in the middle of a cleanup.

## Decision

`execute` appends one JSON line per step to `history.jsonl` in the platform's data folder. A step is recorded once it reaches the re-checks in `run`, whether it ran, was skipped or failed.

## How it works

- `History::open` in `crates/core/src/history.rs` creates `data_dir()` if needed and opens `history.jsonl` with `create(true)` and `append(true)`. On macOS the folder is `~/Library/Application Support/io.github.cmglezpdev.reclaim`.
- `History::record` writes an `Entry` with `serde_json::to_vec` and a newline, in one `write_all` call. The entry has `at` (seconds since 1970 UTC), the fields of the `PlanStep` flattened to the top level with `#[serde(flatten)]`, and the `result`. The keys are camelCase. A line holds `at`, `id`, `kind`, `name`, `path`, `action`, `size`, `risk`, `identity`, `notes`, `result` and, when there is one, `backup`.
- `Entry<'a>` borrows the step and the result instead of copying them. The lifetime `'a` tells the compiler that an `Entry` cannot outlive what it borrows.
- Each line is written as soon as its step ends, so the file holds every step that finished before a crash.
- If a line cannot be written, `execute` skips every remaining step with "Reclaim stopped because it could not write the history file", followed by the error.
- An item that `execute` leaves out before the re-checks, because it is gone, cannot be cleaned, or turned high risk, comes back as `Skipped` in the outcome and gets no line. So do the steps skipped after the history file failed to open or to take a line, or after `lsof` failed (see [ADR 0008](0008-in-use-check-with-lsof.md)).

## Alternatives considered

- **A database file.** Not needed yet. The history is append-only, and nothing queries it. JSON Lines needs no schema and no new crate, because `serde_json` is already a dependency.
- **No history.** Rejected. A permanent delete with no record leaves the user nothing to check.

## Consequences

- Nothing reads the history yet. A history view and undo come later.
- The file grows without limit. One line per step is small, so rotation can wait.
- Reclaim refuses to delete when it cannot record. A full disk can therefore block a cleanup that would free space.
- The line is written after the step ends. A crash while a step runs leaves no line for that step. Writing a line before each step too came up in the review of PR #6 and was declined.
