//! Whether each worktree is safe to delete: its pull request was merged, it
//! has no uncommitted changes and no commits after the merge, and nothing
//! works in it. Anything Reclaim cannot check keeps the worktree.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use rayon::prelude::*;

use crate::forge::{self, Availability, Forge, PrState, PullRequest, Repo};
use crate::git::{self, Answer, Git, Head};
use crate::worktree::{self, Facts, InUse, State};
use crate::{Check, Item, Platform, Safety, Verdict};

/// How many worktrees or questions to forges Reclaim checks at once. Each
/// waits on git or the network.
const ASKS_AT_ONCE: usize = 8;

/// A worktree as Reclaim finds it on this computer.
enum Worktree<'a> {
    Linked(Local<'a>),
    Orphan,
    /// Git can no longer reach it. Holds where its folder stands if it may
    /// still hold files.
    Prunable(Option<&'static str>),
}

/// What Reclaim learns about a linked worktree on this computer.
struct Local<'a> {
    /// The commit checked out.
    commit: Option<String>,
    /// What to ask about its branch, or why Reclaim cannot ask.
    ask: Result<Ask, String>,
    changes: Option<u64>,
    in_use: Option<InUse<'a>>,
    /// Why the user locked it with `git worktree lock`, if they did. Empty
    /// when they gave no reason.
    locked: Option<String>,
}

/// One question to a forge: the pull request of `branch` in `repo`.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Ask {
    forge: usize,
    repo: Repo,
    branch: String,
}

/// What Reclaim knows about the pull request of a worktree's branch.
#[derive(Debug, Clone)]
enum Pr {
    /// Reclaim could not ask, and why.
    Unknown(String),
    Missing,
    Found(PullRequest),
}

/// The worktrees among `items`, each with its verdict.
///
/// Asks git about each worktree, then each forge once per branch, a few at a
/// time and never more than once for the same branch. Runs on threads of its
/// own, so it never holds up the threads that measure.
pub(crate) fn inspect(
    facts: &Facts,
    git: Option<&Git>,
    forges: &[Box<dyn Forge>],
    platform: &dyn Platform,
    items: &[Item],
) -> Vec<Item> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(ASKS_AT_ONCE)
        .build()
        .expect("threads to check worktrees start")
        .install(|| inspect_here(facts, git, forges, platform, items))
}

fn inspect_here(
    facts: &Facts,
    git: Option<&Git>,
    forges: &[Box<dyn Forge>],
    platform: &dyn Platform,
    items: &[Item],
) -> Vec<Item> {
    let worktrees: Vec<(&Item, Worktree)> = items
        .par_iter()
        .filter_map(|item| {
            let worktree = match State::of(&item.kind)? {
                State::Linked => Worktree::Linked(local(facts, git, forges, platform, item)),
                State::Orphan => Worktree::Orphan,
                State::Prunable => Worktree::Prunable(worktree::prunable_folder(&item.path)),
            };
            Some((item, worktree))
        })
        .collect();
    let mut unique: Vec<&Ask> = worktrees
        .iter()
        .filter_map(|(_, worktree)| match worktree {
            Worktree::Linked(local) => local.ask.as_ref().ok(),
            _ => None,
        })
        .collect();
    unique.sort();
    unique.dedup();
    let answers = answer(&unique, forges, platform);

    worktrees
        .par_iter()
        .map(|(item, worktree)| {
            let checks = match worktree {
                Worktree::Linked(local) => {
                    let pr = match &local.ask {
                        Ok(ask) => answers[ask].clone(),
                        Err(why) => Pr::Unknown(why.clone()),
                    };
                    let contained = |pr: &PullRequest| {
                        contained(git, &item.path, local.commit.as_deref(), pr.head.as_deref())
                    };
                    let mut checks = checks(local.changes, local.in_use.as_ref(), &pr, contained);
                    checks.extend(local.locked.as_ref().map(|reason| match reason.as_str() {
                        "" => Check::new(Safety::NotSafe, "It is locked with git worktree lock"),
                        reason => Check::new(Safety::NotSafe, format!("It is locked: {reason}")),
                    }));
                    checks
                }
                Worktree::Prunable(None) => vec![Check::new(
                    Safety::Safe,
                    "Its folder is gone; only its repo's record of it is left",
                )],
                Worktree::Prunable(Some(folder)) => vec![Check::new(
                    Safety::Unknown,
                    format!("{folder}, so Reclaim cannot check what it holds"),
                )],
                Worktree::Orphan => vec![Check::new(
                    Safety::Unknown,
                    "Git no longer knows its folder, so Reclaim cannot check what it holds",
                )],
            };
            Item {
                verdict: Some(Verdict::new(checks)),
                ..(*item).clone()
            }
        })
        .collect()
}

