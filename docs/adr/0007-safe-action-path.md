# 0007. One safe path for every cleanup: plan by ids, re-check, delete, measure, record

## Why

A cleanup can lose the user's data for good. Between the moment the user reviews a list and the moment they press **Clean**, a folder can vanish, become a link, or start being used. The UI can hold a stale or wrong list, and so can the home search that Reclaim remembers. If each kind of item had its own deletion code, each would have its own gaps.

## Decision

Every action that deletes or cleans goes through one plan step and one execute step. The plan says what would happen and touches nothing. Execute selects the items again from the approved ids, re-checks each step right before it runs, cleans, measures the freed space, and records the step.

These rules hold on that path:

- A list from an earlier search never authorizes an action. Before Reclaim acts on a folder that the search found, it confirms that the folder is still a real folder and still makes the same item.
- A delete is permanent. It does not use the Trash.
- Items of any risk can go in one plan. The review shows what each high-risk item loses in the open, under its row, never behind a tooltip. Every high-risk item must carry a note. An item whose notes changed since the review is skipped, so one that turned high risk in between is not cleaned.
- Reclaim never cleans a folder that is or holds a folder with the user's files, the system's files, or files other apps share. That holds even when a tool or a variable such as `HOMEBREW_CACHE=~/Downloads` points there, so a low-risk delete can never reach the user's files.
- A delete never follows a link and never crosses into another volume or a mount point.
- Every step that reaches the re-checks gets a history record, whether it ran, was skipped or failed. Reclaim deletes only while it can record. When it cannot open or write the history, it skips every remaining step. A permanent delete with no record leaves the user nothing to check.

## Rejected

- Cleaning each high-risk item alone, as Reclaim did at first. It made the user repeat the same review once per item, and it protected nothing that the notes and the re-checks do not.
- Move to the Trash. The macOS Trash frees nothing until it is emptied, and Reclaim exists to free space. A Reclaim Trash that empties itself after some days came up in research and is not built.
- Execute the plan the user reviewed. The core would trust data from the page. Selecting again from ids means the checks always run on what is on disk now.
- Trust the remembered search. A folder deleted or swapped for a link after the search could be revealed or planned.
- Search again for every command. A search of the home folder takes seconds, and a plan for one item does not need it.
- Store the plan and compare inodes at execute time, for plain folders. The re-checks test what a folder must be now. A cache deleted and rebuilt in between gets deleted, which is harmless for a cache. Worktrees and Docker objects carry an identity instead ([ADR 0028](0028-identity-token.md)).
- Close the gap between the last check and the delete. A process that swaps the folder for a link in that gap runs as the same user, so it could already delete the target itself.
- An action type per kind of item, each with its own plan and execute. One enum of step actions keeps every check in one place.
- A database for the history. Nothing queries the history. Append-only JSON Lines needs no schema and no new crate.

## Limits

- A full disk can block a cleanup that would free space, because Reclaim refuses to delete when it cannot record.
- A record is written after its step ends, so a crash while a step runs leaves no record for that step. Writing a record before each step too was declined.
- When an outer delete is skipped at run time, the items that the plan left out inside it are not tried.
- Folder identity is confirmed at action time. Facts such as the last commit are as old as the last search.
- The tests for other volumes and mount points need a mounted disk image, so CI does not run them.
