# 0002. The UI shows and asks, the Rust core decides and executes

## Why

Reclaim deletes files. Every safety rule, such as "re-check right before deleting" or "skip what is in use", must hold whatever the UI does. A bug in a React component must not be able to delete the wrong folder. The UI and the core also share many types, such as items, plans, outcomes and scan events. Two hand-written copies of each type drift apart.

## Decision

Everything that measures, decides or deletes lives in the Rust core. The UI shows data and asks the core to act.

The UI names items by id only. It never sends a path, and it never sends a plan back. To run a cleanup, it sends the ids with the identity and notes the user reviewed, and the core plans again (see [ADR 0007](0007-safe-action-path.md) and [ADR 0028](0028-identity-token.md)).

The TypeScript types and command wrappers are generated from the Rust code and committed. Nobody edits them by hand. specta and tauri-specta are release candidates, so both are pinned to an exact version, and a minor update cannot change the generated file.

## Rejected

- Rules in TypeScript, through Tauri's file system and shell plugins. The rules would live in two places, and the UI could skip them by mistake.
- Hand-written TypeScript types. They drift from the Rust types, and the compiler cannot catch the drift.
- Sending the reviewed plan back to the core. The core would have to trust data from the page.
