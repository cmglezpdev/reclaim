# 0043. Show a project's languages and frameworks, from the files it commits

## Status

Proposed. Replaces the `Project types` fact of [ADR 0015](0015-detector-design.md). Updates [ADR 0041](0041-project-icons.md): a project without an image shows the logo of its main framework, or else of its main language.

## Context

Each repo, worktree and project had a `Project types` fact, such as `Node, .NET`. It listed the kind of every marker file the search found in the folder or below it: `package.json` meant Node, `*.csproj` meant .NET, `*.xcodeproj` meant Swift. That said which package managers a repo uses, not what it is:

- It named no language. A Node repo could be TypeScript or JavaScript, and Terraform has no marker at all.
- It named no framework. A Next.js app, an Electron app and a NestJS server all showed `Node`.
- It counted what the repo does not keep. An Expo app's `ios` folder, which `expo prebuild` makes and `.gitignore` leaves out, holds an Xcode project, so the app showed Swift. A React Native app's `Gemfile`, kept to install CocoaPods, made it Ruby.

The fact also chose the fallback icon in the UI, so a project with no image showed the logo of whichever marker sorted first.

## Decision

- The `Project types` fact is gone. Each repo, worktree and project gets two facts instead, `Languages` and `Frameworks`, both from the files it has committed.
- **Languages** count files by extension, leaving out files that are not the project's own code: tests, code a tool wrote, other people's code, examples, docs and hidden folders. A language shows when it has at least 1% of the counted files. The most files come first.
- **Frameworks** come from the packages the project depends on, read from its manifests, and from files only a framework has, such as `next.config.ts`. They show in the catalog's order, apps before the sites next to them and sites before what they are built with, so the first one says the most about the project.
- **Runtimes.** When a project has a `package.json` and none of the Node frameworks, Frameworks shows `Node`. The same goes for `.NET` with a `*.csproj` or `*.sln`, and for `Deno` with a `deno.json`. A plain Node server, or a .NET console app, still shows what it runs on.
- **The icon.** The user's choice wins: an image inside the folder, or one of the item's frameworks or languages. Otherwise an image Reclaim finds wins, then the main framework, then the main language. Rust picks it, and `Item.icon` says which.
- Everything about languages and frameworks lives in a new catalog, `crates/core/catalog/stack.toml`, with the icon paths that used to sit on each `[[marker]]`.

## How it works

- **The files.** `Stack::facts` in `crates/core/src/stack.rs` runs `git ls-files -z --cached` in the item's folder. That lists only committed files, so what `.gitignore` leaves out never counts, and a submodule counts as one entry, not as its files. Without git, outside a checkout, or before the first commit with files, it walks the folder instead: breadth first, never through a link, never into a repo inside it, and never into a folder that `projects.toml` skips or calls junk. It stops at 100,000 files.
- **Why committed files only.** `--others` would add the untracked files git keeps, but then git has to walk the whole folder. That took 1 to 2 seconds in `next.js` and `t3code`, against 10 ms for the index. A new file counts once it is committed.
- **Leaving files out.** `[skip] folders` names folders such as `test`, `tests`, `__tests__`, `examples`, `vendor`, `docs`, `dist`, `build` and `.*`. A file under any of them counts for nothing, framework files and manifests included, so a framework's examples in `next.js` do not make it Nuxt. `[skip] names` names files such as `*.test.*`, `*_test.go`, `*.d.ts` and `*.g.cs`, which still count as framework files but not as languages.
- **Patterns.** `NamePattern` now lets `*` stand for any run of characters anywhere in a name, so `*.test.*` and `test_*.py` work. A test checks the edge cases.
- **Manifests.** Reclaim reads at most 200 manifests of at most 512 KB each, and lowercases each package name:
  - `package.json` and `composer.json`: the keys of `dependencies`, `devDependencies`, `peerDependencies`, `optionalDependencies`, `require` and `require-dev`, with `serde_json`.
  - `Cargo.toml`: the keys of `dependencies`, `dev-dependencies`, `build-dependencies` and `workspace.dependencies`, with `toml`.
  - `pyproject.toml`: PEP 621's `project.dependencies`, `project.optional-dependencies` and `dependency-groups`, and Poetry's `tool.poetry` tables. `requirements*.txt`: one requirement a line. A requirement's name is the text before its first character that is not a letter, a digit, `-`, `_` or `.`.
  - `go.mod`: the module paths after `require`, alone or in a block.
  - `Gemfile`: the first quoted string after `gem`.
  - `*.csproj`, `*.fsproj` and `*.vbproj`: each `PackageReference Include="…"` and the project's `Sdk="…"`, so `Microsoft.NET.Sdk.Web` means ASP.NET Core.
  - `pom.xml`: each `<artifactId>` and `<groupId>`. `build.gradle(.kts)`: every quoted string, split at `:`, which covers plugin ids and `group:artifact:version`.
  - `pubspec.yaml`: the names indented by two spaces, such as `flutter` under `dependencies`.
