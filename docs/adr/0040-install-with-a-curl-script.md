# 0040. Install with a `curl | sh` script, so the app opens without a Gatekeeper warning

## Why

Reclaim is ad-hoc signed and not notarized, because notarization needs a paid Apple Developer account. A browser marks each download as quarantined. The first time a user opens a quarantined Reclaim, macOS blocks it, and the user has to find **Open Anyway** in **System Settings**. A user who opens the app straight from the disk image also gets a translocated copy, which cannot update itself ([ADR 0039](0039-update-in-place-from-github-releases.md)). `curl` sets no quarantine attribute.

## Decision

- The README's install command is `curl ... | sh` with `install.sh` from the repo. The app it installs opens with no warning.
- The script installs from the update archive that the updater uses, not from the disk image.
- The script refuses to run while Reclaim runs, and tells the user to quit it.
- The disk image stays on each release for users who prefer it.

## Rejected

- A fixed `.dmg` download link. A browser download is quarantined, so the user still sees the Gatekeeper block.
- Quit running copies of Reclaim. Quitting during a cleanup stops it halfway. The in-app updater waits for a cleanup to finish, and a script cannot.
- Install from the disk image. The script would have to attach the image and detach it on every exit path, and the archive holds the same app.
- Check the archive's minisign signature in the script. macOS has no tool that checks it, and the script must run on a Mac with nothing installed.
- Notarize the app. It needs a paid Apple Developer account.

## Limits

- The first install trusts GitHub over HTTPS. `codesign` on an ad-hoc signature proves the bundle is whole, not who built it. Later updates are checked against the updater's public key.
- The release workflow must keep the archive name `Reclaim_<version>_universal.app.tar.gz`, or the script breaks. No check ties the two together.
- The install test runs against the newest published release, so it does not test an unreleased change to the release assets.
