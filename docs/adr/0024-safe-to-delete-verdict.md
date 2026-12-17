# 0024. A worktree is safe to delete only when every check passes, and unknown is never safe

## Status

Accepted. Landed in PR #11 (CMG-132).

Updated by [ADR 0027](0027-removal-policy-by-verdict.md) in PR #13. The verdict is made again at plan and execute time, and decides each removal's risk and backup.

## Context

Risk (see [ADR 0021](0021-worktree-detection.md)) says how much a worktree could lose. It does not say whether its work already landed somewhere. Users delete worktrees after their pull request merges. Reclaim should say, for each worktree, whether that point has come, and show why.

The rule comes from the research on worktree cleanup. A worktree is safe to delete when:

- its pull request was merged,
- it has no uncommitted changes,
- it has no commits after the merge, and
- nothing works in it.

Anything Reclaim cannot check must keep the worktree.

## Decision

`Item.verdict` holds a `Verdict`: a list of `Check { safety, text }` and the worst safety among them. `Safety` is ordered `Safe < Unknown < NotSafe`, so one check that fails, or that Reclaim could not make, decides the verdict.

## How it works

- `Verdict` in `crates/core/src/item.rs` has private fields. The only way to build one is `Verdict::new(checks)`, which computes `safety` as the maximum of the checks, or `Unknown` with no checks. The two can never disagree.
- `verdict::inspect` in `crates/core/src/verdict.rs` builds the checks of each worktree:

| State    | Checks                                                                                            |
| -------- | ------------------------------------------------------------------------------------------------- |
| Linked   | The pull request check, then the merge check if it merged, then uncommitted changes, then in use. |
| Prunable | One `Safe` check: "Its folder is gone; only its repo's record of it is left".                     |
| Orphan   | One `Unknown` check: git no longer knows its folder, so Reclaim cannot check what it holds.       |

- The pull request check of a linked worktree:
  - `Safe` when it was merged.
  - `NotSafe` when it is open, was closed without merging, or does not exist. A branch with no pull request is not safe, as the rule requires.
  - `Unknown` when Reclaim could not ask. Causes include a detached HEAD, a remote on no known forge, a forge tool that is missing or signed out, and a failed call. The check's text says which, such as "Run gh auth login to check its pull request on GitHub".
- The merge check runs only for a merged pull request. Reclaim reads the checked-out commit with `git rev-parse --verify --quiet HEAD`. It is `Safe` when that commit equals the pull request's head commit, or when `git merge-base --is-ancestor <commit> <head>` says it comes before it. It is `NotSafe` when the worktree has commits outside the pull request. It is `Unknown` when the head commit is not on this computer, because Reclaim never runs `git fetch`.
- Uncommitted changes come from `Facts::changes`, and in use from `Facts::in_use` (see [ADR 0022](0022-worktree-in-use-and-creator.md)). Zero changes and `InUse::No` are `Safe`. Any change, a process, or a recent chat is `NotSafe`. Failure to tell is `Unknown`.
- `src/components/verdict.tsx` shows a badge (shadcn `Badge`) in a **Verdict** column and every check in the details sheet.

## Alternatives considered

- **A yes or no flag.** Rejected. The user needs the reasons, and "could not check" must differ from "not safe".
- **Reuse `Risk`.** Rejected. Risk is how much a worktree could lose, and the verdict is whether its work already landed. They answer different questions, so `Risk` stays as PR #10 set it.
- **Trust the branch name alone.** Rejected. An old merged `fix` pull request could pass for a new `fix` worktree. The ancestry check fails because the new commits are not in that pull request.
- **Detect squash merges without a forge,** by comparing patches, as the tool Worktrunk does. Not built. It could help repos on forges that Reclaim cannot ask.

## Consequences

- A worktree that is not both merged and clean is never safe. On the test Mac in PR #11, no worktree was safe, which was correct.
- A prunable worktree is safe, because nothing of it is left on disk.
- A worktree whose pull request head was never fetched stays unknown until the user fetches.
- Deleting comes with CMG-133, which must check again right before it deletes.