fn local<'a>(
    facts: &Facts<'a>,
    git: Option<&Git>,
    forges: &[Box<dyn Forge>],
    platform: &dyn Platform,
    item: &Item,
) -> Local<'a> {
    let path = item.path.as_path();
    // Every worktree item is grouped under its repo.
    let repo = item.group.as_deref().map_or(path, Path::new);
    let ask_git = |args: &[&str]| match git?.ask(path, args)? {
        Answer::Yes(text) => Some(text),
        Answer::No => None,
    };
    let branch = match git::head(git, path) {
        Some(Head::Branch(branch)) => Ok(branch),
        Some(Head::Detached) => Err("No branch is checked out, so it has no pull request"),
        None => Err("Git cannot tell its branch"),
    };
    let ask = branch.map_err(str::to_owned).and_then(|branch| {
        // Without a name, `--get-url` gives the remote the branch tracks,
        // or `origin`, and talks to no one.
        let url = ask_git(&["ls-remote", "--get-url"]).ok_or("Git cannot tell its remote")?;
        let (forge, repo) = forge::locate(forges, platform, &url)?;
        // The pull request is of the branch `git push` sends this one to,
        // which may have another name on the remote. Git says nothing when
        // the branch has no upstream or a push would not know where to go.
        let pushed = ask_git(&[
            "for-each-ref",
            "--format=%(push:remoteref)",
            &format!("refs/heads/{branch}"),
        ]);
        let branch = match pushed
            .as_deref()
            .and_then(|pushed| pushed.strip_prefix("refs/heads/"))
        {
            Some(pushed) if !pushed.is_empty() => pushed.to_owned(),
            _ => branch,
        };
        Ok(Ask {
            forge,
            repo,
            branch,
        })
    });
    let locked = worktree::link(path)
        .and_then(|link| fs::read_to_string(link.record.join("locked")).ok())
        .map(|reason| reason.trim().to_owned());
    Local {
        commit: ask_git(&["rev-parse", "--verify", "--quiet", "HEAD"]),
        ask,
        changes: facts.changes(path),
        in_use: facts.in_use(path, repo),
        locked,
    }
}

/// Asks each forge whether it is available, then asks each question.
fn answer(asks: &[&Ask], forges: &[Box<dyn Forge>], platform: &dyn Platform) -> HashMap<Ask, Pr> {
    let mut used: Vec<usize> = asks.iter().map(|ask| ask.forge).collect();
    used.sort();
    used.dedup();
    let availability: HashMap<usize, Availability> = used
        .par_iter()
        .map(|&index| (index, forges[index].availability(platform)))
        .collect();
    asks.par_iter()
        .map(|&ask| {
            let forge = &forges[ask.forge];
            let pr = match &availability[&ask.forge] {
                Availability::Ready(cli) => match forge.pull_request(cli, &ask.repo, &ask.branch) {
                    Ok(Some(pr)) => Pr::Found(pr),
                    Ok(None) => Pr::Missing,
                    Err(error) => Pr::Unknown(format!(
                        "Reclaim asked {} for its pull request, but {error}",
                        forge.program()
                    )),
                },
                Availability::NotInstalled => Pr::Unknown(format!(
                    "Install {} to check its pull request on {}",
                    forge.program(),
                    forge.name()
                )),
                Availability::SignedOut => Pr::Unknown(format!(
                    "Run {} to check its pull request on {}",
                    forge.sign_in(),
                    forge.name()
                )),
            };
            (ask.clone(), pr)
        })
        .collect()
}

/// Whether every commit of the worktree is in the pull request: the commit
/// it has checked out is the pull request's last commit, or comes before
/// it. Says why if git cannot tell.
fn contained(
    git: Option<&Git>,
    path: &Path,
    commit: Option<&str>,
    head: Option<&str>,
) -> Result<bool, &'static str> {
    let head = head.ok_or("the forge does not say which commit it ended at")?;
    let commit = commit.ok_or("git cannot tell which commit is checked out")?;
    if commit == head {
        return Ok(true);
    }
    let git = git.ok_or("git cannot run")?;
    match git.ask(path, &["merge-base", "--is-ancestor", commit, head]) {
        Some(Answer::Yes(_)) => Ok(true),
        Some(Answer::No) => Ok(false),
        None => Err(
            match git.ask(
                path,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{head}^{{commit}}"),
                ],
            ) {
                Some(Answer::No) => "the pull request's last commit is not on this computer",
                _ => "git could not compare their commits",
            },
        ),
    }
}

