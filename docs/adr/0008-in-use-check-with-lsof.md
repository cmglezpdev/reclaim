# 0008. Check "in use" with one `lsof` call per cleanup

## Status

Proposed — PR #6 (CMG-127). PR #10 adds `working_folders`.

Updated by [ADR 0034](0034-remove-docker-objects-one-by-one.md) in PR #15. Docker steps skip this check, because the VM disk is always open.

## Context

Deleting a folder that a running program uses can break that program or corrupt what it writes. Before each step of a cleanup, Reclaim needs to know whether any process has something open inside the folder. The check runs right before the delete, so it must be fast.

## Decision

`execute` lists every open file of the user's processes once, with `lsof`, and skips a step when any listed path is inside the step's folder.

## How it works

- `MacOs::open_files` in `crates/core/src/platform/macos.rs` runs `/usr/sbin/lsof -n -P -w -F n` through `process::run` with a 10 s limit (`LSOF_TIME_LIMIT`).
  - `-n` and `-P` skip turning addresses and ports into names, which can be slow.
  - `-w` hides warnings.
  - `-F n` prints one field per line. Reclaim keeps the lines that start with `n`, the file names.
- Names are read as raw bytes (`OsStr::from_bytes`), because Unix file names are not always UTF-8. One odd name cannot break the whole check.
- The list includes each process's working folder and the libraries it maps. A dev server that maps a native addon from `node_modules`, such as `fsevents.node`, keeps that `node_modules` from being deleted.
- `run` in `crates/core/src/action.rs` skips a step with "It is in use: <file> is open." when an open path starts with the step's path.
- If `lsof` fails or runs past the limit, `execute` skips every step.
- PR #10 adds `Platform::working_folders`, which runs `lsof -a -d cwd -n -P -w -F n`. `-a -d cwd` keeps only each process's working folder. Worktrees use it (see [ADR 0022](0022-worktree-in-use-and-creator.md)).

## Alternatives considered

- **`lsof +D <folder>` per step.** Rejected for speed. `lsof +D ~/Library/Caches` took 10.2 s. One full `lsof` filtered by path prefix took about 0.3 s (PR #6).

## Consequences

- `lsof` without root sees only the user's own processes. Files that other users or root hold open are not caught.
- An app that has no file open right now but will write again, such as a running browser, is not caught.
- A pure-JavaScript server that closed every file is not caught.
- A file opened between the check and the delete is not caught.
