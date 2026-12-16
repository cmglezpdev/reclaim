use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::tool::user_command;
use crate::{Fact, FactValue, Platform, ToolCommand, process};

/// The longest one git command may take before Reclaim stops it.
const GIT_TIME_LIMIT: Duration = Duration::from_secs(10);

/// The user's `git`, which Reclaim only asks questions that change nothing.
pub(crate) struct Git<'a> {
    executable: PathBuf,
    platform: &'a dyn Platform,
}

/// What git answered: what it printed, or that it said no.
enum Answer {
    Yes(String),
    No,
}

impl<'a> Git<'a> {
    /// The user's `git`, if it is in their `PATH`.
    pub(crate) fn find(platform: &'a dyn Platform) -> Option<Self> {
        let git = ToolCommand::try_from(vec!["git".to_owned()]).expect("git is a program name");
        Some(Self {
            executable: git.find(platform)?,
            platform,
        })
    }

    /// Runs git in the checkout at `path`. `None` if git failed or took too long.
    ///
    /// Exit code 1 is git's way to say "no" to a question, such as "is there a
    /// remote?". `--no-optional-locks` keeps git from writing anything.
    fn ask(&self, path: &Path, args: &[&str]) -> Option<Answer> {
        let finished = process::run(
            user_command(&self.executable, self.platform)
                .arg("-C")
                .arg(path)
                .arg("--no-optional-locks")
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0"),
            GIT_TIME_LIMIT,
        )
        .ok()?;
        match finished.status.code() {
            Some(0) => Some(Answer::Yes(
                String::from_utf8_lossy(&finished.stdout).trim().to_owned(),
            )),
            Some(1) => Some(Answer::No),
            _ => None,
        }
    }
}

/// The newest commit on any local branch, the remotes and the current branch
/// of the checkout at `path`.
///
/// Each fact is "Unknown" when git is missing or cannot answer.
pub(crate) fn facts(git: Option<&Git>, path: &Path) -> Vec<Fact> {
    let ask = |args: &[&str]| git.and_then(|git| git.ask(path, args));
    let last_commit = match ask(&["log", "-1", "--format=%cs", "--branches"]) {
        Some(Answer::Yes(date)) if !date.is_empty() => date,
        Some(Answer::Yes(_)) => "No commits yet".to_owned(),
        _ => UNKNOWN.to_owned(),
    };
    let remote = match ask(&["config", "--get-regexp", r"^remote\..*\.url$"]) {
        Some(Answer::Yes(lines)) => remote_hosts(&lines),
        Some(Answer::No) => "None, its history is only on this computer".to_owned(),
        None => UNKNOWN.to_owned(),
    };
    let branch = match ask(&["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        Some(Answer::Yes(branch)) => branch,
        Some(Answer::No) => "None, a commit is checked out".to_owned(),
        None => UNKNOWN.to_owned(),
    };
    [
        ("Last commit", last_commit),
        ("Remote", remote),
        ("Branch", branch),
    ]
    .into_iter()
    .map(|(label, value)| Fact {
        label: label.to_owned(),
        value: FactValue::Text(value),
    })
    .collect()
}

const UNKNOWN: &str = "Unknown";

/// The hosts of the remote URLs in `git config --get-regexp` output, each once.
fn remote_hosts(lines: &str) -> String {
    let mut hosts: Vec<&str> = Vec::new();
    for (_, url) in lines.lines().filter_map(|line| line.split_once(' ')) {
        let host = host(url.trim()).unwrap_or("a local folder");
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts.join(", ")
}

/// The host in a remote URL, such as `github.com`, or `None` for a folder.
///
/// Remotes come as `scheme://user@host:port/path`, as `user@host:path`, or as
/// a path on this computer.
fn host(url: &str) -> Option<&str> {
    let authority = match url.split_once("://") {
        Some((_, rest)) => rest.split('/').next()?,
        None => {
            let (authority, _) = url.split_once(':')?;
            if authority.contains('/') {
                return None;
            }
            authority
        }
    };
    let host = authority.rsplit('@').next()?;
    let host = host.split(':').next()?;
    (!host.is_empty()).then_some(host)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::process::Command;

    use tempfile::TempDir;

    use super::*;
    use crate::platform::fake::FakePlatform;

    fn values(facts: &[Fact]) -> Vec<(&str, &str)> {
        facts
            .iter()
            .map(|fact| match &fact.value {
                FactValue::Text(text) => (fact.label.as_str(), text.as_str()),
                FactValue::Bytes(_) => panic!("git facts are text"),
            })
            .collect()
    }

    /// A platform whose `PATH` holds the real `git`.
    fn platform_with_git() -> FakePlatform {
        let mut platform = FakePlatform::new();
        let path = std::env::var_os("PATH").unwrap();
        platform.env.insert("PATH".into(), path);
        platform
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .env("GIT_COMMITTER_DATE", "2026-11-02T10:00:00Z")
            .env("GIT_AUTHOR_DATE", "2026-11-02T10:00:00Z")
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "git {args:?}");
    }

    #[test]
    fn reads_the_last_commit_remote_and_branch_of_a_repo() {
        let platform = platform_with_git();
        let repo = TempDir::new().unwrap();
        git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
        fs::write(repo.path().join("a"), "a").unwrap();
        git(repo.path(), &["add", "a"]);
        git(repo.path(), &["commit", "--quiet", "-m", "first"]);
        git(
            repo.path(),
            &["remote", "add", "origin", "git@github.com:me/app.git"],
        );
        git(
            repo.path(),
            &["remote", "add", "mirror", "https://dev.azure.com/me/app"],
        );

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert_eq!(
            values(&facts),
            [
                ("Last commit", "2026-11-02"),
                ("Remote", "github.com, dev.azure.com"),
                ("Branch", "main"),
            ]
        );
    }

    #[test]
    fn says_when_a_new_repo_has_no_commits_and_no_remote() {
        let platform = platform_with_git();
        let repo = TempDir::new().unwrap();
        git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert_eq!(
            values(&facts),
            [
                ("Last commit", "No commits yet"),
                ("Remote", "None, its history is only on this computer"),
                ("Branch", "main"),
            ]
        );
    }

    #[test]
    fn every_fact_is_unknown_without_git() {
        let platform = FakePlatform::new();
        let repo = TempDir::new().unwrap();

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert!(values(&facts).iter().all(|(_, value)| *value == UNKNOWN));
    }

    #[test]
    fn finds_the_host_of_each_kind_of_remote_url() {
        assert_eq!(host("git@github.com:me/app.git"), Some("github.com"));
        assert_eq!(host("https://github.com/me/app"), Some("github.com"));
        assert_eq!(
            host("ssh://git@ssh.dev.azure.com:22/v3/me/app"),
            Some("ssh.dev.azure.com")
        );
        assert_eq!(
            host("https://me@dev.azure.com/me/app"),
            Some("dev.azure.com")
        );
        assert_eq!(host("/Users/me/backup/app.git"), None);
        assert_eq!(host("../app.git"), None);
        assert_eq!(host("file:///Users/me/app.git"), None);
    }
}
