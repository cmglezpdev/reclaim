# 0047. Delete whole projects and repos, picked one by one in the table

## Why

Users keep old projects they no longer need, and those folders are often the biggest items in Projects. Reclaim cleaned only the junk inside them. Deleting a project by hand means leaving Reclaim, and nothing tells the user what work only that folder holds. A whole project is different from junk:

- It holds the user's own files, which no tool makes again.
- A repo can hold work that is on no remote: uncommitted changes, unpushed commits and stashes.
- A repo's git folder holds the commits of its linked worktrees. Deleting the repo breaks every worktree and loses those commits.
- A project folder can hold other repos or worktrees, each with work of its own.

## Decision

- Projects and repos offer a separate action to delete the whole folder. Worktrees do not. It is a different action from deleting junk, so the page can tell the two apart.
- The user picks a project with its own **Delete** checkbox. The row's select checkbox, **Select all** and the kind cards never take a whole project. Otherwise a user who meant to clean `node_modules` would delete their work.
- The step runs through the same safe path as every other folder ([ADR 0007](0007-safe-action-path.md)), at high risk.
- The folder skips the Trash, and the plan says so. Reclaim exists to free space now, and every other step skips the Trash too.
- The step's notes count the repo's uncommitted changes, unpushed commits and stashes. When git cannot answer, one note tells the user to check by hand. If a count changed since the review, the step is skipped.
- A repo that linked worktrees use is left out, even when a worktree's folder is gone but git still records it. The user removes the worktrees in Worktrees first, so each removal is reviewed ([ADR 0026](0026-remove-worktrees-with-git.md)). A folder that holds another repo, worktree or submodule is left out too.
- One plan may delete several projects, an exemption from the rule that a high-risk item is planned alone. Each project is picked by its own checkbox, and the review groups steps by project and shows each project's notes apart, so none can hide in a long list. Worktrees and every other high-risk item keep the rule.

## Rejected

- Move the folder to the Trash. Space in the Trash is not free until the user empties it, and the freed-space measurement would report 0 bytes for every such step.
- Select the project with the row's select checkbox, like junk. A user who meant to clean what is inside would delete their work.
- Reuse the junk delete action for projects. The page could not tell a whole project from junk, so the select checkboxes and **Clean** would offer it.
- A delete button in the item's details, one project per plan. Users delete several old projects at once, and opening each one's details was slow.
- Keep the one-at-a-time rule for projects. The grouped review already keeps each project in sight with its notes.
- A flat review list. Rows like `app/node_modules` from four projects read the same, and the notes sat in a banner apart from their rows.
- Let git remove the repo, or delete its linked worktrees with it. Git has no command that deletes a repo, and worktrees have their own facts and verdicts in Worktrees.

## Limits

- Nothing can bring a deleted project back.
- A repo whose git folder lives elsewhere keeps that git folder, so the notes overstate the loss.
- Ignored files such as `.env`, and tags on no remote, get no note. The always-on note covers them only as "your own files".
- A repo with a `.gitmodules` file always gets the "could not check" note.
- No frontend test checks that **Select all** and the kind cards never take a whole project.
