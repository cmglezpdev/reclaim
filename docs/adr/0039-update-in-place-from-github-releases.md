# 0039. Reclaim updates itself from a signed feed on the newest GitHub release, driven only from Rust

## Status

Proposed. Updates [ADR 0036](0036-ci-and-releases.md), which postponed the updater.

## Context

Before this change, a user learned about a new Reclaim only from GitHub, and installed it by hand from the disk image. Reclaim deletes files, so a user who keeps an old version also keeps its bugs.

An update replaces the app while it may be cleaning. Downloading cannot hurt a cleanup. Replacing the bundle and restarting can, because the restart kills a cleanup halfway.

The page gets only `core:default` ([ADR 0038](0038-strict-csp-and-no-opener-access.md)), and Rust decides ([ADR 0002](0002-ui-shows-rust-decides.md)). The updater plugin ships JavaScript commands that would need `updater:*` permissions, which would let any script in the page download and install.

## Decision

`tauri-plugin-updater` checks a static `latest.json` on the newest GitHub release, downloads the universal `.app.tar.gz` it names, checks its minisign signature against the public key built into the app, swaps the bundle and restarts. Only Rust calls the plugin. A pure state machine in `src-tauri/src/updates/state.rs` holds what the updater is doing, and the page shows it.

The release workflow signs each update with a key kept in two GitHub secrets. A PR build signs with a throwaway key.

## How it works

The state machine:

- `UpdateState` is `Unsupported { reason }`, `Idle { checkedAt }`, `Checking`, `Available { release }`, `Downloading { release, received, total }`, `Waiting { release }`, `Installing { release }` or `Error { message, retry }`. `retry` is `Check` or `Download { release }`. It reaches TypeScript as a union tagged by `kind`.
- `UpdateState::transition(&self, UpdateEvent) -> Option<UpdateState>` returns `None` when the event does not apply, such as a second check while one runs. A check starts only from `Idle` or `Error { retry: Check }`. From `Available` or `Error { retry: Download }` it does not apply, so the check when the window gains focus cannot drop a release that is already known, or replace it with a failed check. `Unsupported` takes no event. Tests in the same file drive it with event sequences.
- `parse_release_notes` keeps each `### Title` and its `* item` lines. `error_message` in `updates/errors.rs` gives one short line per error: "Couldn't reach the update server.", "The update server stopped answering.", "The update server answered 404.", "The update server answered with an error." for `ReleaseNotFound`, "The update isn't signed by Reclaim.", or the first line of the error, cut to 120 characters. Its tests make real connection and timeout errors against a local socket.

The shell, `src-tauri/src/updates/mod.rs`:

