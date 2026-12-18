use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::forge::Remote;
use crate::tool::{tail, user_command};
use crate::{Fact, FactValue, Platform, ToolCommand, process};

/// The longest one git command may take before Reclaim stops it.
const GIT_TIME_LIMIT: Duration = Duration::from_secs(10);

/// Variables that point git at a repo other than the one at `-C <path>`, as
/// `git rev-parse --local-env-vars` lists them. The user's shell may set them.
const REPO_ENV: [&str; 15] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_OBJECT_DIRECTORY",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_GRAFT_FILE",
    "GIT_INDEX_FILE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_REPLACE_REF_BASE",
    "GIT_PREFIX",
    "GIT_SHALLOW_FILE",
    "GIT_COMMON_DIR",
];

/// The user's `git`. [`Git::ask`] asks it questions that change nothing;
/// only [`Git::run`] changes a repo.
pub(crate) struct Git<'a> {
    executable: PathBuf,
    platform: &'a dyn Platform,
}

/// What git answered: what it printed, or that it said no.
pub(crate) enum Answer {
    Yes(String),
    No,
}

impl<'a> Git<'a> {
    /// The user's `git`, if it is in their `PATH` and can run.
    ///
    /// On macOS `/usr/bin/git` only hands over to the Command Line Tools.
    /// Without them it opens a dialog that offers to install them, so it
    /// counts only when `xcode-select -p` finds a developer folder.
    pub(crate) fn find(platform: &'a dyn Platform) -> Option<Self> {
        let git = ToolCommand::try_from(vec!["git".to_owned()]).expect("git is a program name");
        let executable = git.find(platform)?;
        if cfg!(target_os = "macos")
            && executable == Path::new("/usr/bin/git")
            && !has_developer_tools()
        {
            return None;
        }
        Some(Self {
            executable,
            platform,
        })
    }

    /// Runs git in the checkout at `path`. `None` if git failed or took too long.
    ///
    /// Exit code 1 is git's way to say "no" to a question, such as "is there a
    /// remote?". `--no-optional-locks` keeps git from writing anything.
    /// `log.showSignature=false` and `core.fsmonitor=false` keep `git log` and
    /// `git status` from running the signature program or the file monitor
    /// hook that the repo's own config may name.
    pub(crate) fn ask(&self, path: &Path, args: &[&str]) -> Option<Answer> {
        let finished = process::run(
            self.command(path)
                .args(["--no-optional-locks", "-c", "log.showSignature=false"])
                .args(args),
            GIT_TIME_LIMIT,
        )
        .ok()?;
        match finished.status.code() {
            Some(0) => Some(Answer::Yes(
                String::from_utf8_lossy(&finished.stdout)
                    .trim_end()
                    .to_owned(),
            )),
            Some(1) => Some(Answer::No),
            _ => None,
        }
    }

    /// Runs git in the checkout at `path` to change it, with `env` added to
    /// the user's environment, and stops it after `limit`.
    ///
    /// Returns what it printed, or why it failed.
    pub(crate) fn run(
        &self,
        path: &Path,
        args: &[&str],
        env: &[(&str, &OsStr)],
        limit: Duration,
    ) -> Result<String, String> {
        let command = format!("git {}", args.first().unwrap_or(&""));
        let finished = process::run(
            self.command(path).args(args).envs(env.iter().copied()),
            limit,
        )
        .map_err(|error| format!("{command} did not finish: {error}."))?;
        if finished.status.success() {
            return Ok(String::from_utf8_lossy(&finished.stdout)
                .trim_end()
                .to_owned());
        }
        let stderr = String::from_utf8_lossy(&finished.stderr);
        Err(format!("{command} failed: {}", tail(stderr.trim(), 500)))
    }

    /// Git in the checkout at `path`, never in a repo the user's shell names,
    /// and without the file monitor hook the repo's own config may name.
    fn command(&self, path: &Path) -> Command {
        let mut command = user_command(&self.executable, self.platform);
        for name in REPO_ENV {
            command.env_remove(name);
        }
        command
            .arg("-C")
            .arg(path)
            .args(["-c", "core.fsmonitor=false"])
            .env("GIT_TERMINAL_PROMPT", "0");
        command
    }
}