/// What decides a linked worktree's verdict, pull request first.
/// `contained` says whether a merged pull request holds every commit of the
/// worktree.
fn checks(
    changes: Option<u64>,
    in_use: Option<&InUse>,
    pr: &Pr,
    contained: impl FnOnce(&PullRequest) -> Result<bool, &'static str>,
) -> Vec<Check> {
    let mut checks = vec![match pr {
        Pr::Unknown(why) => Check::new(Safety::Unknown, why.as_str()),
        Pr::Missing => Check::new(Safety::NotSafe, "Its branch has no pull request"),
        Pr::Found(pr) => match pr.state {
            PrState::Open => Check::new(
                Safety::NotSafe,
                format!("Pull request #{} is still open", pr.number),
            ),
            PrState::Closed => Check::new(
                Safety::NotSafe,
                format!("Pull request #{} was closed without merging", pr.number),
            ),
            PrState::Merged => Check::new(
                Safety::Safe,
                format!("Pull request #{} was merged", pr.number),
            ),
        },
    }];
    if let Pr::Found(pr) = pr
        && pr.state == PrState::Merged
    {
        checks.push(match contained(pr) {
            Ok(true) => Check::new(
                Safety::Safe,
                format!("No commits after pull request #{}", pr.number),
            ),
            Ok(false) => Check::new(
                Safety::NotSafe,
                format!("It has commits that are not in pull request #{}", pr.number),
            ),
            Err(why) => Check::new(
                Safety::Unknown,
                format!(
                    "Reclaim cannot tell whether it has commits after pull request #{}: {why}",
                    pr.number
                ),
            ),
        });
    }
    checks.push(match changes {
        Some(0) => Check::new(Safety::Safe, "No uncommitted changes"),
        Some(1) => Check::new(Safety::NotSafe, "1 uncommitted change"),
        Some(count) => Check::new(Safety::NotSafe, format!("{count} uncommitted changes")),
        None => Check::new(
            Safety::Unknown,
            "Git cannot tell whether it has uncommitted changes",
        ),
    });
    checks.push(match in_use {
        Some(InUse::No) => Check::new(Safety::Safe, "Nothing works in it"),
        Some(InUse::Process) => Check::new(Safety::NotSafe, "A process works in it"),
        Some(InUse::Chat { tool, hours }) => Check::new(
            Safety::NotSafe,
            format!("A {tool} chat worked in it in the last {hours} hours"),
        ),
        Some(InUse::RepoChat { tool, hours }) => Check::new(
            Safety::Unknown,
            format!(
                "A {tool} chat worked in the repo around it in the last {hours} hours, \
                 maybe in it too"
            ),
        ),
        None => Check::new(
            Safety::Unknown,
            "Reclaim cannot list the folders processes work in",
        ),
    });
    checks
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    use super::*;
    use crate::platform::fake::{FakePlatform, git};
    use crate::{Discovery, Registry};

    fn merged(number: u64) -> Pr {
        Pr::Found(PullRequest {
            number,
            state: PrState::Merged,
            head: Some("abc".to_owned()),
        })
    }

    fn safety(
        changes: Option<u64>,
        in_use: Option<InUse>,
        pr: Pr,
        contained: Result<bool, &'static str>,
    ) -> Safety {
        Verdict::new(checks(changes, in_use.as_ref(), &pr, |_| contained)).safety()
    }

    #[test]
    fn only_a_merged_clean_idle_worktree_with_nothing_after_the_merge_is_safe() {
        let open = Pr::Found(PullRequest {
            number: 3,
            state: PrState::Open,
            head: Some("abc".to_owned()),
        });
        let unknown = || Pr::Unknown("Install gh".to_owned());
        let chat = InUse::Chat {
            tool: "Claude Code",
            hours: 12,
        };
        let table = [
            (Some(0), Some(InUse::No), merged(1), Ok(true), Safety::Safe),
            (
                Some(0),
                Some(InUse::No),
                merged(1),
                Ok(false),
                Safety::NotSafe,
            ),
            (
                Some(0),
                Some(InUse::No),
                merged(1),
                Err("unknown"),
                Safety::Unknown,
            ),
            (
                Some(2),
                Some(InUse::No),
                merged(1),
                Ok(true),
                Safety::NotSafe,
            ),
            (None, Some(InUse::No), merged(1), Ok(true), Safety::Unknown),
            (Some(0), Some(chat), merged(1), Ok(true), Safety::NotSafe),
            (
                Some(0),
                Some(InUse::RepoChat {
                    tool: "Claude Code",
                    hours: 12,
                }),
                merged(1),
                Ok(true),
                Safety::Unknown,
            ),
            (Some(0), None, merged(1), Ok(true), Safety::Unknown),
            (
                Some(0),
                Some(InUse::No),
                unknown(),
                Err("unknown"),
                Safety::Unknown,
            ),
            (
                Some(0),
                Some(InUse::No),
                Pr::Missing,
                Err("unknown"),
                Safety::NotSafe,
            ),
            (None, None, open, Err("unknown"), Safety::NotSafe),
        ];

        for (index, (changes, in_use, pr, contained, expected)) in table.into_iter().enumerate() {
            assert_eq!(
                safety(changes, in_use, pr, contained),
                expected,
                "row {index}"
            );
        }
    }

    fn rev_parse(dir: &Path) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    /// A repo on GitHub, as far as its remote URL says, and a worktree per
    /// branch, each with one commit of its own.
    fn repo_with_worktrees(platform: &FakePlatform, branches: &[&str]) -> Vec<PathBuf> {
        let app = platform.root.join("app");
        fs::create_dir_all(&app).unwrap();
        git(&app, &["init", "--quiet", "--initial-branch=main"]);
        git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
        git(
            &app,
            &["remote", "add", "origin", "git@github.com:me/app.git"],
        );
        branches
            .iter()
            .map(|branch| {
                let path = platform.root.join(format!("wt-{branch}"));
                git(
                    &app,
                    &[
                        "worktree",
                        "add",
                        "--quiet",
                        "-b",
                        branch,
                        path.to_str().unwrap(),
                    ],
                );
                git(&path, &["commit", "--quiet", "--allow-empty", "-m", branch]);
                path
            })
            .collect()
    }

    /// Puts a `gh` in the fake `PATH` that answers with `answers` by branch
    /// and writes each call to `calls.log`. Its active account is signed in
    /// if `signed_in`, and another account on github.com is not.
    fn install_gh(platform: &FakePlatform, signed_in: bool, answers: &[(&str, String)]) {
        let cases: String = answers
            .iter()
            .map(|(branch, json)| format!("--head={branch}) echo '{json}' ;;\n"))
            .collect();
        let log = platform.root.join("calls.log");
        platform.install_tool(
            "gh",
            &format!(
                r#"echo "$*" >> "{log}"
case "$*" in
  "auth status --active --hostname github.com") exit {auth} ;;
  auth*) exit 1 ;;
  pr*) for arg; do case "$arg" in
{cases}--head=*) echo '[]' ;;
      esac; done ;;
