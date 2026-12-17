# 0025. Inspect worktrees in the background, after the list appears

## Status

Accepted. Landed in PR #11 (CMG-132).

Updated by [ADR 0027](0027-removal-policy-by-verdict.md) in PR #13. `Registry::removals` makes the verdict again for the planned worktrees only, right before a cleanup.

## Context

A verdict needs network calls to GitHub or Azure DevOps (see [ADR 0024](0024-safe-to-delete-verdict.md)). They take seconds. Discovery already takes about two seconds, and the user should not wait for both before seeing anything. The detectors stay cheap because the expensive facts come later.

## Decision

A separate command, `inspect_items`, computes verdicts after `list_items` returns. The UI starts it without waiting, measures sizes at the same time, and replaces items by id when the verdicts arrive.

## How it works

- `Registry::inspect` calls `Discovery::inspect`, which returns at once when the last search found no worktree. Otherwise it lists working folders again, builds the worktree facts, and calls `verdict::inspect` on the items of the last search. It returns only the worktrees, each with its verdict.
- `verdict::inspect` builds a rayon pool of its own with 8 threads (`ASKS_AT_ONCE`) through `rayon::ThreadPoolBuilder`, and runs the whole inspection there with `install`, git work included. Waits on git and the network never block the global pool, which jwalk uses to measure sizes.
- On that pool it asks git about every worktree in parallel (`par_iter`). Each linked worktree gets one question to its forge: the pull request of its `(forge, repo, branch)`. The questions are sorted and deduplicated, so the same branch is asked once.
- `answer` checks the availability of each forge in use once, then asks the questions.
- `inspect_items` in `src-tauri/src/lib.rs` is an async Tauri command, so it runs off the main thread.
- In `src/hooks/use-scan.ts`, `rescan` awaits `commands.listItems()`, starts `commands.inspectItems()` without awaiting it, then starts `commands.measureItems(channel)`. When the verdicts arrive, the reducer replaces items by id. A counter in a ref (`latestScan`) drops the result when a newer scan has started. A failed `inspectItems` leaves the items without verdicts.
- Verdicts are not stored in the `Registry`. Each **Rescan** asks again.

## Alternatives considered

- **Compute verdicts during discovery.** Rejected. The list would wait on the network.
- **Ask only when the user opens a worktree's details.** Not chosen. The **Verdict** column needs every worktree's answer.
- **Keep verdicts in the `Registry` between scans.** Not done. A delete must check again anyway, and a stored verdict would go stale.

## Consequences

- The **Verdict** column fills in a few seconds after the list shows. On the test Mac, the first version of PR #11 inspected 12 worktrees in 2.4 to 3.3 s. Local git work took 0.15 s, and the rest waited on `gh` and `az`. The final PR #11 inspected 23 worktrees in 4.6 s, network included.
- `inspect` runs `git status` again for each worktree. `Discovery::removals` reuses `verdict::inspect` for the planned worktrees right before a cleanup (see [ADR 0027](0027-removal-policy-by-verdict.md)).
- A rescan drops the older inspection's result, but does not stop it. It runs to the end in the background.
- Each scan repeats every forge call. A cache with an expiry time could cut that later.
