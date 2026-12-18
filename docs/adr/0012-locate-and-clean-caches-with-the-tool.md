# 0012. Ask each tool where its cache is, and clean it with the tool's own command

## Why

Package managers and build tools keep large caches, and users move them. `GOCACHE`, `CARGO_HOME` or an npm `cache` setting can put a cache far from its default folder. Some caches also have an owner that expects to manage them. Go's module cache is read-only on disk, and deleting such a folder by hand can leave the tool confused.

## Decision

When a tool is installed, Reclaim asks it where its cache is. When the tool answers, its folder is the only candidate, even when that folder does not exist. Reclaim tries the catalog's default paths only when the tool is missing or fails.

A clean command runs only on the folder the tool itself reported, and only after the tool names that folder again right before the command runs. When the tool is installed but failed to answer, Reclaim cleans nothing. When the tool is not installed, its leftover cache is listed as a plain folder and deleted like any other cache folder. A cache listed with a clean command never falls back to a delete: when its tool is gone by the time the cleanup runs, Reclaim skips the cache.

Tool commands run without a shell, from `/`, with no input, in a process group of their own, and with a time limit. Running from `/` keeps a project's `.npmrc`, `go.mod` or `uv.toml` from applying. Corepack and Go are kept from downloading a tool to run the command.

## Rejected

- Default paths only. They miss every cache the user moved.
- Fall back to a default folder when the tool's folder does not exist. The tool's command cleans the folder the tool names, so the default folder would be measured as one thing and cleaned as another.
- Run the clean command on a default folder when the tool fails. Reclaim would run the command on a folder it only guessed. The item stays listed but not cleanable until the next app run.
- Do nothing when the tool is missing. Its cache is then leftover data that nothing else will clean, and the cache regenerates if the tool comes back.
- Delete every cache folder directly. For a cache whose owner has a command, the tool's own command keeps the tool's records right.
- Run commands through a shell. A shell adds quoting rules and startup files that Reclaim does not control.
- A clean command for every cache. Not every tool has a safe one that matches the listed folder:
  - node-gyp, pnpm metadata, Cargo and Playwright have no command that cleans the whole cache. `npx playwright uninstall --all` could also download Playwright first. Playwright's browsers are medium risk, because tests cannot run until `npx playwright install` runs again.
  - `brew cleanup --prune=all` also removes old installed versions outside the folder the item shows. Reclaim deletes the folder that `brew --cache` reports instead, as Homebrew documents.
  - Corepack and the NuGet caches have no locate command in the catalog, and a clean command needs one.

## Limits

- Reclaim asks each tool once per app run. A tool installed later, or a cache moved later, shows up after a restart. Until then the moved cache's clean command is skipped, because the tool names another folder.
- A tool installed where the user's `PATH` does not reach counts as missing, so Reclaim deletes its cache folder instead of running its command.
- Only the pnpm store that `pnpm store path` reports is listed.
- A tool's command may keep part of its folder, so it can free less than the folder holds.
