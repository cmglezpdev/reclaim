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

- `availability` has a default body, so each forge only implements `signed_in`. A Rust trait can carry code in a default method, like a method of an abstract class in TypeScript. It returns `Availability::NotInstalled`, `SignedOut` or `Ready(Cli)`. `Ready` is the only place a `Cli` comes from, and `pull_request` needs a `&Cli`, so code cannot ask a forge whose tool is missing.
- `Cli::run` runs the tool through `user_command` and `process::run` with no input and a 20 s limit (`TIME_LIMIT`). With no input, the tool cannot ask the user anything. A failure returns the exit status and the last 300 characters of the tool's error output.
- `PullRequest` holds `number`, `state` (`Open`, `Merged` or `Closed`) and `head: Option<String>`, the last commit of its branch. `head` is an `Option` because Azure DevOps does not always say it.
- `pick` chooses among the pull requests found: an open one if any, since work on the branch goes on, or else the one with the highest number.

Choosing what to ask (`local` in `crates/core/src/verdict.rs`):

- `git ls-remote --get-url` with no remote name gives the URL of the remote the branch tracks, or of `origin`. It talks to no one.
- The branch is the one `git push` sends this branch to: `git for-each-ref --format=%(push:remoteref) refs/heads/<branch>`, without its `refs/heads/` start. When git cannot say, as for a branch with no upstream, Reclaim uses the local branch name.

Parsing remotes (`Remote::parse`):

- `scheme://user@host:port/path` and the scp form `user@host:path` both work. `file://` URLs and local folders return `None`. A text whose part before the first `:` holds a `/` is a folder, not the scp form.
- The host is lowercased. A host that is empty or starts with `-` returns `None`, so it can never reach `ssh -G` as an option.
- Path names are percent-decoded, and a last `.git` is dropped.
- `ssh` is true for a scheme that contains `ssh`, such as `ssh` or `git+ssh`, and for the scp form.

Finding the forge (`forge::locate`):

1. Parse the URL, then ask each forge's `repo` whether the remote is its own. A URL that does not parse fails with "Its branch has no remote on a forge".
2. When none claims it and the remote uses SSH, run `ssh -G <host>` and read its `hostname` line. Then ask the forges again with that host.
3. When no forge claims it, the verdict check says "Its remote is on <host>, and Reclaim can only check pull requests on GitHub or Azure DevOps".

GitHub (`forge/github.rs`):

- `repo` accepts host `github.com`, or `ssh.github.com`, which GitHub serves SSH from on port 443. The path must be exactly `[owner, name]`. `match remote.path.as_slice() { [owner, name] => ... }` is a slice pattern: it checks the length and names both parts in one step.
- `signed_in` runs `gh auth status --active --hostname github.com`. Without `--active`, any other account on github.com with a sign-in problem makes the command fail.
- `pull_request` runs `gh pr list --repo github.com/<owner>/<name> --head=<branch> --state=all --limit=20 --json=number,state,headRefOid,isCrossRepository`. The host is part of `--repo`, so `GH_HOST` cannot send the question to another server. It drops pull requests with `isCrossRepository`, which come from forks.
- `gh` runs with `GH_PROMPT_DISABLED=1` and `GH_NO_UPDATE_NOTIFIER=1`.

Azure DevOps (`forge/azure.rs`):

- `repo` reads organization, project and name from each URL form:
  - `dev.azure.com/<org>/<project>/_git/<name>` and `dev.azure.com/<org>/_git/<name>`.
  - `ssh.dev.azure.com` or `vs-ssh.visualstudio.com` with `v3/<org>/<project>/<name>`.
  - `<org>.visualstudio.com` with `<project>/_git/<name>`, `DefaultCollection/<project>/_git/<name>`, `DefaultCollection/_git/<name>` or `_git/<name>`.
- A repo named like its project may leave the project out. The `DefaultCollection/_git/<name>` arm comes before `<project>/_git/<name>`, because Rust tries match arms in order, so `DefaultCollection` is never read as the project.
- `signed_in` is true when the user's environment sets `AZURE_DEVOPS_EXT_PAT`, or when `az account show --output=none` succeeds. The sign-in hint is `az login`.
- `pull_request` runs `az repos pr list --organization=https://dev.azure.com/<org> --project=<project> --repository=<name> --source-branch=<branch> --status=all --top=20 --output=json`.
  - It drops pull requests with a `forkSource`.
  - It maps `active` to open, `completed` to merged and `abandoned` to closed. It skips a pull request with any other status, such as `notSet`, which says nothing about it. One such pull request no longer breaks the whole list.
  - `lastMergeSourceCommit.commitId` is the head commit. A pull request without one is kept with no head, so an open one still wins over an older merged one.
- `az` runs with `AZURE_EXTENSION_USE_DYNAMIC_INSTALL=no`, so it never installs an extension on its own, and `AZURE_CORE_ONLY_SHOW_ERRORS=true`.

## Alternatives considered

- **`matches(url) -> bool` on each forge, as the architecture proposal sketched.** Replaced by `repo(&Remote) -> Option<Repo>`. The URL is parsed once, and each forge reads the repo shape it needs.
- **Call the forges' web APIs directly.** Rejected. Reclaim would need to store and refresh tokens. `gh` and `az` already hold the user's session.
- **Ask with the name of the upstream branch.** Rejected in PR #11. A worktree made with `git worktree add -b feat <path> origin/main` tracks `main` until it is pushed, so Reclaim would ask about `main`'s pull requests. The branch `git push` sends to is the right one. The ancestry check in [ADR 0024](0024-safe-to-delete-verdict.md) catches a wrong match.
- **Ask with the local branch name only.** Not chosen. A branch can be pushed under another name. The local name stays the fallback when git cannot say where a push goes.

## Consequences

- GitHub means `github.com` only, not GitHub Enterprise. `--active` needs `gh` 2.40 or newer.
- An Azure DevOps token saved only with `az devops login` is not detected. Those worktrees show as unknown, with the sign-in hint.
- Without the `azure-devops` extension, `az repos` fails, and the check shows `az`'s own error.
- When `origin` is a fork, or the tracked and push remotes differ, pull requests on the upstream repo are not found. The verdict stays not safe or unknown, which keeps the worktree.
- `ssh -G` runs once per worktree, not once per host. It only reads the SSH settings, and only for hosts no forge knows.
- On the test Mac, in the first version of PR #11, `gh auth status` and `gh pr list` took about 0.7 s each, and `az repos pr list` about 1.2 s.
- A new forge is one more implementation added to `forge::builtin()`.
