//! Forges: where a repo's remote lives, and how to ask it about the pull
//! request of a branch.

mod azure;
mod github;

use std::ffi::OsStr;
use std::path::PathBuf;
use std::time::Duration;

pub(crate) use azure::AzureDevOps;
pub(crate) use github::GitHub;

use crate::tool::{tail, user_command};
use crate::{Platform, ToolCommand, process};

/// The longest one question to a forge's tool may take before Reclaim stops it.
const TIME_LIMIT: Duration = Duration::from_secs(20);

/// A forge, such as GitHub, that Reclaim asks through its command-line tool.
///
/// GitLab, Bitbucket or Gitea would each be one more implementation.
pub(crate) trait Forge: Send + Sync {
    /// Its name, such as `GitHub`.
    fn name(&self) -> &'static str;
    /// The program of its tool, such as `gh`.
    fn program(&self) -> &'static str;
    /// The command that signs its tool in, such as `gh auth login`.
    fn sign_in(&self) -> &'static str;
    /// The repo a remote points to, if the remote is on this forge.
    fn repo(&self, remote: &Remote) -> Option<Repo>;
    /// Whether the tool has a session it can ask with.
    fn signed_in(&self, cli: &Cli) -> bool;
    /// The pull request whose head is `branch` in `repo`, if there is one.
    /// Branches of other people's forks with the same name do not count.
    fn pull_request(
        &self,
        cli: &Cli,
        repo: &Repo,
        branch: &str,
    ) -> Result<Option<PullRequest>, String>;

    /// Whether Reclaim can ask this forge: its tool is installed and signed in.
    fn availability<'a>(&self, platform: &'a dyn Platform) -> Availability<'a> {
        let Some(cli) = Cli::find(self.program(), platform) else {
            return Availability::NotInstalled;
        };
        if self.signed_in(&cli) {
            Availability::Ready(cli)
        } else {
            Availability::SignedOut
        }
    }
}

/// The forges Reclaim knows.
pub(crate) fn builtin() -> Vec<Box<dyn Forge>> {
    vec![Box::new(GitHub), Box::new(AzureDevOps)]
}

/// Whether Reclaim can ask a forge, and the tool to ask it with if it can.
pub(crate) enum Availability<'a> {
    Ready(Cli<'a>),
    NotInstalled,
    SignedOut,
}

/// A forge's command-line tool, found in the user's `PATH`.
pub(crate) struct Cli<'a> {
    executable: PathBuf,
    platform: &'a dyn Platform,
}

impl<'a> Cli<'a> {
    pub(crate) fn find(program: &str, platform: &'a dyn Platform) -> Option<Self> {
        let command = ToolCommand::try_from(vec![program.to_owned()]).ok()?;
        Some(Self {
            executable: command.find(platform)?,
            platform,
        })
    }

    /// Runs the tool with `args` and the extra `env`, and returns what it
    /// printed, or why it failed. It gets no input, so it cannot ask the
    /// user anything, and it is stopped after [`TIME_LIMIT`].
    pub(crate) fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Result<Vec<u8>, String> {
        let mut command = user_command(&self.executable, self.platform);
        command.args(args).envs(env.iter().copied());
        let finished = process::run(&mut command, TIME_LIMIT)
            .map_err(|error| format!("it did not finish: {error}"))?;
        if finished.status.success() {
            return Ok(finished.stdout);
        }
        let stderr = String::from_utf8_lossy(&finished.stderr);
        Err(format!(
            "it failed with {}. {}",
            finished.status,
            tail(stderr.trim(), 300)
        ))
    }

    /// Whether the user's environment sets `name`.
    pub(crate) fn has_env(&self, name: &str) -> bool {
        self.platform.user_env().contains_key(OsStr::new(name))
    }
}

/// Where a repo lives on its forge, such as `["me", "app"]` on GitHub. Each
/// forge reads its own repos.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Repo(pub Vec<String>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrState {
    Open,
    Merged,
    /// Closed without merging.
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PullRequest {
    pub number: u64,
    pub state: PrState,
    /// The last commit of its branch, which is what was merged, if the
    /// forge says.
    pub head: Option<String>,
}

