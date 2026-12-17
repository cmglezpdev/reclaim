# 0028. Each step carries an identity, and running skips a step whose item changed since the user reviewed it

## Status

Accepted. Landed in PR #13 (CMG-133). PR #15 gives Docker objects an identity too (see [ADR 0034](0034-remove-docker-objects-one-by-one.md)).

## Context

`execute` plans again from ids, so its checks always run on what is on disk now (see [ADR 0007](0007-safe-action-path.md)). It never checked that the item is still the one the user reviewed. ADR 0007 left that gap open and flagged it for worktree deletion. For a cache it is harmless. A worktree can get new commits or switch branches between review and run, and the run would then remove work the user never saw.

## Decision

Each `PlanStep` has an `identity: Option<String>` that says what the item was when the plan was made. The page sends back each step it ran as `Approved { id, identity }`. `execute` skips a step whose fresh identity differs from the approved one. For a worktree it reads the identity once more right before the step runs.

## How it works

- The identity of a linked worktree comes from `removal::identity`:
  - `git rev-parse --verify --quiet HEAD` gives the commit.
  - `git::head` gives the branch, with `git symbolic-ref --quiet --short HEAD`.
  - The result is `branch <name> at <commit>`, or `no branch, at <commit>` for a detached HEAD. When git cannot tell, the worktree is left out of the plan.
- Other items have no identity, except Docker objects since PR #15. Prunable worktrees and orphans have none.
- `execute(registry, approved: &[Approved])` in `crates/core/src/action.rs` plans again from the ids. For each step it finds the approved identity (`seen`), and `recheck` compares it with `step.identity` first. A mismatch skips the step with "It changed since you reviewed the plan. Then: <seen>. Now: <now>. Review it again."
- For a `RemoveWorktree` step, `recheck` runs `removal::identity` again after the folder and open-file checks, and skips the step if the answer differs.
- The `execute_plan` command in `src-tauri/src/lib.rs` takes `steps: Vec<Approved>`. `src/components/plan-dialog.tsx` sends `plan.steps.map(({ id, identity }) => ({ id, identity }))`.
- `impl From<ItemId> for Approved` gives an approval with no identity, so tests can call `execute(&registry, &[id.into()])`.

## Alternatives considered

- **Keep the last plan inside the `Registry` and compare against it.** Rejected. It adds hidden state that every command must keep in step. The token is plain data from the page, and the page cannot use it to make a run less safe. A wrong or missing identity only skips the step.
- **Compare inodes at execute time.** Not done in ADR 0007, and it would not catch this case. A new commit changes no folder inode.

## Consequences

- A commit made after review skips the worktree. A test covers it.
- A step with no identity on both sides passes the comparison. Its other re-checks still run.
- A small window stays after the last read. A step that makes a backup forces the removal, so a file changed between the backup and `git worktree remove --force` is lost. A step without a backup does not force it, so git refuses a worktree that has changes by then.
