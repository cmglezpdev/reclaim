# 0034. Remove each Docker object with its own `docker ... rm` command, never with `-f` or a bulk prune

## Why

Docker has bulk commands, such as `docker system prune` and `docker image prune -a`, and a `-f` flag that removes what is still in use. Either can remove objects the user never reviewed. Volumes often hold databases, and removing one loses its data for good. Between the review and the run, a container can start, write and stop, and a volume can be removed and made again under the same name.

## Decision

- Each object the user reviewed is removed with its own `docker ... rm` command, and only that object.
- No `rm` uses `-f`, so Docker itself refuses to remove what a container still uses. The build cache prune has `--force` only to skip its prompt, because it runs with no input.
- An image with two or more tags is removed by all its tags at once.
- Volumes are `High` risk. One plan can remove several, and the review shows each one's notes in the open ([ADR 0007](0007-safe-action-path.md)).
- Docker is listed once per search, beside the home search. Lookups by id use that list, or the one restored from the last scan ([ADR 0044](0044-show-the-last-scan-on-launch.md)), and never ask Docker. The sizes of each object come from `docker system df --verbose`, which took about 2 s because Docker adds up every volume.
- A plan never trusts that list. Planning asks Docker again, and so does each step right before it runs. A step is skipped when its object changed. A volume's identity includes when it was made, so a volume made again under the same name is skipped.
- A Docker step gets no folder re-checks and no `lsof` check, because the VM disk is always open while the engine runs. Docker checks for itself whether a container uses the object.
- "Freed" is the growth in the Mac's free space, not Docker's size ([ADR 0009](0009-freed-space-with-statvfs.md)).
- Objects Docker would refuse to remove stay selectable, so the plan says why it leaves them out.

## Rejected

- `docker system prune` or `docker image prune -a`. They remove by rule, not the objects the user reviewed.
- `-f` on `rm`. It would remove an image a stopped container uses, or a running container.
- `docker image rm repository:tag` for every image. When the image has other tags, Docker only removes that tag, and the bytes stay.
- Listing Docker on every lookup, as Reclaim lists caches. Each lookup would pay the 2 s of the verbose `docker system df`.
- `docker system df` without `--verbose`. It gives totals per type, and Reclaim lists each object.
- Fast calls per type, such as `docker ps -a -s`. One verbose call gives sizes, usage, state and labels for all four types.
- Trusting the plan's answer from Docker until the end of the run. A container can run, write and stop during an earlier step.
- Putting the engine in the item id. The identity holds the engine's name, and items match by VM disk path, so ids stay stable.
- Leaving blocked objects out of the selection. Items Reclaim cannot clean now are selectable in every section, so a plan says why it leaves them out.

## Limits

- "Freed" can read 0 B right after a Docker step, until the VM disk shrinks.
- The build cache's identity is only the engine's name, so a cache that grew since the review is still pruned. It is `Low` risk, and builds make it again.
- An image with one tag and a digest in another repository cannot be removed by id. The step reports Docker's failure, because removing it by its tag would only untag it.
- A container can start to use an image in the milliseconds between the re-check and `docker image rm`. The image then stays, with fewer tags.
- Listing waits for Docker, so a hung engine holds up every section for up to 60 s plus the limits of the quick calls. The fix would list Docker through its own command, as verdicts are.
