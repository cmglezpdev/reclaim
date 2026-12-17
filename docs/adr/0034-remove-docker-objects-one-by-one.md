# 0034. Remove each Docker object with its own `docker ... rm` command, never with `-f` or a bulk prune

## Status

Accepted. Landed in PR #15 (CMG-134).

## Context

Docker has bulk commands, such as `docker system prune` and `docker image prune -a`, and a `-f` flag that removes what is still in use. Either can remove objects the user never reviewed. Volumes often hold databases, and removing one loses its data for good. Docker objects also need the safe path of [ADR 0007](0007-safe-action-path.md): plan by ids, re-check, run, measure, record.

A Docker step has its own ways to go wrong between the review and the run. The `docker` context can switch to another engine. A container can start, write and stop again. A volume can be removed and made again under the same name. An image can have several tags, and `docker image rm <tag>` then removes only that tag.

## Decision

Each Docker object goes through `plan` and `execute` as `StepAction::Docker { command, executable }`, which runs one `docker` command for that object alone. Every command names the reviewed engine with `--host`. No `rm` command uses `-f`, so Docker itself refuses to remove what a container still uses. The build cache prune has `--force` only to skip its confirmation prompt, because the command runs with no input. Right before each step, Reclaim asks Docker again and skips the step when the object is no longer what the user reviewed.

| Object      | Command after `docker --host <host>`                                        | Risk                                        |
| ----------- | --------------------------------------------------------------------------- | ------------------------------------------- |
| Image       | `image rm <id>`, or `image rm <tag> <tag> ...` when it has two or more tags | `Medium`, `Low` when no repository names it |
| Container   | `container rm <id>`                                                         | `Medium`                                    |
| Volume      | `volume rm <name>`                                                          | `High`                                      |
| Build cache | `builder prune --all --force`                                               | `Low`                                       |

## How it works

Listing:

- An object that Docker would refuse to remove gets `ActionKind::Unavailable { reason }` instead of `ActionKind::Docker`. An image or volume that any container uses, stopped ones included, gets "A container uses it, even if it is stopped. Remove the container first." One whose container count Docker did not print as a number gets "Docker did not say whether a container uses it." A container whose state is not `exited`, `created` or `dead` gets "It is running. Stop it first."
- The details sheet shows the reason under "Reclaim cannot clean this". `cleanable` in `src/lib/items.ts` still counts the object, so the user can select it, and a plan says why it leaves it out. A plan asks Docker again, so a container that stopped since the search is planned without a rescan.
- The others get `ActionKind::Docker`, which has no fields. `cleaning` in `crates/core/src/action.rs` cannot turn it into a step on its own.

Planning:

