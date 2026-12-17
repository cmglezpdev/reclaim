# 0028. Each step carries an identity, and running skips a step whose item changed since the user reviewed it

## Status

Accepted. Landed in PR #13 (CMG-133). PR #15 gives Docker objects an identity too, and asks Docker again right before each Docker step (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).

## Context

`execute` plans again from ids, so its checks always run on what is on disk now (see [ADR 0007](0007-safe-action-path.md)). It never checked that the item is still the one the user reviewed. ADR 0007 left that gap open and flagged it for worktree deletion. For a cache it is harmless. A worktree can get new commits or switch branches between review and run, and the run would then remove work the user never saw. What the plan told the user can change too: a new ignored `.env` appears, or the backup has a new reason.

## Decision

Each `PlanStep` has an `identity: Option<String>` that says what the item was when the plan was made, and `notes: Vec<String>` that say what the user should know before it runs. The page sends back each step it ran as `Approved { id, identity, notes }`. `execute` skips a step whose fresh identity or notes differ from the approved ones. For a worktree it reads the identity once more right before the step runs.

## How it works

- The identity of a linked worktree comes from `removal::identity`:
  - `git rev-parse --verify --quiet HEAD` gives the commit.
  - `git::head` gives the branch, with `git symbolic-ref --quiet --short HEAD`.
  - The result is `branch <name> at <commit>`, or `no branch, at <commit>` for a detached HEAD. When git cannot tell, the worktree is left out of the plan.
- Other items have no identity, except Docker objects since PR #15. Prunable worktrees and orphans have none.
- `execute(registry, approved: &[Approved])` in `crates/core/src/action.rs` plans again from the ids. For each step it finds the approved step with the same id, and `recheck` compares in this order:
  1. The approved identity (`seen`) with the fresh `step.identity`. A mismatch skips the step with "It changed since you reviewed the plan. Then: <seen>. Now: <now>. Review it again."
  2. The approved notes with the fresh `step.notes`, word for word. A mismatch skips the step with "What Reclaim found about it changed since you reviewed the plan, such as the files git ignores in it. Review it again."
  3. The rest of the step's re-checks. A Docker step asks Docker again right before it runs. A folder step gets the folder and open-file checks of ADR 0007.
- For a `RemoveWorktree` step, `recheck` runs `removal::identity` again after the folder and open-file checks, and skips the step if the answer differs.
- The `execute_plan` command in `src-tauri/src/lib.rs` takes `steps: Vec<Approved>`. `src/components/plan-dialog.tsx` sends `plan.steps.map(({ id, identity, notes }) => ({ id, identity, notes }))`.
- `impl From<ItemId> for Approved` gives an approval with no identity and no notes, so tests can call `execute(&registry, &[id.into()])`. Implementing `From` for a type gives `into()` on the other type for free, and the compiler picks the conversion from the type it expects.

## Alternatives considered

- **Keep the last plan inside the `Registry` and compare against it.** Rejected. It adds hidden state that every command must keep in step. The token is plain data from the page, and the page cannot use it to make a run less safe. A wrong or missing identity only skips the step.
- **Compare inodes at execute time.** Not done in ADR 0007, and it would not catch this case. A new commit changes no folder inode.
- **Compare only the identity.** Replaced in PR #13. A new ignored `.env`, or a new reason for the backup, changes what the user would lose without a new commit. The notes say it, so they are compared too.

## Consequences

- A commit made after review skips the worktree (`skips_a_worktree_whose_commit_changed_after_the_review`). A new ignored file skips it too (`skips_a_worktree_whose_ignored_files_changed_after_the_review`).
- A step with no identity on both sides passes the comparison. Its other re-checks still run.
- Comparing notes word for word can skip a step with nothing new in it, such as when `gh` fails with a different error the second time. It fails closed: the user plans again.
- A window of milliseconds stays after the last read, because every worktree removal runs `git worktree remove --force` (see [ADR 0026](0026-remove-worktrees-with-git.md)). With a backup, a file changed between the backup and the removal is lost. Without one, a change made after the last count of changes is lost.
