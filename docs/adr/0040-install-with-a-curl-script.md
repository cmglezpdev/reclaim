# 0040. Install with a `curl | sh` script, so the app opens without a Gatekeeper warning

## Status

Proposed — PR #22 (CMG-136). Updates [ADR 0036](0036-ci-and-releases.md).

## Context

Reclaim is ad-hoc signed and not notarized ([ADR 0036](0036-ci-and-releases.md)). A browser marks each download with the `com.apple.quarantine` attribute. The first time a user opens a quarantined Reclaim, macOS blocks it, and the user has to find **Open Anyway** in **System Settings > Privacy & Security**. A user who opens the app straight from the disk image also gets a translocated copy, which cannot update itself ([ADR 0039](0039-update-in-place-from-github-releases.md)).

OpenYap, Dogear and Caffeinate solve this with an `install.sh` that users run with `curl ... | sh`. `curl` sets no quarantine attribute, so the app opens with no warning.

## Decision

`install.sh` at the root of the repo installs or upgrades Reclaim. The README's Install section gives one command:

```sh
curl -fsSL https://raw.githubusercontent.com/cmglezpdev/reclaim/main/install.sh | sh
```

The release assets keep their versioned names. The disk image stays on each release for users who prefer it.

## How it works

`install.sh`, a POSIX `sh` script that follows OpenYap's:

- It reads the newest version from the redirect of `releases/latest`, with `curl -fsSLI -w '%{url_effective}'`, or takes `RECLAIM_VERSION`. A version must start with a digit and hold only `0-9A-Za-z.+-`.
- It downloads `Reclaim_<version>_universal.app.tar.gz`, the archive the updater already uses, and unpacks it with `tar`. The archive is universal, so the script runs on Apple silicon and Intel Macs. It needs no `hdiutil` mount, as the disk image would.
- It installs to `RECLAIM_INSTALL_DIR`, else `/Applications` when the user can write to it, else `~/Applications`, as Caffeinate does.
- It copies the app with `ditto` into a staging folder on the destination volume, then runs `codesign --verify --deep --strict -R='identifier "io.github.cmglezpdev.reclaim"'`. Moving the old copy aside and the new one in are then renames. If the second rename fails, it puts the old copy back.
- It counts running copies with `NSRunningApplication.runningApplicationsWithBundleIdentifier` through `osascript -l JavaScript`, which finds a copy in any folder. When one runs, it stops with "quit Reclaim, then run this again".
- It opens the installed app.

`.github/workflows/install.yml` runs on PRs that change `install.sh` or the workflow. On `macos-26` it installs the newest release, checks that the script refuses while that copy runs, quits it, installs again over it, and checks that the app has no quarantine attribute.

## Alternatives considered

- **A fixed `Reclaim.dmg` download link.** Rejected. A browser download is quarantined, so the user still sees the Gatekeeper block.
- **Quit running copies, as OpenYap does.** Rejected. Quitting Reclaim during a cleanup stops it halfway. The in-app updater waits for a cleanup to finish ([ADR 0039](0039-update-in-place-from-github-releases.md)), and a script cannot.
- **Install from the disk image, as Caffeinate does.** Rejected. It needs `hdiutil attach` and a detach on every exit path, and the archive holds the same app.
- **Check the minisign signature of the archive.** Not done. macOS has no tool that checks Ed25519 minisign signatures, and the script must run on a Mac with nothing installed.
- **Notarize the app.** Not done. It needs a paid Apple Developer account.

## Consequences

- `codesign` on an ad-hoc signature proves the bundle is whole, not who built it. Anyone can ad-hoc sign an app with Reclaim's identifier. The first install trusts GitHub over HTTPS. Later updates are checked against the updater's public key ([ADR 0039](0039-update-in-place-from-github-releases.md)). A self-signed certificate, as OpenYap and Dogear use, would let the script check the signer.
- `install.yml` tests against the newest published release, so it fails until one exists, and it does not test an unreleased change to the release assets.
- The release workflow must keep the archive name `Reclaim_<version>_universal.app.tar.gz`, or the script breaks.
