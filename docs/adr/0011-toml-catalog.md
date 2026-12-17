# 0011. Keep data-only knowledge in a TOML catalog built into the binary

## Status

Accepted. Landed in PR #7 (CMG-128). PRs #8, #9 and #10 add `catalog/projects.toml` and its tables.

PR #15 adds `catalog/docker.toml` (see [ADR 0033](0033-docker-engine-and-listing.md)).

## Context

Much of what Reclaim knows is data, not logic: where npm keeps its cache, which command cleans it, which file marks a Rust project, which folders a build makes. That list grows often, with Yarn, bun or Flutter next. If each entry were Rust code, adding one would need a Rust change and a code review of logic that has none.

## Decision

Data-only knowledge lives in TOML files in `crates/core/catalog/`. Logic stays in Rust. Adding a cache or a build-junk pattern means adding an entry.

## How it works

- `caches.toml` holds `[[cache]]` entries for the `CatalogCaches` provider (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).
- `projects.toml` holds the tables the home search uses:
  - `[[marker]]` for project kinds (PR #8, see [ADR 0015](0015-detector-design.md)).
  - `[[junk]]` for build folders (PR #9, see [ADR 0019](0019-build-junk-needs-a-marker.md)).
  - `[skip]` for folders the search never enters (PR #8, see [ADR 0014](0014-search-the-home-folder.md)).
  - `[worktrees]` for worktree facts (PR #10, see [ADR 0022](0022-worktree-in-use-and-creator.md)).
- Each file starts with a comment that documents every field.
- `include_str!` copies each file into the binary at compile time (`BUILTIN` in `catalog.rs`, `discover.rs` and `docker.rs`). The file becomes a `&'static str`, a string that lives as long as the program, and a missing file fails the build. Startup parses it with the `toml` crate and serde. A test parses each built-in file, so `CatalogCaches::builtin()`, `Discovery::builtin()` and `Docker::builtin()` can `expect` success.
- Every catalog struct has `#[serde(deny_unknown_fields)]`, so a typo such as `cleen` fails the parse instead of being ignored.
- `CatalogCaches::parse` also rejects an entry that has `clean` but no `locate`, because nothing would say which folder the command cleans (see [ADR 0012](0012-locate-and-clean-caches-with-the-tool.md)).
- `the_builtin_catalog_is_valid` in `catalog.rs` checks more than the parse: ids are unique, every entry can be found on macOS, each platform id is `macos`, `linux` or `windows`, each path starts with `/`, `~/` or `$`, and a `subfolder` stays inside the located folder.
- Paths are keyed by platform id, such as `paths.macos`. `expand` in `catalog.rs` turns a path that starts with `/`, `~/` or `$VAR/`, or is a bare `~` or `$VAR`, into an absolute path. `~` is the home folder, and `$VAR` comes from the user's environment (see [ADR 0013](0013-login-shell-environment.md)). A variable that is not set, or one whose value is not an absolute path, drops that path.
- Names in `projects.toml` are `NamePattern` values. A leading `*` matches any start, so `*.csproj` matches `App.csproj`. A trailing `*` matches any end.

## Alternatives considered

- **Rust code per cache or per project kind.** Rejected. A new entry would need Rust, and the data would hide among the logic.
- **JSON.** TOML allows comments, so each file can document its own fields and explain unusual entries, such as why only one pnpm store is listed.
- **A catalog file read from disk at runtime.** Not now. A built-in catalog cannot be missing or half-written, and a test checks it. User rules that add or change entries are a later stage.

## Consequences

- A catalog change needs a rebuild of the app.
- Cross-references that need logic stay in Rust. One example is "no installed pnpm version uses this store".
- Linux and Windows support for a cache is one more `paths.<os>` line per entry.
