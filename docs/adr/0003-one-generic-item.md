# 0003. One generic `Item`, and sections are filters

## Why

Reclaim lists many kinds of things: app caches, tool caches, repos, projects, build folders, worktrees and Docker objects. Each kind has its own facts and actions. If the UI knew each kind, every new kind would need new screens and new branches in React code. One folder can also be several things at once, such as a git repo that is also a Node project.

## Decision

The core turns everything into one `Item` type. The UI knows only items. Each section is a filter on the item's section, and every section renders with the same components. Kind-specific details reach the UI only as facts and actions.

Facts are labeled text for people, so code must not read them. When the verdict needed to know whether a worktree is in use, the core added a typed value instead of reading the fact.

Adding a kind means producing items in the core. The UI changes only when it needs a new generic feature, such as grouping.

A folder's size is not on the item. Sizes travel in scan events. Only a size that the item's source already knows, such as Docker's size of an image, sits on the item.

## Rejected

- A type per kind. The UI would need a branch per kind, and a folder that is both a repo and a Node project would have to pick one type.
- A size field on every item. The list appears before any folder is measured, so the field would be empty or stale.

## Limits

Project icons and the plan dialog's notes still read facts by label and split their text. A change to a fact's label or wording can break them.
