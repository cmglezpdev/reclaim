# 0019. A build folder counts as junk only next to the file that proves its project

## Status

Accepted. Landed in PR #9 (CMG-130).

## Context

Builds and installs leave large folders inside projects: `node_modules`, .NET `bin` and `obj`, Rust `target`, `.next`, `.venv`. They come back with one command, so deleting them is safe. But the same names also hold real work. A `build` folder can be source code, and a `bin` folder can hold the user's scripts. A name alone does not prove that a folder is output.

## Decision

The `BuildJunk` detector in `crates/core/src/detect.rs` lists a folder only when a file that gives its project away sits in the same folder. `dist`, `out` and `build` outside Gradle are left out, because no marker file proves they are output.

## How it works

- Each `[[junk]]` entry in `crates/core/catalog/projects.toml` has `kind`, folder `names`, the `next_to` files, `regenerates`, `risk` and an optional `note`. Some pairs:

| Kind           | Folders            | Next to                                                                      |
| -------------- | ------------------ | ---------------------------------------------------------------------------- |
| `node-modules` | `node_modules`     | `package.json`                                                               |
| `dotnet-build` | `bin`, `obj`       | `*.csproj`, `*.fsproj`, `*.vbproj`                                           |
| `cargo-target` | `target`           | `Cargo.toml`                                                                 |
| `maven-target` | `target`           | `pom.xml`                                                                    |
| `gradle-build` | `build`, `.gradle` | `build.gradle`, `build.gradle.kts`, `settings.gradle`, `settings.gradle.kts` |
| `python-venv`  | `.venv`, `venv`    | `pyproject.toml`, `requirements.txt`, `setup.py`, `uv.lock`                  |
| `cocoapods`    | `Pods`             | `Podfile`                                                                    |

- The folder must be a real folder (`EntryKind::Folder`), and the marker a real file (`EntryKind::File`). Links never match.
- Tool folders are skipped (`DirView.in_tool_folder`), except inside a worktree kept in one, such as under `~/.t3/worktrees` (PR #10).
- Each folder becomes one item, and the first matching entry wins. A `target` next to both `Cargo.toml` and `pom.xml` is `cargo-target`.
- The item's name is `project/folder`, such as `app/node_modules`. Its actions are `Reveal` and `Delete`, and its section is Projects. A `note` becomes a `Note` fact, and the plan dialog shows it behind an info icon on the row ([ADR 0047](0047-delete-whole-projects.md)).
- The search never enters a junk folder (see [ADR 0014](0014-search-the-home-folder.md)). The scan measures it.
- Junk is recognized from the folder that holds it. So a `target`, `.venv` or `Pods` folder is still listed, although the search never enters folders with those `[skip] names`.
- A junk item found inside a worktree or repo takes that owner's section and group, so a worktree's `node_modules` is listed with the worktree (see [ADR 0015](0015-detector-design.md)).
- The UI shows junk rows under their repo through `parent` (see [ADR 0018](0018-item-nesting.md)). Cards add up each kind that has two or more cleanable items and select all of that kind.

## Alternatives considered

- **Match by name only.** Rejected. A `build` or `bin` folder of source code would be offered for deletion.
- **Include `dist`, `out` and `build` next to `package.json`.** Rejected. No marker file proves that those folders are build output and not something the user wrote or committed.

## Consequences

- Some real junk is missed, such as a `dist` folder of a Vite app. That is the safe side.
- On the test Mac the search found 432 `bin` or `obj` folders and 137 `node_modules` folders. Discovery went from 1.11 to 1.28 s on `main` to 1.49 to 1.70 s (PR #9, release build, git facts included).
- `bin` and `obj` carry a note that APFS clones of NuGet packages can make them free much less than their size.
- `.venv` is medium risk, because packages installed by hand and not listed in the project are lost.
- Junk inside a tool folder, such as a plugin's `node_modules` under `~/.vscode`, is not listed. Junk inside a worktree kept in a tool folder is listed (PR #10).
- A clone inside a junk folder, such as one inside `build/` or `bin/`, is not listed, because the search does not enter junk. Deleting the junk folder deletes the clone too. Those folders belong to the build tool, whose own clean command, such as `gradle clean` or `dotnet clean`, deletes them whole.
