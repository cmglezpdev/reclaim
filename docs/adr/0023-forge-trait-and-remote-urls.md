# 0023. Ask forges through their CLIs behind a `Forge` trait, and parse remote URLs in Rust

## Status

Accepted. Landed in PR #11 (CMG-132).

## Context

Whether a worktree is safe to delete depends on its pull request: was its branch merged? That answer lives on the forge that hosts the repo, such as GitHub or Azure DevOps. Each forge has its own URL forms, its own API and its own sign-in. More forges, such as GitLab, Bitbucket or Gitea, may come later. SSH remotes add one more problem: a remote such as `git@work:team/app.git` names a host alias from `~/.ssh/config`, not the real host.

## Decision

- A `Forge` trait in `crates/core/src/forge/mod.rs` hides each forge. `GitHub` and `AzureDevOps` implement it.
- Reclaim asks each forge through its own command-line tool, `gh` or `az`, with the user's existing session. It stores no token.
- `Remote::parse` takes a remote URL apart in pure Rust. When no forge knows an SSH host, `ssh -G <host>` resolves the alias. It reads the SSH settings and connects to nothing.

## How it works

The trait:

```rust
pub(crate) trait Forge: Send + Sync {
	fn name(&self) -> &'static str;
	fn program(&self) -> &'static str;
	fn sign_in(&self) -> &'static str;
	fn repo(&self, remote: &Remote) -> Option<Repo>;
	fn signed_in(&self, cli: &Cli) -> bool;
	fn pull_request(&self, cli: &Cli, repo: &Repo, branch: &str)
		-> Result<Option<PullRequest>, String>;
	fn availability<'a>(&self, platform: &'a dyn Platform) -> Availability<'a> { ... }
}
```

- `availability` has a default body, so each forge only implements `signed_in`. It returns `Availability::NotInstalled`, `SignedOut` or `Ready(Cli)`. `Ready` is the only place a `Cli` comes from, and `pull_request` needs a `&Cli`, so code cannot ask a forge whose tool is missing.
- `Cli::run` runs the tool through `user_command` and `process::run` with no input and a 20 s limit (`TIME_LIMIT`).
- `pick` chooses among the pull requests found: an open one if any, since work on the branch goes on, or else the one with the highest number.

Parsing remotes (`Remote::parse`):

- `scheme://user@host:port/path` and the scp form `user@host:path` both work. `file://` URLs and local folders return `None`.
- The host is lowercased. Path names are percent-decoded, and a last `.git` is dropped.
- `ssh` is true for an `ssh` scheme and for the scp form.

Finding the forge (`forge::locate`):

1. Parse the URL, then ask each forge's `repo` whether the remote is its own.
2. When none claims it and the remote uses SSH, run `ssh -G <host>` and read its `hostname` line. Then ask the forges again with that host.

GitHub (`forge/github.rs`):

- `repo` accepts host `github.com` with a path of exactly `[owner, name]`.
- `signed_in` runs `gh auth status --hostname github.com`.
- `pull_request` runs `gh pr list --repo <owner/name> --head=<branch> --state=all --limit=20 --json=number,state,headRefOid,isCrossRepository`. It drops pull requests with `isCrossRepository`, which come from forks.
- `gh` runs with `GH_PROMPT_DISABLED=1` and `GH_NO_UPDATE_NOTIFIER=1`.

Azure DevOps (`forge/azure.rs`):

- `repo` reads organization, project and name from each URL form: `dev.azure.com/<org>/<project>/_git/<name>`, `dev.azure.com/<org>/_git/<name>`, `ssh.dev.azure.com` or `vs-ssh.visualstudio.com` with `v3/<org>/<project>/<name>`, and `<org>.visualstudio.com` with or without `DefaultCollection`. A repo named like its project may leave the project out.
- `signed_in` is true when the user's environment sets `AZURE_DEVOPS_EXT_PAT`, or when `az account show --output=none` succeeds.
- `pull_request` runs `az repos pr list --organization=https://dev.azure.com/<org> --project=<project> --repository=<name> --source-branch=<branch> --status=all --top=20 --output=json`. It drops pull requests with a `forkSource`. `lastMergeSourceCommit.commitId` is the head commit.
- `az` runs with `AZURE_EXTENSION_USE_DYNAMIC_INSTALL=no`, so it never installs an extension on its own, and `AZURE_CORE_ONLY_SHOW_ERRORS=true`.

## Alternatives considered

- **`matches(url) -> bool` on each forge, as the architecture proposal sketched.** Replaced by `repo(&Remote) -> Option<Repo>`. The URL is parsed once, and each forge reads the repo shape it needs.
- **Call the forges' web APIs directly.** Rejected. Reclaim would need to store and refresh tokens. `gh` and `az` already hold the user's session.
- **Ask with the name of the upstream branch.** Rejected. Many worktrees track their base branch, such as `origin/main`, until they are pushed. The local branch name is used, and the ancestry check in [ADR 0024](0024-safe-to-delete-verdict.md) catches a wrong match.

## Consequences

- GitHub means `github.com` only, not GitHub Enterprise.
- An Azure DevOps token saved only with `az devops login` is not detected. Those worktrees show as unknown, with the sign-in hint.
- When `origin` is a fork, pull requests on the upstream repo are not found.
- On the test Mac, `gh auth status` and `gh pr list` took about 0.7 s each, and `az repos pr list` about 1.2 s (PR #11).
- A new forge is one more implementation added to `forge::builtin()`.
