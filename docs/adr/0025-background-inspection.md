# 0025. Inspect worktrees in the background, after the list appears

## Status

Accepted. Landed in PR #11 (CMG-132).

Updated by [ADR 0027](0027-removal-policy-by-verdict.md) in PR #13. `Registry::removals` makes the verdict again for the planned worktrees only, right before a cleanup.

## Context

A verdict needs network calls to GitHub or Azure DevOps (see [ADR 0024](0024-safe-to-delete-verdict.md)). They take seconds. Discovery already takes about two seconds, and the user should not wait for both before seeing anything. The detectors stay cheap because the expensive facts come later.

## Decision

A separate command, `inspect_items`, computes verdicts after `list_items` returns. The UI starts it without waiting, measures sizes at the same time, and replaces items by id when the verdicts arrive.

## How it works

- `Registry::inspect` calls `Discovery::inspect`, which lists working folders again, builds the worktree facts, and calls `verdict::inspect` on the items of the last search. It returns only the worktrees, each with its verdict.
- `verdict::inspect` asks git about every worktree in parallel (`par_iter`). Each linked worktree gets one question to its forge: the pull request of its `(forge, repo, branch)`. The questions are sorted and deduplicated, so the same branch is asked once.
- `answer` checks each forge's availability once, then asks the questions on a rayon pool of its own with 8 threads (`ASKS_AT_ONCE`), built with `rayon::ThreadPoolBuilder`. Network waits never block the global pool, which jwalk uses to measure sizes.
- In `src/hooks/use-scan.ts`, `rescan` awaits `commands.listItems()`, starts `commands.inspectItems()` without awaiting it, then starts `commands.measureItems(channel)`. When the verdicts arrive, the reducer replaces items by id. A counter in a ref drops the result when a newer scan has started.
- Verdicts are not stored in the `Registry`. Each **Rescan** asks again.

## Alternatives considered

- **Compute verdicts during discovery.** Rejected. The list would wait on the network.
- **Ask only when the user opens a worktree's details.** Not chosen. The **Verdict** column needs every worktree's answer.
- **Keep verdicts in the `Registry` between scans.** Not done. A delete must check again anyway, and a stored verdict would go stale.

## Consequences

- The **Verdict** column fills in a few seconds after the list shows. On the test Mac in PR #11, `inspect` took 2.4 to 3.3 s. Local git work took 0.15 s, and the rest waited on `gh` and `az`.
- `inspect` runs `git status` again for each worktree. The same fresh check can serve CMG-133 right before a delete.
- Each scan repeats every forge call. A cache with an expiry time could cut that later.