/// The newest commit on any local branch or the checked-out commit, the
/// remotes and the current branch of the checkout at `path`.
///
/// `--ignore-missing` lets `git log` ask for `HEAD` in a repo with no commits
/// yet, where `HEAD` names nothing.
///
/// Each fact is "Unknown" when git is missing or cannot answer.
pub(crate) fn facts(git: Option<&Git>, path: &Path) -> Vec<Fact> {
    let ask = |args: &[&str]| git.and_then(|git| git.ask(path, args));
    let last_commit = match ask(&[
        "log",
        "-1",
        "--format=%cs",
        "--branches",
        "--ignore-missing",
        "HEAD",
    ]) {
        Some(Answer::Yes(date)) if !date.is_empty() => date,
        Some(Answer::Yes(_)) => "No commits yet".to_owned(),
        _ => UNKNOWN.to_owned(),
    };
    let remote = match ask(&["config", "--get-regexp", r"^remote\..*\.url$"]) {
        Some(Answer::Yes(lines)) => remote_hosts(&lines),
        Some(Answer::No) => "None, its history is only on this computer".to_owned(),
        None => UNKNOWN.to_owned(),
    };
    [
        ("Last commit", last_commit),
        ("Remote", remote),
        ("Branch", branch(git, path)),
    ]
    .into_iter()
    .map(|(label, value)| Fact {
        label: label.to_owned(),
        value: FactValue::Text(value),
    })
    .collect()
}

/// What is checked out in a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Head {
    Branch(String),
    /// A commit, not a branch.
    Detached,
}

/// What is checked out at `path`, or `None` if git cannot tell.
pub(crate) fn head(git: Option<&Git>, path: &Path) -> Option<Head> {
    match git?.ask(path, &["symbolic-ref", "--quiet", "--short", "HEAD"])? {
        Answer::Yes(branch) => Some(Head::Branch(branch)),
        Answer::No => Some(Head::Detached),
    }
}

/// The branch checked out at `path`.
pub(crate) fn branch(git: Option<&Git>, path: &Path) -> String {
    match head(git, path) {
        Some(Head::Branch(branch)) => branch,
        Some(Head::Detached) => "None, a commit is checked out".to_owned(),
        None => UNKNOWN.to_owned(),
    }
}

/// The files and folders on disk inside the checkout at `path` that its
/// `.gitignore` files leave out, such as a build's `dist`, as paths relative
/// to it. A folder ends in `/` and stands for all it holds. Empty without git
/// or outside a checkout.
pub(crate) fn ignored(git: Option<&Git>, path: &Path) -> HashSet<String> {
    let list = git.and_then(|git| {
        git.ask(
            path,
            &[
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
            ],
        )
    });
    match list {
        Some(Answer::Yes(list)) => list
            .split('\0')
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => HashSet::new(),
    }
}

/// Which of `paths`, relative to the checkout at `path`, its `.gitignore`
/// files leave out, directly or through a folder that holds them. None
/// without git.
pub(crate) fn ignores<'p>(git: Option<&Git>, path: &Path, paths: &[&'p str]) -> HashSet<&'p str> {
    let Some(git) = git.filter(|_| !paths.is_empty()) else {
        return HashSet::new();
    };
    // Without `core.quotePath` git quotes names with bytes outside ASCII.
    let mut args = vec!["-c", "core.quotePath=false", "check-ignore", "--"];
    args.extend(paths);
    match git.ask(path, &args) {
        Some(Answer::Yes(list)) => {
            let ignored: HashSet<&str> = list.lines().collect();
            paths
                .iter()
                .copied()
                .filter(|path| ignored.contains(path))
                .collect()
        }
        _ => HashSet::new(),
    }
}

pub(crate) const UNKNOWN: &str = "Unknown";

fn has_developer_tools() -> bool {
    process::run(
        Command::new("/usr/bin/xcode-select").arg("-p"),
        GIT_TIME_LIMIT,
    )
    .is_ok_and(|finished| finished.status.success())
}

