# 0024. A worktree is safe to delete only when every check passes, and unknown is never safe

## Why

Risk says how much a worktree could lose. It does not say whether the worktree's work already landed. Users delete worktrees after their pull request merges, so Reclaim should say for each worktree whether that point has come, and why. The answer needs calls to GitHub or Azure DevOps that take seconds.

## Decision

A worktree is safe to delete only when its pull request merged, it has no uncommitted changes, it has no commits after the merge, nothing works in it, and it is not locked. Each check is safe, not safe or unknown, and the worst check decides the verdict. Anything Reclaim cannot check keeps the worktree, so unknown is never safe.

- A branch with no pull request is not safe. A pull request closed without a merge is not safe.
- Reclaim never runs `git fetch`. A pull request head that is not on this computer leaves the verdict unknown until the user fetches.
- A recent chat of the repo around the worktree leaves the in-use check unknown, because that chat may not have worked in it ([ADR 0022](0022-worktree-in-use-and-creator.md)).
- A prunable record is safe only when its folder is gone, because then nothing of it is left on disk. An orphan is always unknown, because git no longer knows what it holds.

The list never waits on the network. Verdicts are made after the list appears, and the UI fills them in when they arrive. Verdicts are not stored. A removal makes its own verdict again ([ADR 0027](0027-removal-policy-by-verdict.md)).

## Rejected

- A yes or no flag. The user needs the reasons, and "could not check" must differ from "not safe".
- Reusing risk. Risk says how much a worktree could lose, and the verdict says whether its work already landed. They answer different questions.
- Trusting the branch name alone. An old merged `fix` pull request could pass for a new `fix` worktree. The check that the checked-out commit is part of the pull request catches it.
- Counting ignored files, such as `.env`, as uncommitted changes. `git status` does not list them, so a worktree whose only own file is an ignored `.env` can be safe. The removal plan names those files instead ([ADR 0030](0030-warn-about-ignored-files.md)).
- Making verdicts during discovery. The list would wait on the network.
- Asking only when the user opens a worktree's details. The verdict column needs every worktree's answer.
- Keeping verdicts between scans. A delete must check again anyway, and a stored verdict would go stale.

## Limits

- Squash merges are not detected without a forge. Comparing patches, as Worktrunk does, could help repos on forges Reclaim cannot ask.
- A newer scan drops an older inspection's result but does not stop it. Every scan repeats every forge call.