esac"#,
                log = log.display(),
                auth = if signed_in { 0 } else { 1 },
            ),
        );
    }

    fn pr(number: u64, state: &str, head: &str) -> String {
        format!(
            r#"[{{"number": {number}, "state": "{state}", "headRefOid": "{head}", "isCrossRepository": false}}]"#
        )
    }

    fn verdicts(registry: &Registry) -> Vec<(String, Safety)> {
        registry.discover();
        let mut verdicts: Vec<(String, Safety)> = registry
            .inspect()
            .into_iter()
            .map(|item| (item.name, item.verdict.unwrap().safety()))
            .collect();
        verdicts.sort();
        verdicts
    }

    #[test]
    fn asks_github_once_per_branch_and_calls_only_merged_clean_worktrees_safe() {
        let platform = FakePlatform::with_git();
        let [merged, later, dirty, open, _, gone, kept] = repo_with_worktrees(
            &platform,
            &["merged", "later", "dirty", "open", "none", "gone", "kept"],
        )
        .try_into()
        .unwrap();
        let answers = [
            ("merged", pr(1, "MERGED", &rev_parse(&merged))),
            ("later", pr(2, "MERGED", &rev_parse(&later))),
            ("dirty", pr(3, "MERGED", &rev_parse(&dirty))),
            ("open", pr(4, "OPEN", &rev_parse(&open))),
        ];
        install_gh(&platform, true, &answers);
        git(
            &later,
            &[
                "commit",
                "--quiet",
                "--allow-empty",
                "-m",
                "after the merge",
            ],
        );
        fs::write(dirty.join("notes.md"), "").unwrap();
        fs::remove_dir_all(&gone).unwrap();
        fs::remove_file(kept.join(".git")).unwrap();
        let log = platform.root.join("calls.log");
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::builtin());

        let verdicts = verdicts(&registry);

        assert_eq!(
            verdicts,
            [
                ("wt-dirty".to_owned(), Safety::NotSafe),
                ("wt-gone".to_owned(), Safety::Safe),
                ("wt-kept".to_owned(), Safety::Unknown),
                ("wt-later".to_owned(), Safety::NotSafe),
                ("wt-merged".to_owned(), Safety::Safe),
                ("wt-none".to_owned(), Safety::NotSafe),
                ("wt-open".to_owned(), Safety::NotSafe),
            ]
        );
        let calls = fs::read_to_string(log).unwrap();
        assert_eq!(
            calls
                .lines()
                .filter(|call| call.starts_with("auth"))
                .count(),
            1
        );
        assert_eq!(
            calls
                .lines()
                .filter(|call| call.starts_with("pr list"))
                .count(),
            5
        );
        assert!(calls.contains("pr list --repo github.com/me/app --head=merged --state=all"));
    }

    #[test]
    fn asks_about_the_branch_a_worktree_pushes_to_and_keeps_a_locked_one() {
        let platform = FakePlatform::with_git();
        let [renamed, started, locked] =
            repo_with_worktrees(&platform, &["renamed", "started", "locked"])
                .try_into()
                .unwrap();
        // Pushed to `me/renamed` on the remote.
        git(
            &renamed,
            &[
                "config",
                "remote.origin.push",
                "refs/heads/renamed:refs/heads/me/renamed",
            ],
        );
        // Made from `origin/main`, so it tracks `main` but pushes to `started`.
        git(&started, &["config", "branch.started.remote", "origin"]);
        git(
            &started,
            &["config", "branch.started.merge", "refs/heads/main"],
        );
        git(
            &locked,
            &["worktree", "lock", "--reason", "on a USB drive", "."],
        );
        let answers = [
            ("me/renamed", pr(1, "MERGED", &rev_parse(&renamed))),
            ("main", pr(3, "MERGED", &rev_parse(&started))),
            ("locked", pr(2, "MERGED", &rev_parse(&locked))),
        ];
        install_gh(&platform, true, &answers);
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::builtin());
        registry.discover();

        let worktrees = registry.inspect();

        let verdict = |name: &str| {
            let worktree = worktrees.iter().find(|item| item.name == name).unwrap();
            worktree.verdict.clone().unwrap()
        };
        assert_eq!(
            verdict("wt-started").checks()[0],
            Check::new(Safety::NotSafe, "Its branch has no pull request")
        );
        assert_eq!(verdict("wt-renamed").safety(), Safety::Safe);
        let locked = verdict("wt-locked");
        assert_eq!(locked.safety(), Safety::NotSafe);
        assert!(
            locked
                .checks()
                .contains(&Check::new(Safety::NotSafe, "It is locked: on a USB drive"))
        );
    }

    #[test]
    fn says_why_it_cannot_tell_whether_a_worktree_has_commits_after_its_pull_request() {
        let platform = FakePlatform::with_git();
        let [worktree] = repo_with_worktrees(&platform, &["feature"])
            .try_into()
            .unwrap();
        let git = Git::find(&platform);
        let commit = rev_parse(&worktree);
        let contained =
            |head: Option<&str>| contained(git.as_ref(), &worktree, Some(&commit), head);

        assert_eq!(contained(Some(&commit)), Ok(true));
        assert_eq!(
            contained(None),
            Err("the forge does not say which commit it ended at")
        );
        assert_eq!(
            contained(Some("1234567890123456789012345678901234567890")),
            Err("the pull request's last commit is not on this computer")
        );
    }

    #[test]
    fn a_signed_out_gh_leaves_the_pull_request_unknown_and_says_how_to_sign_in() {
        let platform = FakePlatform::with_git();
        repo_with_worktrees(&platform, &["feature"]);
        install_gh(&platform, false, &[]);
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::builtin());
        registry.discover();

        let [worktree] = registry.inspect().try_into().unwrap();

        let verdict = worktree.verdict.unwrap();
        assert_eq!(verdict.safety(), Safety::Unknown);
        assert_eq!(
            verdict.checks()[0],
            Check::new(
                Safety::Unknown,
                "Run gh auth login to check its pull request on GitHub"
            )
        );
    }
}
