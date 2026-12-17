use serde::Deserialize;

use super::{Cli, Forge, PrState, PullRequest, Remote, Repo, pick};

/// GitHub, asked through `gh`.
pub(crate) struct GitHub;

/// Keeps `gh` from asking anything or checking for updates.
const QUIET: &[(&str, &str)] = &[("GH_PROMPT_DISABLED", "1"), ("GH_NO_UPDATE_NOTIFIER", "1")];

impl Forge for GitHub {
    fn name(&self) -> &'static str {
        "GitHub"
    }

    fn program(&self) -> &'static str {
        "gh"
    }

    fn sign_in(&self) -> &'static str {
        "gh auth login"
    }

    /// Reads owner and name from a remote on github.com, or on the host
    /// GitHub serves SSH from on port 443.
    fn repo(&self, remote: &Remote) -> Option<Repo> {
        let host = remote.host.as_str();
        match remote.path.as_slice() {
            [owner, name] if host == "github.com" || host == "ssh.github.com" => {
                Some(Repo(vec![owner.clone(), name.clone()]))
            }
            _ => None,
        }
    }

    /// Asks about the account `gh` uses, since any other account on
    /// github.com with a sign-in problem makes `gh auth status` fail.
    fn signed_in(&self, cli: &Cli) -> bool {
        cli.run(
            &["auth", "status", "--active", "--hostname", "github.com"],
            QUIET,
        )
        .is_ok()
    }

    fn pull_request(
        &self,
        cli: &Cli,
        repo: &Repo,
        branch: &str,
    ) -> Result<Option<PullRequest>, String> {
        let output = cli.run(
            &[
                "pr",
                "list",
                // With its host, so `GH_HOST` cannot send it elsewhere.
                "--repo",
                &format!("github.com/{}", repo.0.join("/")),
                &format!("--head={branch}"),
                "--state=all",
                "--limit=20",
                "--json=number,state,headRefOid,isCrossRepository",
            ],
            QUIET,
        )?;
        parse(&output)
    }
}

/// One pull request in `gh pr list --json` output.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    number: u64,
    state: State,
    head_ref_oid: String,
    is_cross_repository: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "UPPERCASE")]
enum State {
    Open,
    Merged,
    Closed,
}

/// The pull request that decides the branch among those `gh` listed,
/// leaving out those from forks.
fn parse(json: &[u8]) -> Result<Option<PullRequest>, String> {
    let listed: Vec<Listed> = serde_json::from_slice(json)
        .map_err(|error| format!("Reclaim cannot read what it printed: {error}"))?;
    Ok(pick(
        listed
            .into_iter()
            .filter(|pr| !pr.is_cross_repository)
            .map(|pr| PullRequest {
                number: pr.number,
                state: match pr.state {
                    State::Open => PrState::Open,
                    State::Merged => PrState::Merged,
                    State::Closed => PrState::Closed,
                },
                head: Some(pr.head_ref_oid),
            }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_only_owner_and_name_paths_on_github_com() {
        let repo = |url| GitHub.repo(&Remote::parse(url).unwrap());

        assert_eq!(
            repo("git@github.com:me/app.git"),
            Some(Repo(vec!["me".into(), "app".into()]))
        );
        assert_eq!(
            repo("ssh://git@ssh.github.com:443/me/app.git"),
            Some(Repo(vec!["me".into(), "app".into()]))
        );
        assert_eq!(repo("https://github.com/me"), None);
        assert_eq!(repo("https://gitlab.com/me/app"), None);
    }

    #[test]
    fn reads_the_pull_request_of_a_branch_and_skips_forks() {
        let json = br#"[
            {"number": 12, "state": "MERGED", "headRefOid": "abc", "isCrossRepository": false},
            {"number": 30, "state": "OPEN", "headRefOid": "def", "isCrossRepository": true}
        ]"#;

        assert_eq!(
            parse(json),
            Ok(Some(PullRequest {
                number: 12,
                state: PrState::Merged,
                head: Some("abc".into()),
            }))
        );
        assert_eq!(parse(b"[]"), Ok(None));
        assert!(parse(b"gh: not json").is_err());
    }
}