/// The pull request that decides what happened to a branch: an open one if
/// there is any, since work on the branch goes on, or else the newest.
pub(crate) fn pick(found: impl IntoIterator<Item = PullRequest>) -> Option<PullRequest> {
    found
        .into_iter()
        .max_by_key(|pr| (pr.state == PrState::Open, pr.number))
}

/// A remote URL taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Remote {
    /// The host, lowercase, such as `github.com`.
    pub host: String,
    /// The names in the path, decoded, without a last `.git`, such as
    /// `["me", "app"]`.
    pub path: Vec<String>,
    /// Whether git reaches it over SSH, where the host may be a name the
    /// user's SSH settings give to another host.
    pub ssh: bool,
}

impl Remote {
    /// Takes apart `scheme://user@host:port/path` and `user@host:path`.
    /// `None` for a folder on this computer.
    pub(crate) fn parse(url: &str) -> Option<Self> {
        let (authority, path, ssh) = match url.split_once("://") {
            Some(("file", _)) => return None,
            Some((scheme, rest)) => {
                let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
                (authority, path, scheme.contains("ssh"))
            }
            None => {
                let (authority, path) = url.split_once(':')?;
                if authority.contains('/') {
                    return None;
                }
                (authority, path, true)
            }
        };
        let host = authority.rsplit('@').next()?.split(':').next()?;
        if host.is_empty() || host.starts_with('-') {
            return None;
        }
        let mut path: Vec<String> = path
            .split('/')
            .filter(|name| !name.is_empty())
            .map(decode)
            .collect();
        if let Some(last) = path.last_mut()
            && let Some(name) = last.strip_suffix(".git")
        {
            *last = name.to_owned();
        }
        Some(Self {
            host: host.to_ascii_lowercase(),
            path,
            ssh,
        })
    }
}