- `run` registers `tauri_plugin_updater::Builder::new().build()`. `capabilities/default.json` is unchanged, and no npm package is added.
- `get_update` returns `{ state, version }`. `check_for_update` and `install_update` return at once. Each state change goes to the page as the `UpdateChanged` event through `tauri-specta`'s `collect_events!`. `core:default` includes `core:event:default`, which allows `listen`.
- A check runs when the app starts, when the user clicks, and when the main window gains focus at least ten minutes after the last check.
- Debug builds are `Unsupported { Development }`. A release build is `Unsupported { ReadOnlyLocation }` when its bundle, three folders above `current_exe`, is under `/AppTranslocation/` or on a read-only volume (`statvfs` with `ST_RDONLY`), such as the mounted disk image. A folder the user cannot write to is supported: the plugin then runs its swap through `do shell script ... with administrator privileges`, which shows the macOS password prompt.
- The updater is built for each check with `configure_client(|client| client.connect_timeout(60 s).read_timeout(60 s))`. A read timeout restarts at each chunk, so a slow download finishes and a stalled one fails. The plugin's own `timeout` would limit the whole download.
- The plugin answers `Error::ReleaseNotFound` for any status other than success, and drops the status. The shell shows it as a failed check, never as "no update": a 404, a 503 or a rate limit must not tell the user that Reclaim is up to date. Every published release has a feed, because the release stays a draft until `latest.json` is uploaded. Only `Ok(None)` means no newer version.
- The plugin installs only a version greater than the running one (`release.version > current_version`), so the shell adds no check.
- `RECLAIM_UPDATE_FEED` replaces the feed URL, only in a build with the `update-feed-override` Cargo feature. `feed_override` reads the variable only when `cfg!(feature = "update-feed-override")` is true, so a shipped build ignores it: no other process can point it at a feed of its own with `launchctl setenv`. In a test build, a value that does not parse fails the check, and the real feed is never asked. When it is set, `allow_insecure_feed_override` turns on `dangerousInsecureTransportProtocol`, so a local `http` feed works. Without the variable, the configuration is unchanged.
- `Cleanups` is an `RwLock<()>` in Tauri state. `execute_plan` takes a read guard with `try_read` and holds it while it runs. After the download, `install_when_idle` runs on a blocking thread and calls `try_write` every 250 ms until no cleanup holds the lock, moving to `Waiting` while it waits. It never blocks on `write`: a queued writer would make the next `read` wait, so a cleanup approved while the update waits would block until the restart and never run. A cleanup that starts while the update waits runs, and the update waits for it too. Once it has the write guard, the state is `Installing`, and it calls `Update::install(bytes)` and `AppHandle::restart`. A cleanup asked for then fails at once with `CleanupRefused::UpdateInstalling`, and the plan dialog says "Nothing was cleaned" and that Reclaim is installing an update. The downloaded bytes stay on that thread, not in the state.
- `Update::install` on macOS unpacks the tarball next to the app, or in the system temp folder on the same volume, then swaps it in with `renamex_np(RENAME_SWAP)`. `restart` relaunches the bundle through LaunchServices.

The page:

- `src/hooks/use-update.ts` listens to `events.updateChanged`, then calls `commands.getUpdate()`, and keeps an event that arrives first.
- `src/lib/update.ts` holds the view rules: `updateButtonView`, `updateTooltip` and `downloadProgress`.
- `src/components/update-button.tsx` sits in the sidebar footer. It shows a `RotateCw` icon that spins while checking or installing, with a dot for a release or an error. With no release, a click checks, and a tooltip says when the last check ended, or "Reclaim is up to date · <version>" for 5 s after a check the user asked for. With a release or an error, a click opens a shadcn popover with the notes, the download bar, **Update and restart** or **Try again**. The button is hidden when updates are unsupported.

The key and the release:

- `scripts/create-updater-key.sh [folder]` runs `pnpm tauri signer generate --ci --password <random> --write-keys <folder>/updater.key`, with the password from `openssl rand -base64 32`. It writes `updater.key`, `updater.key.pub` and `password` to `~/.config/reclaim-signing` by default, and refuses to overwrite a key.
- `plugins.updater.pubkey` in `tauri.conf.json` is the content of `updater.key.pub`. `plugins.updater.endpoints` is `https://github.com/cmglezpdev/reclaim/releases/latest/download/latest.json`, which GitHub redirects to the asset of the newest published release, with no API call. `bundle.createUpdaterArtifacts` is `true`.
- The secrets are set once, from the files:

```sh
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.config/reclaim-signing/updater.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD < ~/.config/reclaim-signing/password
```

- `release.yml` reads the secrets only on a tag: `${{ startsWith(github.ref, 'refs/tags/') && secrets.TAURI_SIGNING_PRIVATE_KEY || '' }}`. Any other build runs code from a pull request, such as Cargo build scripts and Vite plugins, which must not see the release key. On a tag, it passes the secrets to `pnpm tauri build` as `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`, and fails with an `::error::` when either is empty. On a PR or a manual run, it makes a throwaway key with `scripts/create-updater-key.sh "$RUNNER_TEMP/reclaim-signing"`. The CLI warns that this key does not match the public key and builds anyway. An `if: always()` step removes the folder.
- After the build, the workflow checks that `Reclaim.app.tar.gz.sig` is not empty, and runs `node scripts/verify-update-signature.mjs <public key> <tarball> <sig-file>`. A tag passes the public key from `tauri.conf.json`, so a `TAURI_SIGNING_PRIVATE_KEY` secret that is not the pair of that key fails the build before anything is published. Other runs pass the throwaway public key. The script reads Tauri's base64 minisign files and checks, with only `node:crypto`, that the key ids match, that the Ed25519 signature covers the BLAKE2b-512 hash of the tarball, and that the global signature covers the trusted comment. The workflow then copies the tarball as `Reclaim_<version>_universal.app.tar.gz`, and runs `node scripts/release-notes.mjs <version>` and `node scripts/updater-manifest.mjs <version> <url> <sig-file> <notes-file>`. `latest.json` has `version`, `notes`, `pub_date`, and `platforms` with `darwin-aarch64` and `darwin-x86_64`, both pointing at `https://github.com/<repo>/releases/download/v<version>/Reclaim_<version>_universal.app.tar.gz`. The publish job uploads the disk image, the tarball and `latest.json`, then publishes the release.

