# 0043. A project type counts only from a folder its repo keeps, and a Gemfile alone is not Ruby

## Status

Proposed. Refines the `Project types` fact of [ADR 0015](0015-detector-design.md).

## Context

A repo's `Project types` fact lists the kind of every marker the search finds in its folder and below it, such as `package.json` for Node or `*.xcodeproj` for Swift. Two kinds of folder made that list wrong:

- **Folders a tool makes.** An Expo app runs `expo prebuild`, which writes a native `ios` folder with an Xcode project, and the app's `.gitignore` leaves it out. The app is written in TypeScript, yet the fact said `Node, Swift`.
- **A Gemfile kept for a tool.** React Native and iOS apps keep a `Gemfile` to install CocoaPods or fastlane. Such an app showed `Ruby`.

The markers still say something true when the folder is the user's own: a React Native app that commits its `ios` folder does hold Swift or Objective-C code. Only what the repo does not keep, and files kept only for a tool, should not count.

## Decision

- A marker found in a folder that the item's `.gitignore` files leave out does not count toward the item's `Project types`.
- Ruby's markers are `*.gemspec`, `config.ru` and `Rakefile`, not `Gemfile`. A gem has a `.gemspec`, a Rails or Rack app a `config.ru`, and most Ruby projects a `Rakefile`.

## How it works

- `resolve` in `crates/core/src/discover.rs` keeps each kind with the folder whose marker gave it away, a `Kind { name, folder }`, instead of a bare name.
- After the search, `add_kinds` makes the `Project types` fact of each item. It lists the folders below the item's own that gave a kind, and asks git which of them the repo ignores with one `git -c core.quotePath=false check-ignore -- <folders>` (`git::ignores`). `check-ignore` also answers for a folder inside an ignored one, such as `ios/build/generated` when `/ios` is ignored. A kind stays if any of its folders is kept.
- A marker in the item's own folder always counts, so git is asked only when a kind comes from deeper down.
- Without git, outside a checkout, or when git fails, every kind counts, as before.

## Alternatives considered

- **Skip `ios` and `android` by name.** Rejected. A React Native app that commits them does hold native code, and other tools make other folders.
- **Read `package.json` to call the app React Native or Expo.** Rejected for now. It reads a file's contents where the markers only look at names, and it adds framework types next to the language types.
- **Parse `.gitignore` in Rust during the search.** Rejected. Git's rules are subtle (negation, nested files, the global excludes file), and the search would pay for them in every folder. Asking git once per repo, about a few folders, costs little.

## Consequences

- A project that uses only a `Gemfile`, such as a small Jekyll site, no longer shows Ruby.
- Discovery runs one more git command for each repo or worktree whose kinds come from below its own folder.
