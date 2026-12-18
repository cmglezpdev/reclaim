# 0019. A build folder counts as junk only next to the file that proves its project

## Why

Builds and installs leave large folders inside projects, such as `node_modules`, .NET `bin` and `obj`, Rust `target`, `.next` and `.venv`. They come back with one command, so deleting them is safe. But the same names also hold real work. A `build` folder can be source code, and a `bin` folder can hold the user's scripts. A name alone does not prove that a folder is output.

## Decision

Reclaim lists a build folder as junk only when a file that proves its project sits in the same folder, such as a `package.json` next to `node_modules`. Both must be real, not links. `dist`, `out`, and `build` outside Gradle are never junk.

`.venv` is medium risk, because packages installed by hand and not listed in the project are lost. .NET `bin` and `obj` carry a note that APFS clones of NuGet packages can make them free much less than their size.

Junk inside a tool folder, such as a plugin's `node_modules` under `~/.vscode`, is not listed. Junk inside a worktree kept in a tool folder is listed.

## Rejected

- Match by name only. A `build` or `bin` folder of source code would be offered for deletion.
- Include `dist`, `out` and `build` next to `package.json`. No marker file proves that those folders are build output and not something the user wrote or committed.

## Limits

- Some real junk is missed, such as the `dist` folder of a Vite app. That is the safe side.
- A clone inside a junk folder is not listed, because the search does not enter junk. Deleting the junk folder deletes the clone too. Reclaim accepts this, because those folders belong to the build tool, whose own clean command, such as `gradle clean` or `dotnet clean`, deletes them whole.