To test an update by hand, build two versions, serve the newer one's feed, and run the older one against it:

```sh
TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.config/reclaim-signing/updater.key)" \
TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$(cat ~/.config/reclaim-signing/password)" \
  pnpm tauri build --bundles app --config '{"version":"0.0.2"}' -- --locked --features update-feed-override
node scripts/updater-manifest.mjs 0.0.2 http://127.0.0.1:8765/Reclaim_0.0.2_universal.app.tar.gz \
  target/release/bundle/macos/Reclaim.app.tar.gz.sig notes.md > feed/latest.json
python3 -m http.server 8765 --bind 127.0.0.1 --directory feed
RECLAIM_UPDATE_FEED=http://127.0.0.1:8765/latest.json /tmp/test/Reclaim.app/Contents/MacOS/reclaim
```

## Alternatives considered

- **The plugin's JavaScript API with `updater:default`.** Rejected. Any script in the page could download and install, against [ADR 0038](0038-strict-csp-and-no-opener-access.md), and the state would live in React instead of Rust.
- **Ask the GitHub API for the latest release.** Rejected. It is rate limited per IP address, and `releases/latest/download/latest.json` needs no API.
- **Treat the feed's 404 as "no update".** Rejected. The plugin reports every failed status as `ReleaseNotFound`, so a 503 or a rate limit would also say "Reclaim is up to date". A 404 is expected only before the first release with a feed, when no installed copy has the updater yet.
- **Let `RECLAIM_UPDATE_FEED` work in every release build.** Rejected. Any process that can set the app's environment could point it at a plain `http` feed and show its own version and notes. The signature check still holds, but the offer would not be Reclaim's.
- **The plugin's `timeout`.** Rejected. It limits the whole download, so a slow connection would never finish one.
- **Refuse to update when the bundle or its folder is not writable, as OpenYap does.** Not needed. The plugin asks for an administrator password in that case. Only a read-only volume or a translocated copy cannot be updated.
- **Two waiting stages, before the download and before the install, as OpenYap has.** Not needed. A download cannot hurt a cleanup. Only the swap and the restart wait.
- **Install when the app quits.** Not done. The user asked to update, so the app restarts at once, or right after the cleanup.

## Consequences

- `pnpm tauri build` now needs `TAURI_SIGNING_PRIVATE_KEY` and its password. Without them the CLI stops with "A public key has been found, but no private key". A local build can use the real key from `~/.config/reclaim-signing`, or a throwaway one made with `scripts/create-updater-key.sh <folder>`.
- Losing `updater.key` or its password means installed copies accept no further update. Keep both in a password manager.
- The app is ad-hoc signed ([ADR 0036](0036-ci-and-releases.md)), so each update has a new code hash. macOS ties a Full Disk Access grant to that hash, and may drop it after an update. OpenYap avoids this with a self-signed certificate whose designated requirement stays the same across builds. Doing the same for Reclaim is a possible follow-up.
- A copy run from the disk image, or one that macOS translocated after a browser download, shows no update button. Moving the app to a folder and opening it again fixes it.
- `tauri-plugin-updater` is pinned to `~2.14.1`, because `configure_client` hands over its `reqwest` builder, which a minor release may change.
- Tests cover the state machine, the notes parser and the error messages. The cleanup wait has no end-to-end test: it needs a cleanup that runs while an update installs.
