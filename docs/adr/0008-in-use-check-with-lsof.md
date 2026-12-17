# 0008. Check "in use" with one `lsof` call right before each step

## Status

Accepted. Landed in PR #6 (CMG-127). PR #10 adds `working_folders`. PR #15 also leaves out a fork of Reclaim that has not yet run its program.

Updated by [ADR 0034](0034-remove-docker-objects-one-by-one.md) in PR #15. Docker steps skip this check, because the VM disk is always open.

## Context

Deleting a folder that a running program uses can break that program or corrupt what it writes. Before each step of a cleanup, Reclaim needs to know whether any process has something open inside the folder. The check runs right before the delete, so it must be fast.

## Decision

Right before each step, `recheck` lists every open file of the user's other processes with `lsof`, and skips the step when any listed path is inside the step's folder.

## How it works

- `MacOs::open_files` in `crates/core/src/platform/macos.rs` runs `/usr/sbin/lsof -n -P -w -F cRn` through `process::run` with a 10 s limit (`LSOF_TIME_LIMIT`).
  - `-n` and `-P` skip turning addresses and ports into names, which can be slow.
  - `-w` hides warnings.
  - `-F cRn` prints one field per line. Each process starts with a `p` line, its pid. Reclaim also asks for `c`, the command name, `R`, the parent's pid, and `n`, the file names.
- `lsof` runs with `LC_ALL=en_US.UTF-8`. With no locale, which is normal for an app opened from Finder, it prints `café` as `caf\xc3\xa9`, and that path never matches the folder.
- `read_name` turns the escapes `lsof` still prints (`\\`, `\b`, `\f`, `\n`, `\r`, `\t`, `\xNN`) back into raw bytes, and builds the path with `OsString::from_vec`, because Unix file names are not always UTF-8. Names that do not start with `/` are ignored.
- `lsof` prints other control bytes as `^` plus a character, which cannot be told apart from a real `^`. From the first such byte, or an unknown escape, only the start of the path is known. It becomes `OpenFile::StartsWith`, and `may_be_in` skips every step that start could lead into. The check fails closed.
- The list includes each process's working folder and the libraries it maps. A dev server that maps a native addon from `node_modules`, such as `fsevents.node`, keeps that `node_modules` from being deleted.
- `recheck` in `crates/core/src/action.rs` skips a step with "It is in use: <file> is open." when an open path is inside the step's folder, and with "It may be in use: a file whose path starts with <start> is open." for an `OpenFile::StartsWith`.
- If `lsof` fails or runs past the limit, that step and every later step are skipped with the same reason. A hung `lsof` costs the limit once, not once per folder.
- `processes` splits the output at each `p` line. Then the `lsof` function in the same file leaves out two kinds of process:
  - Reclaim's own process, the one whose pid is `std::process::id()`. A scan still walking a cache holds its folders open, and would otherwise block deleting it.
  - A fork of Reclaim that has not yet run its program: a process whose parent is Reclaim and whose command is still Reclaim's. Between fork and exec, a child holds Reclaim's open files under its own pid. In CI, `lsof` listed them as another process's while other tests started commands, and the open-files test failed (PR #15).
- `process::run` starts `lsof` in a session of its own, through `Reaped`. On a timeout it sends `SIGTERM` and waits up to 5 s. `Reaped` implements `Drop`, the Rust trait whose code runs when a value goes out of scope, and its `drop` kills the process group with `SIGKILL` and reaps the child. So no early return leaves `lsof` running.
- PR #10 adds `Platform::working_folders`, which runs `lsof -a -d cwd -n -P -w -F cRn` and leaves out the same processes. `-a -d cwd` keeps only each process's working folder. Worktrees use it (see [ADR 0022](0022-worktree-in-use-and-creator.md)).

## Alternatives considered

- **`lsof +D <folder>` per step.** Rejected for speed. `lsof +D ~/Library/Caches` took 10.2 s. One full `lsof` filtered by path prefix took about 0.3 s in the first version of PR #6.
- **One `lsof` call per cleanup.** The first version of PR #6. A review found that a file opened after the call, while earlier steps were deleting, was not caught, though the docs and the UI promised a check right before each folder. A full call took 0.16 s on the development Mac, so one call per step costs little.

## Consequences

- `lsof` without root sees only the user's own processes. Files that other users or root hold open are not caught.
- An app that has no file open right now but will write again, such as a running browser, is not caught.
- A pure-JavaScript server that closed every file is not caught.
- A file opened in the short gap between a step's check and its delete is not caught.
- A fork of Reclaim is left out only until it runs its program. After exec, its command differs, so its open files count again.