/// `name` with each `%XX` turned into the byte it stands for, such as `%20`
/// into a space.
fn decode(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = name
            .get(at + 1..at + 3)
            .filter(|hex| bytes[at] == b'%' && hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The forge that `url` is on, and the repo there.
///
/// An SSH remote may name its host with a name from the user's SSH settings,
/// such as `work-github`, so when no forge knows the host, `ssh -G` says
/// which host the name stands for. It reads the settings and connects to
/// nothing. Fails with why Reclaim cannot ask any forge.
pub(crate) fn locate(
    forges: &[Box<dyn Forge>],
    platform: &dyn Platform,
    url: &str,
) -> Result<(usize, Repo), String> {
    let mut remote = Remote::parse(url).ok_or("Its branch has no remote on a forge")?;
    let find = |remote: &Remote| {
        forges
            .iter()
            .enumerate()
            .find_map(|(index, forge)| Some((index, forge.repo(remote)?)))
    };
    if let Some(found) = find(&remote) {
        return Ok(found);
    }
    let names = forges
        .iter()
        .map(|forge| forge.name())
        .collect::<Vec<_>>()
        .join(" or ");
    let unknown = format!(
        "Its remote is on {}, and Reclaim can only check pull requests on {names}",
        remote.host
    );
    if !remote.ssh {
        return Err(unknown);
    }
    remote.host = Cli::find("ssh", platform)
        .and_then(|ssh| ssh.run(&["-G", &remote.host], &[]).ok())
        .and_then(|settings| ssh_host(&String::from_utf8_lossy(&settings)))
        .ok_or(unknown.clone())?;
    find(&remote).ok_or(unknown)
}

/// The real host in `ssh -G` output, from its `hostname` line.
fn ssh_host(settings: &str) -> Option<String> {
    settings
        .lines()
        .find_map(|line| line.strip_prefix("hostname "))
        .map(|host| host.trim().to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::fake::FakePlatform;

    fn remote(url: &str) -> Option<(String, Vec<String>, bool)> {
        Remote::parse(url).map(|remote| (remote.host, remote.path, remote.ssh))
    }

    fn parts(host: &str, path: &[&str], ssh: bool) -> Option<(String, Vec<String>, bool)> {
        Some((
            host.to_owned(),
            path.iter().map(|name| name.to_string()).collect(),
            ssh,
        ))
    }

    #[test]
    fn takes_apart_each_kind_of_remote_url() {
        let table = [
            (
                "git@github.com:me/app.git",
                parts("github.com", &["me", "app"], true),
            ),
            (
                "org-1@github.com:cursor/plugins.git",
                parts("github.com", &["cursor", "plugins"], true),
            ),
            (
                "https://github.com/me/app",
                parts("github.com", &["me", "app"], false),
            ),
            (
                "https://GitHub.com/me/app.git/",
                parts("github.com", &["me", "app"], false),
            ),
            (
                "ssh://git@github.com:22/me/app.git",
                parts("github.com", &["me", "app"], true),
            ),
            (
                "https://me@dev.azure.com/org/My%20Project/_git/app",
                parts(
                    "dev.azure.com",
                    &["org", "My Project", "_git", "app"],
                    false,
                ),
            ),
            (
                "git@ssh.dev.azure.com:v3/org/project/app",
                parts("ssh.dev.azure.com", &["v3", "org", "project", "app"], true),
            ),
            (
                "git@work-azure:v3/org/Hero%20Digital/app",
                parts("work-azure", &["v3", "org", "Hero Digital", "app"], true),
            ),
            ("/Users/me/backup/app.git", None),
            ("../app.git", None),
            ("file:///Users/me/app.git", None),
            ("origin", None),
            ("-oProxyCommand=x:me/app", None),
        ];

        for (url, expected) in table {
            assert_eq!(remote(url), expected, "{url}");
        }
    }

    #[test]
    fn decodes_percent_escapes_and_keeps_anything_else() {
        assert_eq!(decode("Hero%20Digital"), "Hero Digital");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz%4"), "%zz%4");
        assert_eq!(decode("caf%C3%A9"), "café");
    }

    #[test]
    fn prefers_an_open_pull_request_and_then_the_newest() {
        let pr = |number, state| PullRequest {
            number,
            state,
            head: None,
        };

        assert_eq!(pick([]), None);
        assert_eq!(
            pick([pr(3, PrState::Merged), pr(5, PrState::Closed)]),
            Some(pr(5, PrState::Closed))
        );
        assert_eq!(
            pick([pr(9, PrState::Merged), pr(4, PrState::Open)]),
            Some(pr(4, PrState::Open))
        );
    }

    #[test]
    fn reads_the_real_host_from_ssh_settings() {
        let settings = "user git\nhostname ssh.dev.azure.com\nport 22\n";

        assert_eq!(ssh_host(settings), Some("ssh.dev.azure.com".to_owned()));
        assert_eq!(ssh_host("user git\n"), None);
    }

    #[test]
    fn finds_the_forge_of_a_remote_and_says_why_when_none_has_it() {
        let platform = FakePlatform::new();
        platform.install_tool(
            "ssh",
            r#"[ "$2" = work-github ] && echo "hostname github.com""#,
        );
        let forges = builtin();
        let locate = |url| locate(&forges, &platform, url);

        assert_eq!(
            locate("git@github.com:me/app.git"),
            Ok((0, Repo(vec!["me".into(), "app".into()])))
        );
        assert_eq!(
            locate("git@ssh.dev.azure.com:v3/org/project/app"),
            Ok((1, Repo(vec!["org".into(), "project".into(), "app".into()])))
        );
        assert_eq!(
            locate("git@work-github:me/app.git"),
            Ok((0, Repo(vec!["me".into(), "app".into()])))
        );
        assert_eq!(
            locate("https://gitlab.com/me/app.git"),
            Err("Its remote is on gitlab.com, and Reclaim can only check pull requests on GitHub or Azure DevOps".to_owned())
        );
        assert_eq!(
            locate("/Users/me/app.git"),
            Err("Its branch has no remote on a forge".to_owned())
        );
    }
}
