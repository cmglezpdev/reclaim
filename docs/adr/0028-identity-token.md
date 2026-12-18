# 0028. Each step carries an identity, and running skips a step whose item changed since the user reviewed it

## Why

Running a plan plans again from ids, so its checks see the disk as it is now ([ADR 0007](0007-safe-action-path.md)). That alone does not prove the item is still the one the user reviewed. A worktree can get new commits or switch branches between review and run, and the run would remove work the user never saw. What the plan told the user can change too. A new ignored `.env` appears, or the backup has a new reason.

## Decision

Each step carries an identity, which says what the item was when the plan was made. It also carries notes, which say what the user should know before it runs. The page sends back the identity and the notes it showed for each step, and running skips a step whose fresh identity or notes differ. A worktree's identity is its branch and commit, and Reclaim reads it once more right before the removal. Docker objects have an identity too ([ADR 0034](0034-remove-docker-objects-one-by-one.md)).

The identity is plain data from the page, and the page cannot use it to make a run less safe. A wrong or missing identity only skips the step.

## Rejected

- Keeping the last plan inside the core and comparing against it. That hidden state would have to stay in step across every command.
- Comparing folder inodes. A new commit changes no folder inode.
- Comparing only the identity. A new ignored `.env`, or a new reason for the backup, changes what the user would lose without a new commit.

## Limits

- Notes are compared word for word, so a step with nothing new in it can be skipped, such as when `gh` fails with a different error the second time. The run fails closed, and the user plans again.
- A window of milliseconds stays after the last read, because every worktree removal runs `git worktree remove --force`. With a backup, a file changed between the backup and the removal is lost. Without one, a change made after the last count of changes is lost.