- **The catalog.** Each `[[language]]` has a `name`, its `extensions` and optional `icons`. Each `[[framework]]` has a `name`, `packages` and `files` patterns, an optional `runtime` and optional `icons`. Each `[[runtime]]` has a `name` and its `files`. `[icons] paths` are the icon paths for any project.
- **The icon.** `Item.icon` is an `IconSource`, `{ type: "image", file }` or `{ type: "brand", name }`. `Registry::icon` tries, in order: the choice in `icons.json` while its file is still an image Reclaim may show or its brand is still among the item's frameworks and languages; `Catalog::detect`, which tries the `icons` of each framework, then each language, then `[icons] paths`; the item's first framework; its first language.
- **The choice.** `set_icon(id, choice)` takes an `IconSource` or `null`. A brand must be one of the item's frameworks or languages. `icons.json` keeps the choice as `{ "type": "brand", "name": "Terraform" }`, or `{ "type": "image", "file": "…" }`. A bare string, as earlier versions wrote, still reads as an image.
- **The page.** `src/lib/icons.tsx` maps each language and framework name to its simple-icons logo. simple-icons has no C# or Plasmo logo, so the page draws those two itself; Axum shows Tokio's, and PowerShell a terminal icon. A name with no logo shows the first letters of its words in a rounded square, such as `BT` for Bubble Tea, so every brand has an icon. The picker shows the item's frameworks and languages as buttons above its images. The table's key fact skips Languages and Frameworks, since the row's icon already shows the main one.
- **Projects.** `[[marker]]` still makes a folder outside a repo a `project` item, but its kind no longer becomes a fact. A `*.tf` marker now makes a Terraform folder a project.

## Alternatives considered

- **Keep `Project types` and add languages beside it.** Rejected. Three lists that overlap (`Node`, `TypeScript`, `React`) say the same thing three times.
- **Count bytes, as GitHub does, not files.** Rejected for now. It needs each file's size, which `git ls-files --format='%(objectsize)'` gives but at about 60 times the cost in a large repo. Leaving tests, examples and generated code out fixes most of what counting files gets wrong, and the user can pick the logo.
- **Ask git about ignored folders for each marker the search finds.** Tried first in this PR. It fixed the Expo case, but not the missing languages and frameworks, and `git ls-files` answers both at once.
- **Parse `.gitignore` in Rust.** Rejected. Git's rules are subtle (negation, nested files, the global excludes file), and git already knows them.

## Consequences

- A project's languages and frameworks change only when it commits.
- A monorepo lists every framework its apps use. The first by the catalog's order wins the icon, which may not be the app the user thinks of first. The user can pick another.
- A framework the catalog lacks does not show. Adding one is a few lines in `stack.toml` and one line in `src/lib/icons.tsx` for its logo.
- Discovery runs one more `git ls-files` for each repo and worktree, in parallel, and reads their manifests.
