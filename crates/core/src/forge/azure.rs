use serde::Deserialize;

use super::{Cli, Forge, PrState, PullRequest, Remote, Repo, pick};

/// Azure DevOps, asked through `az` and its `azure-devops` extension.
pub(crate) struct AzureDevOps;

/// Keeps `az` from installing extensions on its own or printing warnings.
const QUIET: &[(&str, &str)] = &[
    ("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no"),
    ("AZURE_CORE_ONLY_SHOW_ERRORS", "true"),
];

impl Forge for AzureDevOps {
    fn name(&self) -> &'static str {
        "Azure DevOps"
    }

    fn program(&self) -> &'static str {
        "az"
    }

    fn sign_in(&self) -> &'static str {
        "az login"
    }

    /// Reads the repo as organization, project and name from each kind of
    /// Azure DevOps URL. A repo named like its project may leave the
    /// project out.
    fn repo(&self, remote: &Remote) -> Option<Repo> {
        let path: Vec<&str> = remote.path.iter().map(String::as_str).collect();
        let (org, project, name) = match (remote.host.as_str(), path.as_slice()) {
            ("dev.azure.com", [org, project, "_git", name]) => (*org, *project, *name),
            ("dev.azure.com", [org, "_git", name]) => (*org, *name, *name),
            ("ssh.dev.azure.com" | "vs-ssh.visualstudio.com", ["v3", org, project, name]) => {
                (*org, *project, *name)
            }
            (host, path) => {
                let org = host.strip_suffix(".visualstudio.com")?;
                match path {
                    ["DefaultCollection", "_git", name] => (org, *name, *name),
                    [project, "_git", name] | ["DefaultCollection", project, "_git", name] => {
                        (org, *project, *name)
                    }
                    ["_git", name] => (org, *name, *name),
                    _ => return None,
                }
            }
        };
        Some(Repo([org, project, name].map(str::to_owned).to_vec()))
    }

    /// Signed in with `az login`, or with a personal access token in
    /// `AZURE_DEVOPS_EXT_PAT`.
    fn signed_in(&self, cli: &Cli) -> bool {
        cli.has_env("AZURE_DEVOPS_EXT_PAT")
            || cli
                .run(&["account", "show", "--output=none"], QUIET)
                .is_ok()
    }

    fn pull_request(
        &self,
        cli: &Cli,
        repo: &Repo,
        branch: &str,
    ) -> Result<Option<PullRequest>, String> {
        let [org, project, name] = repo.0.as_slice() else {
            return Err("its repo is not an Azure DevOps repo".to_owned());
        };
        let output = cli.run(
            &[
                "repos",
                "pr",
                "list",
                &format!("--organization=https://dev.azure.com/{org}"),
                &format!("--project={project}"),
                &format!("--repository={name}"),
                &format!("--source-branch={branch}"),
                "--status=all",
                "--top=20",
                "--output=json",
            ],
            QUIET,
        )?;
        parse(&output)
    }
}

/// One pull request in `az repos pr list` output.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    pull_request_id: u64,
    status: Status,
    /// Missing on some pull requests, such as very old ones.
    last_merge_source_commit: Option<Commit>,
    /// Set when the branch is in a fork.
    fork_source: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Active,
    Completed,
    Abandoned,
    /// Such as `notSet`, which says nothing about the pull request.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Commit {
    commit_id: String,
}

/// The pull request that decides the branch among those `az` listed,
/// leaving out those from forks and those whose status says nothing.
fn parse(json: &[u8]) -> Result<Option<PullRequest>, String> {
    let listed: Vec<Listed> = serde_json::from_slice(json)
        .map_err(|error| format!("Reclaim cannot read what it printed: {error}"))?;
    Ok(pick(
        listed
            .into_iter()
            .filter(|pr| pr.fork_source.is_none())
            .filter_map(|pr| {
                Some(PullRequest {
                    number: pr.pull_request_id,
                    state: match pr.status {
                        Status::Active => PrState::Open,
                        Status::Completed => PrState::Merged,
                        Status::Abandoned => PrState::Closed,
                        Status::Other => return None,
                    },
                    head: pr.last_merge_source_commit.map(|commit| commit.commit_id),
                })
            }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_organization_project_and_name_from_each_kind_of_url() {
        let repo = |url| {
            AzureDevOps
                .repo(&Remote::parse(url).unwrap())
                .map(|repo| repo.0.join(" | "))
        };
        let table = [
            (
                "https://dev.azure.com/org/project/_git/app",
                "org | project | app",
            ),
            (
                "https://me@dev.azure.com/org/My%20Project/_git/app",
                "org | My Project | app",
            ),
            ("https://dev.azure.com/org/_git/app", "org | app | app"),
            (
                "git@ssh.dev.azure.com:v3/org/project/app",
                "org | project | app",
            ),
            (
                "ssh://git@ssh.dev.azure.com:22/v3/org/project/app",
                "org | project | app",
            ),
            (
                "org@vs-ssh.visualstudio.com:v3/org/project/app",
                "org | project | app",
            ),
            (
                "https://org.visualstudio.com/project/_git/app",
                "org | project | app",
            ),
            (
                "https://org.visualstudio.com/DefaultCollection/project/_git/app",
                "org | project | app",
            ),
            ("https://org.visualstudio.com/_git/app", "org | app | app"),
            (
                "https://org.visualstudio.com/DefaultCollection/_git/app",
                "org | app | app",
            ),
        ];

        for (url, expected) in table {
            assert_eq!(repo(url).as_deref(), Some(expected), "{url}");
        }
        assert_eq!(repo("https://dev.azure.com/org/project"), None);
        assert_eq!(repo("git@github.com:me/app.git"), None);
    }

    #[test]
    fn reads_the_pull_request_of_a_branch_and_skips_forks() {
        let json = br#"[
            {"pullRequestId": 41, "status": "abandoned", "lastMergeSourceCommit": {"commitId": "aaa"}, "forkSource": null},
            {"pullRequestId": 57, "status": "completed", "lastMergeSourceCommit": {"commitId": "bbb"}},
            {"pullRequestId": 60, "status": "active", "lastMergeSourceCommit": {"commitId": "ccc"}, "forkSource": {"name": "refs/heads/x"}},
            {"pullRequestId": 62, "status": "notSet", "lastMergeSourceCommit": {"commitId": "ddd"}}
        ]"#;

        assert_eq!(
            parse(json),
            Ok(Some(PullRequest {
                number: 57,
                state: PrState::Merged,
                head: Some("bbb".into()),
            }))
        );
        assert_eq!(parse(b"[]"), Ok(None));
    }

    #[test]
    fn keeps_a_pull_request_that_does_not_say_its_last_commit() {
        let json = br#"[
            {"pullRequestId": 57, "status": "completed", "lastMergeSourceCommit": {"commitId": "bbb"}},
            {"pullRequestId": 61, "status": "active", "lastMergeSourceCommit": null}
        ]"#;

        assert_eq!(
            parse(json),
            Ok(Some(PullRequest {
                number: 61,
                state: PrState::Open,
                head: None,
            }))
        );
    }
}
