# 0006. List each app cache folder as its own item

## Status

Accepted. Landed in PR #2 (CMG-126). PR #6 makes these items deletable.

## Context

`~/Library/Caches` is where macOS apps keep caches they can rebuild. It is often one of the biggest folders in the home folder. PR #1 listed it as one item, `user-caches`. That gave the user one huge number and no way to clean part of it.

## Decision

The `AppCaches` provider in `crates/core/src/provider.rs` lists each folder inside the platform's cache folder as its own item. The whole folder is no longer an item.

## How it works

- `AppCaches::items` reads `platform.cache_dir()` with `fs::read_dir`. It keeps entries whose `file_type()` is a folder. `file_type` does not follow symlinks, so a linked folder is skipped. Loose files are skipped too.
- Each folder becomes an `app-cache` item named after the folder, with `Risk::Low`, the fact `Regenerates: Yes, apps recreate it`, and the actions `Reveal` and `Delete`. Items are sorted by name.
- The `SystemFolders` provider lists one more item, `temp-files`, for `platform.temp_dir()`. It has `Risk::Medium` and only `Reveal`, so plans leave it out with "Reclaim cannot clean it yet."
- `Registry::with_defaults` lists providers in this order: `CatalogCaches`, `AppCaches`, `SystemFolders`. `Registry::items` keeps one item per path, and the provider listed first wins. A folder such as `~/Library/Caches/Homebrew` therefore appears once, as the catalog's Homebrew cache with its official clean command (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).

## Alternatives considered

- **One item for the whole cache folder.** Rejected in PR #2. The whole folder and its subfolders would nest, and a selection that held both would count the same files twice.

## Consequences

- Names are folder names, which are often bundle ids such as `com.apple.Safari`, not app names.
- Deleting an app's cache while the app runs can upset the app. The in-use check skips a folder that has a file open (see [ADR 0008](0008-in-use-check-with-lsof.md)), but an app with no file open at that moment is not caught.
- Since PR #8, items can nest through `parent` (see [ADR 0018](0018-item-nesting.md)). A catalog cache inside an app cache folder would now count once. None is nested today.
