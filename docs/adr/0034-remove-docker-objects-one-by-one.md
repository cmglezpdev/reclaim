# 0034. Remove each Docker object with its own `docker ... rm` command, never with `-f` or a bulk prune

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

Docker has bulk commands, such as `docker system prune` and `docker image prune -a`, and a `-f` flag that removes what is still in use. Either can remove objects the user never reviewed. Volumes often hold databases, and removing one loses its data for good. Docker objects also need the safe path of [ADR 0007](0007-safe-action-path.md): plan by ids, re-check, run, measure, record.

## Decision

Each Docker object goes through `plan` and `execute` as `StepAction::Docker { command, executable }`, which runs one `docker` command for that object alone. No `rm` command uses `-f`, so Docker itself refuses to remove what a container still uses. The build cache prune has `--force` only to skip its confirmation prompt, because the command runs with no input.

| Object      | Command                                                     | Risk                          |
| ----------- | ----------------------------------------------------------- | ----------------------------- |
| Image       | `docker image rm <repository:tag>`, or `<id>` when untagged | `Medium`, `Low` when untagged |
| Container   | `docker container rm <id>`                                  | `Medium`                      |
| Volume      | `docker volume rm <name>`                                   | `High`                        |
| Build cache | `docker builder prune --all --force`                        | `Low`                         |

## How it works

Listing:

- An object that Docker would refuse to remove is listed with no action, and its first fact says why. An image or volume that any container uses, stopped ones included, gets "A container uses it, even if it is stopped. Remove the container first." A container whose state is not `exited`, `created` or `dead` gets "It is running. Stop it first."
- The others get `ActionKind::Docker`, which has no fields. `cleaning` in `crates/core/src/action.rs` cannot turn it into a step on its own.

Planning:

- `Registry::removals` adds `Docker::cleanings` to the worktree removals (see [ADR 0026](0026-remove-worktrees-with-git.md)). For the items with `ActionKind::Docker`, it asks Docker again with `docker context inspect` and `docker system df --verbose --format json` (see [ADR 0033](0033-docker-engine-and-listing.md)). An object Docker no longer has is left out with "Docker no longer has it." A new blocker leaves it out with its reason. When Docker does not answer, every Docker item is left out with "Docker does not answer, so Reclaim cannot check it."
- Each step gets an identity (see [ADR 0028](0028-identity-token.md)): `image <short id>` for an image, the state for a container, such as `exited`, and `<size> of data` for a volume. A tag moved to another image, a started container, or a volume that grew skips the step.
- The step's size is Docker's size (`Cleaning.size`). The plan does not walk the VM disk.
- A volume is `High`, so the bulk rule of ADR 0007 plans it alone. Its notes say "Volumes often hold databases. Removing it deletes its data for good." and, with a Compose label, "It belongs to the Compose project <name>."
- The rule that leaves out an item inside another planned item ignores Docker steps. Every Docker object shares the VM disk's path.

Running:

- `recheck` compares identities and then returns. It skips the folder re-checks and the `lsof` check (see [ADR 0008](0008-in-use-check-with-lsof.md)), because the VM disk is always open while the engine runs. Docker checks for itself whether a container uses the object.
- The command runs with the user's environment and a 10 min limit, like a tool's clean command (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).
- Free space is read on the home folder's volume, which holds the VM disk, before and after the step (see [ADR 0009](0009-freed-space-with-statvfs.md)). "Estimated" is Docker's size. "Freed" stays the growth in the Mac's free space.
- Every object has the fact "Docker frees it inside its VM disk. Your Mac gets the space back only when that disk shrinks, which can take a few minutes". The plan dialog adds "Docker refuses to remove what a container still uses." The done dialog says that the Mac may get the space back only after a few minutes.

## Alternatives considered

- **`docker system prune` or `docker image prune -a`.** Rejected. They remove objects by rule, not the ones the user reviewed.
- **`-f` on `rm`.** Rejected. It would remove an image a stopped container uses, or a running container.
- **Folder re-checks and `lsof` for Docker steps.** Not possible. The VM disk is always open, so every step would be skipped.
- **Report Docker's size as freed.** Rejected for the same reason as in ADR 0009. Only the disk's free space says what the Mac got back.

## Consequences

- "Freed" can be 0 B right after a Docker step, while the VM disk has not shrunk yet.
- The build cache prune removes every record that no build uses, all at once. It is one item, so the user reviews it as one.
- A dry plan on the test Mac planned `docker image rm mcr.microsoft.com/dotnet/sdk:9.0`, 1.289 GB, identity `image 1dfdb27e9c2c`. It left out `mcr.microsoft.com/mssql/server:2025-latest`, because a container used it.
- PR #15 ran execution only against a fake `docker` in tests. Nothing was removed on the test Mac.