/// The hosts of the remote URLs in `git config --get-regexp` output, each once.
fn remote_hosts(lines: &str) -> String {
    let mut hosts: Vec<String> = Vec::new();
    for (_, url) in lines.lines().filter_map(|line| line.split_once(' ')) {
        let host =
            Remote::parse(url.trim()).map_or("a local folder".to_owned(), |remote| remote.host);
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts.join(", ")
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    use tempfile::TempDir;

    use super::*;
    use crate::platform::fake::{FakePlatform, git};

    fn values(facts: &[Fact]) -> Vec<(&str, &str)> {
        facts
            .iter()
            .map(|fact| match &fact.value {
                FactValue::Text(text) => (fact.label.as_str(), text.as_str()),
                FactValue::Bytes(_) => panic!("git facts are text"),
            })
            .collect()
    }

    fn git_output(dir: &Path, args: &[&str], stdin: Option<&str>) -> String {
        let mut child = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.unwrap_or("").as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn reads_the_last_commit_remote_and_branch_of_a_repo() {
        let platform = FakePlatform::with_git();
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
    fn reads_the_last_commit_of_a_checkout_with_no_local_branch() {
        let platform = FakePlatform::with_git();
        let repo = TempDir::new().unwrap();
        git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
        git(
            repo.path(),
            &["commit", "--quiet", "--allow-empty", "-m", "first"],
        );
        git(repo.path(), &["checkout", "--quiet", "--detach"]);
        git(repo.path(), &["branch", "--quiet", "-D", "main"]);

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert_eq!(values(&facts)[0], ("Last commit", "2026-11-02"));
    }

    #[test]
    fn says_when_a_new_repo_has_no_commits_and_no_remote() {
        let platform = FakePlatform::with_git();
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
    fn never_runs_a_program_the_repo_config_names() {
        let platform = FakePlatform::with_git();
        let repo = TempDir::new().unwrap();
        git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
        let tree = git_output(repo.path(), &["write-tree"], None);
        let signed = format!(
            "tree {tree}\n\
             author Test <test@example.com> 1793613600 +0000\n\
             committer Test <test@example.com> 1793613600 +0000\n\
             gpgsig -----BEGIN PGP SIGNATURE-----\n \n -----END PGP SIGNATURE-----\n\
             \n\
             signed\n"
        );
        let commit = git_output(
            repo.path(),
            &["hash-object", "-t", "commit", "-w", "--stdin"],
            Some(&signed),
        );
        git(repo.path(), &["update-ref", "refs/heads/main", &commit]);
        let ran = repo.path().join("ran");
        let program = repo.path().join("verify.sh");
        fs::write(&program, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        git(repo.path(), &["config", "log.showSignature", "true"]);
        git(
            repo.path(),
            &["config", "gpg.program", program.to_str().unwrap()],
        );

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert!(!ran.exists(), "git ran the repo's gpg.program");
        assert_eq!(values(&facts)[0], ("Last commit", "2026-11-02"));
    }

    #[test]
    fn never_runs_the_file_monitor_hook_the_repo_config_names() {
        let platform = FakePlatform::with_git();
        let repo = TempDir::new().unwrap();
        git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
        fs::write(repo.path().join("a"), "a").unwrap();
        let ran = repo.path().join("ran");
        let hook = repo.path().join("monitor.sh");
        fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        git(
            repo.path(),
            &["config", "core.fsmonitor", hook.to_str().unwrap()],
        );

        let status = Git::find(&platform)
            .unwrap()
            .ask(repo.path(), &["status", "--porcelain=v1"]);

        assert!(!ran.exists(), "git ran the repo's core.fsmonitor hook");
        assert!(matches!(status, Some(Answer::Yes(text)) if text.contains("a")));
    }

    #[test]
    fn asks_about_the_repo_at_the_path_even_when_the_shell_names_another() {
        let mut platform = FakePlatform::with_git();
        let repo = TempDir::new().unwrap();
        let other = TempDir::new().unwrap();
        git(repo.path(), &["init", "--quiet", "--initial-branch=main"]);
        git(other.path(), &["init", "--quiet", "--initial-branch=other"]);
        platform
            .env
            .insert("GIT_DIR".into(), other.path().join(".git").into());

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert_eq!(values(&facts)[2], ("Branch", "main"));
    }

    #[test]
    fn changes_the_repo_at_the_path_even_when_the_shell_names_another() {
        let mut platform = FakePlatform::with_git();
        let repo = TempDir::new().unwrap();
        let other = TempDir::new().unwrap();
        for dir in [repo.path(), other.path()] {
            git(dir, &["init", "--quiet", "--initial-branch=main"]);
            git(dir, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
        }
        platform
            .env
            .insert("GIT_DIR".into(), other.path().join(".git").into());

        Git::find(&platform)
            .unwrap()
            .run(repo.path(), &["branch", "made"], &[], GIT_TIME_LIMIT)
            .unwrap();

        let has = |dir: &Path| dir.join(".git/refs/heads/made").exists();
        assert_eq!((has(repo.path()), has(other.path())), (true, false));
    }

    #[test]
    fn uses_the_system_git_when_the_developer_tools_are_installed() {
        let mut platform = FakePlatform::new();
        platform.env.insert("PATH".into(), "/usr/bin".into());

        let git = Git::find(&platform).map(|git| git.executable);

        assert_eq!(git.as_deref(), Some(Path::new("/usr/bin/git")));
    }

    #[test]
    fn every_fact_is_unknown_without_git() {
        let platform = FakePlatform::new();
        let repo = TempDir::new().unwrap();

        let facts = facts(Git::find(&platform).as_ref(), repo.path());

        assert!(values(&facts).iter().all(|(_, value)| *value == UNKNOWN));
    }
}
