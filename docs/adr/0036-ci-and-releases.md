# 0036. Check every PR in CI, and release with release-please from the version in `Cargo.toml`

## Status

Accepted. Landed in PR #12, with fixes in PR #16.

Updated by [ADR 0039](0039-update-in-place-from-github-releases.md). The release workflow signs an update for each version and publishes `latest.json`, the feed the app's updater reads.

Updated by [ADR 0040](0040-install-with-a-curl-script.md). `install.sh` installs a release with `curl`, so a first launch needs no **Open Anyway**.

## Context

The feature PRs #6 to #11 ran no checks, so a broken build or a failing test could land on `main`. Reclaim also had no build of the app, no version bump, and no release notes.

`crates/core` has code that builds only on macOS. A Rust release can add clippy lints, and with `-D warnings` a new lint fails the build on a PR that did not touch the code it flags. The version was in three files: `Cargo.toml`, `src-tauri/tauri.conf.json` and `package.json`.

## Decision

Three workflows in `.github/workflows` check and ship Reclaim. `ci.yml` runs the Rust and frontend checks on every PR and on each push to `main`. `release-please.yml` keeps a version PR open. Merging it tags a release, and `release.yml` builds a universal macOS disk image for it and publishes it.

The toolchains are pinned in the repo. The version lives only in `Cargo.toml`. The app is ad-hoc signed and not notarized.

## How it works

`ci.yml`:

- It runs on `push` to `main`, on every `pull_request`, and on `workflow_dispatch`. A newer run on the same PR cancels the older one. Runs for pushes to `main` never cancel each other.
- The `rust` job runs on `macos-26`: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`.
- The `frontend` job runs on `ubuntu-24.04`: `pnpm install --frozen-lockfile`, `pnpm lint`, `pnpm format:check` and `pnpm build`, which runs `tsc` and `vite build`.
- The `check` job needs both and passes only when both pass. The "Protect main" ruleset requires only `check`, so a new job never means editing the ruleset. It runs on `!cancelled()`, so a run that a newer one cancelled reports nothing. A dispatched run also posts its result as the `check` commit status, because GitHub does not count a dispatched run among a PR's required checks.

`release-please.yml`:

- On each push to `main`, `googleapis/release-please-action` opens or updates the version PR from the Conventional Commit titles. `release-please-config.json` sets `release-type: simple`, `bump-minor-pre-major`, `draft: true` and `force-tag-creation: true`. Its `extra-files` bump `$.workspace.package.version` in `Cargo.toml` and the `reclaim` and `reclaim-core` versions in `Cargo.lock`.
- A PR or tag that `GITHUB_TOKEN` makes starts no workflows. So the workflow runs `gh workflow run ci.yml` on the version PR's branch, and `gh workflow run release.yml` on the new tag.

`release.yml`:

- The `build` job runs on `macos-26`. It reads `version` from the `[workspace.package]` table of `Cargo.toml` with `sed`. On a tag, it fails unless the tag is `v<version>`.
- It runs `pnpm tauri build --ci --target universal-apple-darwin --bundles app,dmg -- --locked`. Then it checks that `CFBundleShortVersionString` in the app's `Info.plist` is the version, that `lipo -archs` lists `arm64` and `x86_64`, and that `codesign --verify --deep --strict` passes.
- On a tag, the `publish` job uploads the `.dmg` to the draft release with `gh release upload` and publishes it with `gh release edit --draft=false`. A release that is already published is left alone.
- The workflow also runs on PRs that change what can break the universal build or the disk image: the release workflows and config, `rust-toolchain.toml`, `.node-version`, `package.json`, `pnpm-lock.yaml`, `Cargo.toml`, `Cargo.lock`, `crates/**` and `src-tauri/**`. On a PR it builds and checks, and publishes nothing.

Pins and versions:

- `rust-toolchain.toml` pins Rust `1.100.1` with `clippy` and `rustfmt`. `rustup` reads it in CI and on a developer's Mac.
- `.node-version` pins Node `26.14.0`, and `actions/setup-node` reads it with `node-version-file`. `packageManager` in `package.json` pins pnpm `12.25.1`.
- `tauri.conf.json` has no `version`, so Tauri takes it from `Cargo.toml`. `package.json` is private and has none.
- `bundle.macOS.signingIdentity` is `"-"`, which ad-hoc signs the app. macOS then offers **Open Anyway** instead of saying that the app is damaged.
- `.prettierignore` lists `CHANGELOG.md` and `.release-please-manifest.json`. release-please writes them in a format that Prettier rejects, so before PR #16 `format:check` failed on every version PR.

Two repository settings live outside the repo. GitHub Actions may create and approve pull requests. Without that setting, run 49721361410 failed and no version PR opened. The "Protect main" ruleset (29649156) requires the `check` status.

## Alternatives considered

- **Rust checks on Linux.** Rejected. `crates/core` has macOS-only code.
- **The latest stable Rust.** Rejected. A new Rust release could fail clippy on an unrelated PR.
- **The version in `tauri.conf.json` and `package.json` too.** Rejected. release-please would have to bump three files, and a missed one would ship an app whose version disagrees with its tag.
- **`if: always()` on `check`.** Replaced in PR #16. A run that a newer run cancelled still posted a `failure` status for its commit.
- **Build the release only on tags.** Replaced in PR #16. A dependency bump that broke the universal build would fail only after the release was tagged.
- **Notarization and an updater.** Postponed. Both need Apple and Tauri secrets. The updater landed later, in [ADR 0039](0039-update-in-place-from-github-releases.md).
- **Linux and Windows builds.** Not done. Reclaim is macOS first.

## Consequences

- Every PR waits for a macOS runner for the Rust checks.
- The first time a user opens a downloaded release, macOS blocks it. The user allows it in **System Settings > Privacy & Security**.
- A Rust update is a PR that changes `rust-toolchain.toml`. That PR also runs the release build.
- The version PR gets its `check` from a dispatched CI run.
