# 0035. Start a stopped engine only when the user clicks Start, through a command of its own

## Why

When the Docker engine is stopped, `docker` cannot say what the engine holds, so Reclaim lists only its VM disk ([ADR 0033](0033-docker-engine-and-listing.md)). The user may want to see the objects inside. Starting an engine boots a VM, uses memory, and can take a minute. The user stopped it on purpose. Starting is also not a cleanup, because it frees nothing and deletes nothing.

## Decision

A scan never starts an engine. A stopped engine offers **Start**, and only a click runs the start command. Start is its own command, outside plans and outside the history. It returns only when Docker answers and when a search that was already running has ended. Reclaim never stops an engine.

## Rejected

- Start the engine during the scan. A scan must not boot a VM the user stopped.
- A plan step that starts the engine. Plans clean and record. A start frees nothing, so it would write a history line about nothing.
- Return as soon as the start command exits. `open -a Docker` returns at once, and the engine answers seconds later. The rescan that follows would still find it stopped.
- Rescan right after Docker answers, without waiting for a running search. A new search joins one that is already running, so the rescan would keep that search's Docker list, made while the engine was stopped.

## Limits

- Reclaim kills the start command's process group when the command exits. OrbStack runs in a group of its own with parent process 1, so that kill does not stop the engine.
- The wait for a running search and the time limit on Docker's answer have no test.
