# 0008. Check "in use" with one `lsof` call right before each step

## Why

Deleting a folder that a running program uses can break that program or corrupt what it writes. Before each step of a cleanup, Reclaim needs to know whether any process has something open inside the folder. The check runs right before the delete, so it must be fast.

## Decision

Right before each step, Reclaim lists every open file of the user's other processes with one `lsof` call. It skips the step when any listed path is inside the step's folder. The list includes each process's working folder and the libraries it maps, so a dev server that loaded a native addon from `node_modules` keeps that folder from deletion.

The check fails closed. When `lsof` fails or runs past its time limit, that step and every later step are skipped. When `lsof` prints a name that Reclaim cannot read back exactly, Reclaim skips every folder that the known start of the name could lead into.

## Rejected

- `lsof +D <folder>` per step. Too slow. `lsof +D ~/Library/Caches` took 10.2 s, and one full `lsof` filtered by path prefix took about 0.3 s.
- One `lsof` call per cleanup. A review found that a file opened while earlier steps ran was not caught, though the UI promised a check right before each folder. A full call took 0.16 s on the development Mac, so one call per step costs little.

## Limits

Reclaim accepts these blind spots:

- `lsof` without root sees only the user's own processes. Files that other users or root hold open are not caught.
- An app that has no file open right now but will write again, such as a running browser, is not caught.
- A pure-JavaScript server that closed every file is not caught.
- A file opened in the short gap between a step's check and its delete is not caught.
- Docker steps skip this check, because Docker's VM disk is always open ([ADR 0034](0034-remove-docker-objects-one-by-one.md)).