- `Registry::removals` adds `Docker::cleanings` to the worktree removals (see [ADR 0026](0026-remove-worktrees-with-git.md)). For every Docker object among the items, blocked ones too, `objects_now` asks Docker again with `docker context inspect`, `system df` and `image ls` (see [ADR 0033](0033-docker-engine-and-listing.md)). It matches each item by id and by path, which is its engine's VM disk.
- It leaves an item out when Docker no longer has it ("Docker no longer has it."), when a blocker is new, or when Docker does not answer ("Docker does not answer, so Reclaim cannot check it." and Docker's error).
- `Object::cleaning` builds the command with `on_host`, so it holds `--host` and the socket of the engine that answered.
- `remove_image` picks the words. `docker image rm <tag>` only untags an image that has other tags, so an image with two or more tags is removed by every tag at once. An image with one tag or none is removed by its id.
- Each step gets an identity (see [ADR 0028](0028-identity-token.md)). It starts with the engine's name, then the object's own part:

| Object    | Identity                                                               |
| --------- | ---------------------------------------------------------------------- |
| Image     | `OrbStack, image <short id> tagged <tags>`                             |
| Container | `OrbStack, exited with 155MB written`, its state and the size it wrote |
| Volume    | `OrbStack, 68.03MB of data, made <CreatedAt>`                          |

- For a volume, `cleaning` runs `docker --host <host> volume inspect --format {{.CreatedAt}} <name>`, only for the volumes in the plan. A volume made again under the same name has another `CreatedAt`. When Docker does not answer, the volume is left out with "Docker did not say when it made it."
- The step's size is Docker's size (`Cleaning.size`). The plan does not walk the VM disk.
- A volume is `High`, so the bulk rule of ADR 0007 plans it alone. Its notes say "Volumes often hold databases. Removing it deletes its data for good." and, with a Compose label, "It belongs to the Compose project <name>."
- Every Docker object has the VM disk's path. Two rules about nested paths must not treat them as nested in each other. A Docker step never deletes a folder, so it never leaves out an item inside its path. The plan total counts a step once, in the outer step, and a Docker step never counts as the outer step. Before this, a plan of three Docker items totaled 0 B.

Running:

- `recheck` compares the identity and the notes with the approved step. For a Docker step it then calls `docker_changed` and returns. `docker_changed` runs `Registry::removals` for that one item, which asks Docker again. The step is skipped when Docker no longer has the object, when a blocker is new, when the identity changed, or when the notes or the command changed. An earlier step, such as a long build cache prune, gives a container time to run and write again.
- `recheck` skips the folder re-checks and the `lsof` check (see [ADR 0008](0008-in-use-check-with-lsof.md)), because the VM disk is always open while the engine runs. Docker checks for itself whether a container uses the object.
- The command runs with the user's environment and a 10 min limit, like a tool's clean command (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).
- Free space is read on the home folder's volume, which holds the VM disk, before and after the step (see [ADR 0009](0009-freed-space-with-statvfs.md)). "Estimated" is Docker's size. "Freed" stays the growth in the Mac's free space.
- Every object has the fact "Docker frees it inside its VM disk. Your Mac gets the space back only when that disk shrinks, which can take a few minutes". The plan dialog adds "Docker refuses to remove what a container still uses." The done dialog says that the Mac may get the space back only after a few minutes.

## Alternatives considered

- **`docker system prune` or `docker image prune -a`.** Rejected. They remove objects by rule, not the ones the user reviewed.
- **`-f` on `rm`.** Rejected. It would remove an image a stopped container uses, or a running container.
- **`docker image rm repository:tag` for every image.** Rejected. When the image has other tags, Docker only removes that tag, and the image's bytes stay.
- **Trust the plan's answer from Docker until the end of the run.** Rejected after the Copilot review of PR #15. A container can run, write and stop during an earlier step, and Docker would then remove it.
- **Put the engine in the item id.** Not chosen. The Copilot review asked for it, so that same-named volumes on two engines differ. The identity holds the engine's name instead, and the item is matched by its VM disk path, so the ids stay stable.
- **Folder re-checks and `lsof` for Docker steps.** Not possible. The VM disk is always open, so every step would be skipped.
- **Report Docker's size as freed.** Rejected for the same reason as in ADR 0009. Only the disk's free space says what the Mac got back.
- **Leave blocked objects out of the selection.** Rejected, and the Copilot review that asked for it was declined. `main` already made items with an `Unavailable` action selectable in PR #9, so a plan can say why it leaves them out. Changing that would change every section.

## Consequences

- "Freed" can be 0 B right after a Docker step, while the VM disk has not shrunk yet.
- The build cache prune removes every record that no build uses, all at once. It is one item, so the user reviews it as one. Its identity is only the engine's name, so a cache that grew since the review is still pruned. It is `Low` risk, and builds make it again.
- An image with one tag and a digest in another repository cannot be removed by id. `docker image rm <id>` fails, and the step reports the failure. Removing it by its tag would only untag it.
- A container can start to use an image in the milliseconds between the re-check and `docker image rm <tag> <tag>`. The image then stays, with fewer tags.
- In the last review round of PR #15, a dry plan of each of the 56 Docker items on the test Mac kept the running container and the 3 images and 3 volumes that containers use, each with Docker's reason. It planned the build cache at 27.5 GB.
- PR #15 ran execution only against a fake `docker` in tests. Nothing was removed on the test Mac.
