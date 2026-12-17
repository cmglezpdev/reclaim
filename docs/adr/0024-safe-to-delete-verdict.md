# 0024. A worktree is safe to delete only when every check passes, and unknown is never safe

## Status

Accepted. Landed in PR #11 (CMG-132).

Updated by [ADR 0027](0027-removal-policy-by-verdict.md) in PR #13. The verdict is made again at plan and execute time, and decides each removal's risk and backup.

## Context

Risk (see [ADR 0021](0021-worktree-detection.md)) says how much a worktree could lose. It does not say whether its work already landed somewhere. Users delete worktrees after their pull request merges. Reclaim should say, for each worktree, whether that point has come, and show why.

The rule comes from the research on worktree cleanup. A worktree is safe to delete when:

- its pull request was merged,
- it has no uncommitted changes,
- it has no commits after the merge,
- nothing works in it, and
- it is not locked.

Anything Reclaim cannot check must keep the worktree.

## Decision

`Item.verdict` holds a `Verdict`: a list of `Check { safety, text }` and the worst safety among them. `Safety` is ordered `Safe < Unknown < NotSafe`, so one check that fails, or that Reclaim could not make, decides the verdict. `#[derive(PartialOrd, Ord)]` on an enum orders its variants as they are written, which is what gives that order.

## How it works

- `Verdict` in `crates/core/src/item.rs` has private fields, read through `safety()` and `checks()`. The only way to build one is `Verdict::new(checks)`, which computes `safety` as the maximum of the checks, or `Unknown` with no checks. The two can never disagree. Rust privacy works per module, so code outside `item.rs` cannot fill the fields by hand.
- `verdict::inspect` in `crates/core/src/verdict.rs` builds the checks of each worktree:

| State    | Checks                                                                                                                                                                                  |
| -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Linked   | The pull request check, then the merge check if it merged, then uncommitted changes, then in use, then a lock check if it is locked.                                                    |
| Prunable | One `Safe` check when the folder is gone: "Its folder is gone; only its repo's record of it is left". One `Unknown` check when the folder may still hold files, from `prunable_folder`. |
| Orphan   | One `Unknown` check: git no longer knows its folder, so Reclaim cannot check what it holds.                                                                                             |

- The pull request check of a linked worktree:
  - `Safe` when it was merged.
  - `NotSafe` when it is open, was closed without merging, or does not exist. A branch with no pull request is not safe, as the rule requires.
  - `Unknown` when Reclaim could not ask. Causes include a detached HEAD, a remote on no known forge, a forge tool that is missing or signed out, and a failed call. The check's text says which, such as "Run gh auth login to check its pull request on GitHub". Which branch and which forge Reclaim asks is in [ADR 0023](0023-forge-trait-and-remote-urls.md).
- The merge check runs only for a merged pull request. Reclaim reads the checked-out commit with `git rev-parse --verify --quiet HEAD`.
  - It is `Safe` when that commit equals the pull request's head commit, or when `git merge-base --is-ancestor <commit> <head>` says it comes before it.
  - It is `NotSafe` when the worktree has commits outside the pull request.
  - It is `Unknown`, and says why, in three cases. The forge does not say which commit the pull request ended at. Git cannot tell which commit is checked out. Or `git merge-base` fails: `git rev-parse --verify --quiet <head>^{commit}` then tells whether the head commit is not on this computer, since Reclaim never runs `git fetch`, or git could not compare.
- `checks` takes the merge check as a closure, `contained: impl FnOnce(&PullRequest) -> Result<bool, &'static str>`, and calls it only for a merged pull request. Git runs only when the answer matters, and tests pass `|_| Ok(true)` with no git at all. `impl FnOnce` is a callback that may be called at most once.
- Uncommitted changes come from `Facts::changes`, and in use from `Facts::in_use` (see [ADR 0022](0022-worktree-in-use-and-creator.md)).
  - Zero changes and `InUse::No` are `Safe`.
  - Any change, `InUse::Process` and `InUse::Chat` are `NotSafe`.
  - `InUse::RepoChat`, a recent chat of the repo around the worktree, is `Unknown`, because that chat may not have worked in it.
  - Failure to tell is `Unknown`.
- A worktree locked with `git worktree lock` has a `locked` file in its record. The lock check is `NotSafe` and quotes the reason the file holds: "It is locked: <reason>", or "It is locked with git worktree lock" with no reason.
- `src/components/verdict.tsx` shows a badge (shadcn `Badge`) in a **Verdict** column, and the details sheet shows the badge and every check.

## Alternatives considered

- **A yes or no flag.** Rejected. The user needs the reasons, and "could not check" must differ from "not safe".
- **Reuse `Risk`.** Rejected. Risk is how much a worktree could lose, and the verdict is whether its work already landed. They answer different questions, so `Risk` stays as PR #10 set it.
- **Trust the branch name alone.** Rejected. An old merged `fix` pull request could pass for a new `fix` worktree. The ancestry check fails because the new commits are not in that pull request.
- **Detect squash merges without a forge,** by comparing patches, as the tool Worktrunk does. Not built. It could help repos on forges that Reclaim cannot ask.
- **Count a prunable record as always safe.** Replaced in PR #11. A folder Reclaim could not read counted as gone, so the verdict said `Safe`. Only a folder that is not found, or a path that runs through a file, counts as gone now.
- **Count ignored files, such as `.env`, as uncommitted changes.** Declined in every review round of PR #11. `git status` does not list them, so a worktree whose only own file is an ignored `.env` can be `Safe`. The removal plan names those files before anything is deleted (see [ADR 0030](0030-warn-about-ignored-files.md)).

## Consequences

- A worktree that is not both merged and clean is never safe. On the test Mac in the final PR #11, 1 of 23 worktrees was safe: its pull request merged, it was clean, and nothing worked in it. Ten more had merged pull requests with no later commits, but were unknown because a Claude Code chat had worked in their repo in the last 12 hours.
- A prunable worktree is safe only when its folder is gone, because then nothing of it is left on disk.
- A worktree whose pull request head was never fetched stays unknown until the user fetches.
- A locked worktree whose folder is gone loses its lock reason. Its verdict is already unknown, because git cannot tell its branch.
- [ADR 0027](0027-removal-policy-by-verdict.md) makes the verdict again right before a removal, and maps it to a step.
