# 0039. Reclaim updates itself from a signed feed on the newest GitHub release, driven only from Rust

## Why

Reclaim deletes files, so a user who keeps an old version also keeps its bugs. Before this change a user learned about a new version only from GitHub and installed it by hand. An update replaces the app while it may be cleaning. The download cannot hurt a cleanup, but the swap and the restart kill a cleanup halfway. The updater plugin also ships JavaScript commands that need `updater:*` permissions, and with them any script in the page could download and install.

## Decision

- The app checks a static `latest.json` on the newest GitHub release, downloads the update it names, checks its minisign signature against the public key built into the app, swaps the bundle and restarts.
- Only Rust drives the updater, and the update state lives in Rust. The page gets no `updater:*` permission ([ADR 0038](0038-strict-csp-and-no-opener-access.md)). It asks Rust to check or install through Reclaim's own commands, and shows the state Rust sends.
- A failed feed fetch is a failed check, never "up to date". The plugin reports a 404, a 503 and a rate limit all as the same error. A check never drops a release that an earlier check already found.
- The download never waits for a cleanup. Only the swap and the restart wait, and they poll for the lock instead of blocking on it. A blocked writer would queue, and a cleanup approved meanwhile would hang until the restart.
- The user asked to update, so the app restarts as soon as no cleanup runs, not when it quits.
- The network limit is a read timeout per chunk, so a slow download finishes and a stalled one fails.
- The feed URL can be overridden only in a build with the `update-feed-override` feature. A shipped build ignores the variable.
- The release workflow reads the signing key only on a tag. Any other build runs code from a pull request, such as Cargo build scripts and Vite plugins, which must not see the key. CI checks the signature against the public key, because Tauri only warns when the key pair does not match.

## Rejected

- The plugin's JavaScript API with `updater:default`. Any script in the page could download and install, and the state would live in React.
- Ask the GitHub API for the latest release. It is rate limited per IP address. `releases/latest/download/latest.json` needs no API call.
- Treat the feed's 404 as "no update". A 503 or a rate limit would also tell the user that Reclaim is up to date.
- Let the feed override work in every release build. Any process that can set the app's environment could show its own version and notes. The signature check would still hold, but the offer would not be Reclaim's.
- The plugin's total `timeout`. It limits the whole download, so a slow connection would never finish one.
- Refuse to update when the app's folder is not writable. The plugin asks for an administrator password in that case.
- Two waiting stages, before the download and before the install. A download cannot hurt a cleanup.
- Install when the app quits. The user asked to update now.

## Limits

- Losing the signing key or its password means installed copies accept no further update.
- Reclaim is ad-hoc signed, so each update has a new code hash. macOS may drop a Full Disk Access grant after an update. A self-signed certificate with a stable designated requirement would avoid it.
- A copy run from the disk image, or one that macOS translocated, cannot update and shows no update button.
- `tauri-plugin-updater` is pinned to `~2.14.1`, because Reclaim configures the plugin's `reqwest` builder, which a minor release may change.
- No test covers a cleanup that runs while an update installs end to end. Unit tests cover the lock.
