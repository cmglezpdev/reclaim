use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use rayon::prelude::*;
use serde::Deserialize;

use crate::catalog::expand;
use crate::detect::{NamePattern, folder_item};
use crate::git::{self, Answer, Git, UNKNOWN};
use crate::platform::OpenFile;
use crate::removal;
use crate::{ActionKind, Fact, FactValue, Item, Platform, Risk, Section};

/// Where a linked worktree stands with the repo it was made from. Each state
/// is its own item kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Its folder and the repo's record of it both exist.
    Linked,
    /// Its folder exists but the record its `.git` file points to is gone,
    /// usually with the repo. Git no longer knows the folder.
    Orphan,
    /// The repo still keeps a record of it, but its folder is gone.
    Prunable,
}

impl State {
    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::Linked => "git-worktree",
            Self::Orphan => "orphan-worktree",
            Self::Prunable => "prunable-worktree",
        }
    }

    /// The state an item of this kind is in, if it is a worktree.
    pub(crate) fn of(kind: &str) -> Option<Self> {
        [Self::Linked, Self::Orphan, Self::Prunable]
            .into_iter()
            .find(|state| state.kind() == kind)
    }
}

/// What the `.git` file of a linked worktree says: where the repo keeps its
/// record of the worktree, `<repo>/.git/worktrees/<name>`, and the repo.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub record: PathBuf,
    pub repo: PathBuf,
}

/// The link in the `.git` file of `dir`, or `None` if `dir` is not a linked
/// worktree, such as a submodule, whose `.git` file points into
/// `.git/modules`, or a file that cannot be read.
///
/// A worktree's record sits in a `worktrees` folder and names the repo's
/// `.git` in its `commondir` file. A record that is gone counts too, since
/// that is how an orphan worktree looks.
pub(crate) fn link(dir: &Path) -> Option<Link> {
    let record = git_file_target(dir)?;
    let records = record.parent()?;
    if records.file_name()? != "worktrees"
        || (record.is_dir() && !record.join("commondir").is_file())
    {
        return None;
    }
    let common = records.parent()?;
    // A bare repo, `app.git`, keeps its records right inside its folder.
    let repo = if common.file_name()? == ".git" {
        common.parent()?
    } else {
        common
    };
    Some(Link {
        repo: repo.to_owned(),
        record,
    })
}

/// Whether `path` is on a disk macOS would mount in `/Volumes` that is not
/// mounted now.
pub(crate) fn on_missing_disk(path: &Path) -> bool {
    path.strip_prefix("/Volumes")
        .ok()
        .and_then(|inside| inside.iter().next())
        .is_some_and(|disk| fs::symlink_metadata(Path::new("/Volumes").join(disk)).is_err())
}

/// Where the folder of a prunable worktree stands when it may still hold
/// files, or `None` if it is gone. Git calls a worktree prunable when it
/// cannot reach its `.git` file, which does not always mean the folder is gone.
pub(crate) fn prunable_folder(path: &Path) -> Option<&'static str> {
    let Err(error) = fs::symlink_metadata(path) else {
        return Some("Still there, but without the .git file that links it to the repo");
    };
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory if on_missing_disk(path) => {
            Some("On a disk that is not connected")
        }
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => None,
        io::ErrorKind::PermissionDenied => {
            Some("Blocked by its permissions or by macOS privacy settings")
        }
        // Such as a disk that fails to read or a share that does not answer.
        _ => Some("Cannot be reached"),
    }
}

/// Where the `.git` file of `dir` points.
fn git_file_target(dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(dir.join(".git")).ok()?;
    let target = text.lines().next()?.strip_prefix("gitdir: ")?;
    Some(normalize(&dir.join(target.trim_end())))
}

/// The git folder of the repo at `repo`: its `.git` folder, or the folder
/// its `.git` file names, as `git init --separate-git-dir` makes.
pub(crate) fn git_dir(repo: &Path) -> Option<PathBuf> {
    let dot_git = repo.join(".git");
    if fs::symlink_metadata(&dot_git).ok()?.is_dir() {
        Some(dot_git)
    } else {
        git_file_target(repo)
    }
}

/// Whether the `.git` file of `dir` points to a repo's own git folder kept
/// elsewhere, as `git init --separate-git-dir` makes, rather than to a
/// worktree record or a submodule's folder in `.git/modules`.
pub(crate) fn has_separate_git_dir(dir: &Path) -> bool {
    git_file_target(dir).is_some_and(|target| {
        target.is_dir() && !target.ancestors().any(is_submodules_folder) && link(dir).is_none()
    })
}

/// Whether `dir` is the `modules` folder where a repo keeps its submodules.
fn is_submodules_folder(dir: &Path) -> bool {
    dir.file_name() == Some(OsStr::new("modules"))
        && dir
            .parent()
            .is_some_and(|git| git.ends_with(".git") || git.join("HEAD").is_file())
}

/// The worktree folder that the record at `record` names, which is where the
/// worktree was when git last looked. Newer git can write it relative to the
/// record.
fn recorded_path(record: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(record.join("gitdir")).ok()?;
    Some(
        normalize(&record.join(text.trim_end()))
            .parent()?
            .to_owned(),
    )
}

/// `path` with each `..` taking away the name before it, without asking the disk.
fn normalize(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                normal.pop();
            }
            Component::CurDir => {}
            other => normal.push(other),
        }
    }
    normal
}

/// The worktree item for `dir`, if `dir` is a linked or orphan worktree.
/// Its facts come later, from [`Facts::describe`].
pub(crate) fn detect(dir: &Path) -> Option<Item> {
    let link = link(dir)?;
    let state = if link.record.is_dir() {
        State::Linked
    } else {
        State::Orphan
    };
    Some(item(dir, &link.repo, state))
}

fn item(path: &Path, repo: &Path, state: State) -> Item {
    let mut item = folder_item(state.kind(), path, Vec::new());
    item.section = Section::Worktrees;
    item.group = Some(repo.display().to_string());
    item.actions = match state {
        State::Linked => vec![ActionKind::Reveal, ActionKind::RemoveWorktree],
        State::Orphan => vec![ActionKind::Reveal, ActionKind::Delete],
        State::Prunable => vec![ActionKind::RemoveWorktree],
    };
    item
}

/// The label of the fact that says how to link an orphan to its repo again.
pub(crate) const REPAIR: &str = "Repair";

/// Adds to each orphan among `items` whose repo moved to one of the repos
/// among `items` a fact that says how to link them again.
///
/// A repo that moved still keeps its record of the worktree, and the
/// record's `gitdir` file still names the worktree's `.git` file.
pub(crate) fn find_moved_repos(items: &mut [Item]) {
    let repos: Vec<PathBuf> = items
        .iter()
        .filter(|item| item.kind == "git-repo")
        .map(|item| item.path.clone())
        .collect();
    for item in items
        .iter_mut()
        .filter(|item| State::of(&item.kind) == Some(State::Orphan))
    {
        let git_file = item.path.join(".git");
        // Spelled as git wrote it or through a symlink, such as /tmp.
        let Ok(canonical) = fs::canonicalize(&git_file) else {
            continue;
        };
        let old = link(&item.path);
        let moved = repos.iter().find(|repo| {
            fs::read_dir(repo.join(".git/worktrees"))
                .into_iter()
                .flatten()
                .flatten()
                .any(|record| {
                    let Ok(text) = fs::read_to_string(record.path().join("gitdir")) else {
                        return false;
                    };
                    let named = record.path().join(text.trim_end());
                    // A worktree inside its repo moves with it, so the record
                    // still names it inside the old folder.
                    let moved_with = old.as_ref().is_some_and(|old| {
                        old.record.file_name() == Some(&record.file_name())
                            && named.strip_prefix(&old.repo).ok().is_some_and(|inside| {
                                git_file.strip_prefix(repo).ok() == Some(inside)
                            })
                    });
                    moved_with || fs::canonicalize(&named).is_ok_and(|named| named == canonical)
                })
        });
        if let Some(repo) = moved {
            item.facts.push(text(
                REPAIR,
                format!(
                    "Its repo seems to have moved to {}. To link them again, run: \
                     git -C {} worktree repair {}",
                    repo.display(),
                    removal::quote(&repo.to_string_lossy()),
                    removal::quote(&item.path.to_string_lossy())
                ),
            ));
        }
    }
}

/// The filter settings, such as `filter.x.clean`, that the config of the
/// repo at `path` names itself, and not the user's for all repos, such as
/// Git LFS. `None` if git cannot tell.
pub(crate) fn repo_filters(git: &Git, path: &Path) -> Option<Vec<String>> {
    let names = match git.ask(
        path,
        &[
            "config",
            "--show-scope",
            "--name-only",
            "--get-regexp",
            r"^filter\..*\.(clean|process|required)$",
        ],
    )? {
        Answer::Yes(names) => names,
        Answer::No => String::new(),
    };
    names
        .lines()
        .map(|line| line.split_once('\t'))
        .filter(|scope| !matches!(scope, Some(("global" | "system", _))))
        .map(|scope| scope.map(|(_, name)| name.to_owned()))
        .collect()
}

/// Whether git still lists the worktree at `path` of the prunable `item`
/// as one whose folder is gone.
pub(crate) fn still_prunable(git: &Git, item: &Item) -> bool {
    let Some(repo) = &item.group else {
        return false;
    };
    if fs::symlink_metadata(&item.path).is_ok() {
        return false;
    }
    match git.ask(Path::new(repo), &["worktree", "list", "--porcelain"]) {
        Some(Answer::Yes(text)) => parse_list(&text)
            .iter()
            .any(|listed| listed.prunable && listed.path == item.path),
        _ => false,
    }
}

/// The `[worktrees]` table of `catalog/projects.toml`, which documents each field.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub(crate) ignore_changes: Vec<NamePattern>,
    #[serde(default)]
    creator: Vec<Creator>,
    chats: Option<Chats>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Creator {
    name: String,
    paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Chats {
    tool: String,
    folder: String,
    hours: u64,
}

/// Where worktrees that a creator makes live.
enum Place {
    /// Below this folder, such as `~/.t3/worktrees`.
    Below(PathBuf),
    /// Below a folder whose path ends with these names, at any depth, such
    /// as `.claude/worktrees`.
    BelowAny(PathBuf),
}

impl Place {
    fn parse(template: &str, platform: &dyn Platform) -> Option<Self> {
        if let Some(names) = template.strip_prefix("*/") {
            return Some(Self::BelowAny(PathBuf::from(names)));
        }
        let folder = expand(template, platform)?;
        Some(Self::Below(fs::canonicalize(&folder).unwrap_or(folder)))
    }

    fn holds(&self, path: &Path) -> bool {
        let mut above = path.ancestors().skip(1);
        match self {
            Self::Below(folder) => above.any(|dir| dir == folder),
            Self::BelowAny(names) => above.any(|dir| dir.ends_with(names)),
        }
    }
}

/// How many commits of a worktree are on no remote yet.
struct Unpushed {
    upstream: Upstream,
    commits: u64,
}

/// The remote branch a worktree's branch tracks. Without one, the count of
/// unpushed commits is of commits on no remote and no other local branch.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Upstream {
    Tracked,
    /// The branch tracked one, but it is gone, as after its pull request
    /// was merged and the remote branch deleted.
    Gone,
    None,
    /// No branch is checked out, only a commit.
    Detached,
}

/// What describing worktrees needs, gathered once per search.
pub(crate) struct Facts<'a> {
    catalog: &'a Catalog,
    git: Option<&'a Git<'a>>,
    creators: Vec<(&'a str, Vec<Place>)>,
    /// The working folders of the user's processes, or `None` if they could
    /// not be listed.
    working: Option<Vec<OpenFile>>,
    chats: Option<(&'a Chats, PathBuf)>,
}

impl<'a> Facts<'a> {
    /// `working` holds the working folders of the user's processes, or
    /// `None` if they could not be listed.
    pub(crate) fn new(
        catalog: &'a Catalog,
        platform: &dyn Platform,
        git: Option<&'a Git>,
        working: Option<Vec<OpenFile>>,
    ) -> Self {
        let creators = catalog
            .creator
            .iter()
            .map(|creator| {
                let places = creator
                    .paths
                    .iter()
                    .filter_map(|template| Place::parse(template, platform))
                    .collect();
                (creator.name.as_str(), places)
            })
            .collect();
        let chats = catalog
            .chats
            .as_ref()
            .and_then(|chats| Some((chats, expand(&chats.folder, platform)?)));
        Self {
            catalog,
            git,
            creators,
            working,
            chats,
        }
    }

    /// Fills in the facts and the risk of a worktree item the search found.
    /// Leaves any other item as it is.
    pub(crate) fn describe_found(&self, item: &mut Item) {
        let Some(state) = State::of(&item.kind) else {
            return;
        };
        if let Some(link) = link(&item.path) {
            self.describe(item, state, &link.repo);
        }
    }

    /// The worktrees that the repos of `items` and of the worktrees among
    /// them list, but the search did not find, with their facts: those in
    /// folders the search skips, such as `/tmp`, and those whose folder is gone.
    /// Asks git only in repos that keep worktree records, since git keeps one
    /// for each worktree until it is pruned.
    pub(crate) fn listed_elsewhere(&self, items: &[Item]) -> Vec<Item> {
        let Some(git) = self.git else {
            return Vec::new();
        };
        let mut found: HashSet<&Path> = items.iter().map(|item| item.path.as_path()).collect();
        // A worktree moved by hand keeps its old path in its record, which
        // git then lists as prunable. Pruning it would cut the worktree off.
        let moved_from: Vec<PathBuf> = items
            .iter()
            .filter(|item| State::of(&item.kind) == Some(State::Linked))
            .filter_map(|item| recorded_path(&link(&item.path)?.record))
            .collect();
        found.extend(moved_from.iter().map(PathBuf::as_path));
        let mut repos: Vec<PathBuf> = items
            .iter()
            .filter_map(|item| match State::of(&item.kind) {
                Some(State::Linked) => Some(link(&item.path)?.repo),
                Some(_) => None,
                None => (item.kind == "git-repo").then(|| item.path.clone()),
            })
            .filter(|repo| repo.join(".git/worktrees").is_dir() || repo.join("worktrees").is_dir())
            .collect();
        repos.sort();
        repos.dedup();
        repos
            .par_iter()
            .flat_map_iter(|repo| {
                let listed = match git.ask(repo, &["worktree", "list", "--porcelain"]) {
                    Some(Answer::Yes(text)) => parse_list(&text),
                    _ => Vec::new(),
                };
                listed
                    .into_iter()
                    .filter(|listed| !found.contains(listed.path.as_path()))
                    .map(move |listed| (repo, listed))
            })
            .map(|(repo, listed)| {
                let state = if listed.prunable {
                    State::Prunable
                } else {
                    State::Linked
                };
                let mut item = item(&listed.path, repo, state);
                if let (State::Prunable, Some(branch)) = (state, listed.branch) {
                    item.facts.push(text("Branch", branch));
                }
                self.describe(&mut item, state, repo);
                item
            })
            .collect()
    }

    /// Puts the worktree's facts before those it already has, and sets its risk.
    fn describe(&self, item: &mut Item, state: State, repo: &Path) {
        let path = item.path.as_path();
        let mut facts = Vec::new();
        let repo_text = repo.display().to_string();
        match state {
            State::Linked => {
                let changes = self.changes(path);
                let unpushed = self.unpushed(path);
                item.risk = match (changes, &unpushed) {
                    (Some(0), Some(Unpushed { commits: 0, .. })) => Risk::Medium,
                    _ => Risk::High,
                };
                facts.extend([
                    text("Branch", git::branch(self.git, path)),
                    text(
                        "Uncommitted changes",
                        changes.map_or(UNKNOWN.to_owned(), count),
                    ),
                    text(
                        "Unpushed commits",
                        unpushed.map_or(UNKNOWN.to_owned(), |u| u.text()),
                    ),
                    text("In use", in_use_text(self.in_use(path, repo))),
                    text("Created by", self.creator(path)),
                    text("Repo", repo_text),
                ]);
            }
            State::Orphan => {
                item.risk = Risk::High;
                let repo_text = if repo.is_dir() {
                    format!("{repo_text}, which no longer lists it")
                } else if on_missing_disk(repo) {
                    format!("{repo_text}, on a disk that is not connected")
                } else {
                    format!("{repo_text}, which is gone")
                };
                facts.extend([
                    text("Repo", repo_text),
                    text("In use", in_use_text(self.in_use(path, repo))),
                    text("Created by", self.creator(path)),
                ]);
            }
            State::Prunable => {
                let reachable = prunable_folder(path);
                item.risk = if reachable.is_some() {
                    Risk::High
                } else {
                    Risk::Low
                };
                facts.extend([
                    text(
                        "Folder",
                        reachable
                            .unwrap_or("Gone, only the repo's record of it is left")
                            .to_owned(),
                    ),
                    text("Created by", self.creator(path)),
                    text("Repo", repo_text),
                ]);
            }
        }
        facts.append(&mut item.facts);
        item.facts = facts;
    }

    /// How many files and folders have changes git has not committed,
    /// leaving out the ones the catalog ignores. `None` if git cannot tell.
    pub(crate) fn changes(&self, path: &Path) -> Option<u64> {
        let status = self.status(path, &["--ignore-submodules=dirty"])?;
        let mut count = 0;
        let mut entries = status.split('\0');
        while let Some(entry) = entries.next() {
            let (Some(code), Some(changed)) = (entry.get(..2), entry.get(3..)) else {
                continue;
            };
            if code.contains(['R', 'C']) {
                entries.next();
            }
            let ignored = Path::new(changed).iter().any(|name| {
                self.catalog
                    .ignore_changes
                    .iter()
                    .any(|pattern| pattern.matches(name))
            });
            if !ignored {
                count += 1;
            }
        }
        Some(count)
    }

    /// What `git status --porcelain=v1 -z --untracked-files=normal` with
    /// `flags` prints for the worktree at `path`. `None` if git cannot tell.
    ///
    /// `git status` runs the clean filters the repo's config names on files
    /// whose times changed, so each one is set to nothing first. Filters the
    /// user set up for all repos, such as Git LFS, are theirs and stay. A
    /// filter whose name holds `=` cannot be set that way, and git would run
    /// a submodule's own filters, so then git is not asked.
    pub(crate) fn status(&self, path: &Path, flags: &[&str]) -> Option<String> {
        let git = self.git?;
        if path.join(".gitmodules").exists() {
            return None;
        }
        let mut args = Vec::new();
        for name in repo_filters(git, path)? {
            let (_, setting) = name.rsplit_once('.')?;
            if name.contains('=') {
                return None;
            }
            let value = if setting == "required" { "false" } else { "" };
            args.extend(["-c".to_owned(), format!("{name}={value}")]);
        }
        args.extend(
            ["status", "--porcelain=v1", "-z", "--untracked-files=normal"]
                .iter()
                .chain(flags)
                .map(|arg| (*arg).to_owned()),
        );
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match git.ask(path, &args)? {
            Answer::Yes(status) => Some(status),
            Answer::No => None,
        }
    }

    /// The worktree's commits on no remote. Without an upstream, commits
    /// another local branch holds do not count either, since removing a
    /// worktree keeps every branch.
    fn unpushed(&self, path: &Path) -> Option<Unpushed> {
        let git = self.git?;
        if let Answer::Yes(_) =
            git.ask(path, &["rev-parse", "--verify", "--quiet", "@{upstream}"])?
        {
            let Answer::Yes(commits) =
                git.ask(path, &["rev-list", "--count", "@{upstream}..HEAD"])?
            else {
                return None;
            };
            return Some(Unpushed {
                upstream: Upstream::Tracked,
                commits: commits.parse().ok()?,
            });
        }
        let Answer::Yes(branches) = git.ask(
            path,
            &[
                "for-each-ref",
                "--format=%(HEAD)%(refname:strip=2)\t%(upstream)",
                "refs/heads",
            ],
        )?
        else {
            return None;
        };
        let current = branches
            .lines()
            .find_map(|line| line.strip_prefix('*')?.split_once('\t'));
        let (upstream, exclude) = match current {
            Some((branch, "")) => (Upstream::None, Some(format!("--exclude={branch}"))),
            Some((branch, _)) => (Upstream::Gone, Some(format!("--exclude={branch}"))),
            None => (Upstream::Detached, None),
        };
        let mut args = vec!["rev-list", "--count", "HEAD", "--not", "--remotes"];
        args.extend(exclude.as_deref());
        args.push("--branches");
        let Answer::Yes(commits) = git.ask(path, &args)? else {
            return None;
        };
        Some(Unpushed {
            upstream,
            commits: commits.parse().ok()?,
        })
    }

    /// Whether a process works in the worktree or a recent chat used it, or
    /// `None` if the working folders of processes could not be listed. A
    /// chat of the repo around the worktree may have used it too, as Claude
    /// Code's agents do from their own worktrees.
    pub(crate) fn in_use(&self, path: &Path, repo: &Path) -> Option<InUse<'a>> {
        let working = self.working.as_ref()?;
        if working.iter().any(|dir| dir.may_be_in(path)) {
            return Some(InUse::Process);
        }
        if let Some((chats, folder)) = &self.chats {
            let tool = chats.tool.as_str();
            let hours = chats.hours;
            if recent_chat(&folder.join(chat_folder(path)), hours) {
                return Some(InUse::Chat { tool, hours });
            }
            if path.starts_with(repo) && recent_chat(&folder.join(chat_folder(repo)), hours) {
                return Some(InUse::RepoChat { tool, hours });
            }
        }
        Some(InUse::No)
    }

    fn creator(&self, path: &Path) -> String {
        self.creators
            .iter()
            .find(|(_, places)| places.iter().any(|place| place.holds(path)))
            .map_or("By hand", |(name, _)| name)
            .to_owned()
    }
}

/// Who works in a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InUse<'a> {
    No,
    Process,
    /// A chat of `tool` changed in the last `hours`.
    Chat {
        tool: &'a str,
        hours: u64,
    },
    /// A chat of `tool` in the repo around the worktree changed in the last
    /// `hours`, so it may have worked in the worktree too.
    RepoChat {
        tool: &'a str,
        hours: u64,
    },
}

fn in_use_text(in_use: Option<InUse>) -> String {
    match in_use {
        None => UNKNOWN.to_owned(),
        Some(InUse::No) => "No".to_owned(),
        Some(InUse::Process) => "Yes, a process works in it".to_owned(),
        Some(InUse::Chat { tool, hours }) => {
            format!("Yes, a {tool} chat worked in it in the last {hours} hours")
        }
        Some(InUse::RepoChat { tool, hours }) => {
            format!("Maybe, a {tool} chat worked in the repo around it in the last {hours} hours")
        }
    }
}

impl Unpushed {
    fn text(&self) -> String {
        let why = match self.upstream {
            Upstream::Tracked => return count(self.commits),
            Upstream::Gone => "the remote branch it tracked is gone",
            Upstream::None => "its branch has no upstream",
            Upstream::Detached => "no branch is checked out",
        };
        match self.commits {
            0 => format!("None, but {why}"),
            commits => format!("{commits} on no remote or other branch, and {why}"),
        }
    }
}

fn count(count: u64) -> String {
    match count {
        0 => "None".to_owned(),
        count => count.to_string(),
    }
}

fn text(label: &str, value: String) -> Fact {
    Fact {
        label: label.to_owned(),
        value: FactValue::Text(value),
    }
}

/// The name of the folder where Claude Code keeps the chats that worked in
/// `path`: the path with each character but ASCII letters and digits turned
/// into `-`, one for each UTF-16 unit, as JavaScript counts characters.
fn chat_folder(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .flat_map(|char| {
            let (char, times) = if char.is_ascii_alphanumeric() {
                (char, 1)
            } else {
                ('-', char.len_utf16())
            };
            std::iter::repeat_n(char, times)
        })
        .collect()
}

/// Whether a chat in `folder` changed in the last `hours`.
fn recent_chat(folder: &Path, hours: u64) -> bool {
    let Ok(entries) = fs::read_dir(folder) else {
        return false;
    };
    let since = SystemTime::now() - Duration::from_secs(hours * 3600);
    entries.flatten().any(|entry| {
        entry.path().extension() == Some(OsStr::new("jsonl"))
            && entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|changed| changed > since)
    })
}

/// One linked worktree in `git worktree list --porcelain` output.
#[derive(Debug, PartialEq, Eq)]
struct Listed {
    path: PathBuf,
    branch: Option<String>,
    prunable: bool,
}

/// The linked worktrees in `git worktree list --porcelain` output: every
/// entry but the first, which is the repo's own folder.
fn parse_list(text: &str) -> Vec<Listed> {
    text.split("\n\n")
        .skip(1)
        .filter_map(|entry| {
            let mut listed = Listed {
                path: PathBuf::from(entry.lines().next()?.strip_prefix("worktree ")?),
                branch: None,
                prunable: false,
            };
            for line in entry.lines() {
                if let Some(branch) = line.strip_prefix("branch ") {
                    let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
                    listed.branch = Some(branch.to_owned());
                } else if line == "prunable" || line.starts_with("prunable ") {
                    listed.prunable = true;
                }
            }
            Some(listed)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;
    use crate::platform::fake::{FakePlatform, git};

    const CATALOG: &str = r#"
        ignore_changes = [".watchman-cookie-*", ".pnpm-store"]
        chats = { tool = "Claude Code", folder = "~/chats", hours = 12 }

        [[creator]]
        name = "T3 Code"
        paths = ["~/.t3/worktrees"]

        [[creator]]
        name = "Claude Code"
        paths = ["*/.claude/worktrees"]
        "#;

    fn catalog() -> Catalog {
        toml::from_str(CATALOG).unwrap()
    }

    fn fact<'a>(item: &'a Item, label: &str) -> &'a str {
        match &item
            .facts
            .iter()
            .find(|fact| fact.label == label)
            .unwrap()
            .value
        {
            FactValue::Text(text) => text,
            FactValue::Bytes(_) => panic!("{label} is text"),
        }
    }

    fn write_git_file(dir: &Path, text: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(".git"), text).unwrap();
    }

    #[test]
    fn reads_the_repo_of_a_worktree_from_its_git_file() {
        let home = TempDir::new().unwrap();
        let wt = home.path().join("wt");

        write_git_file(&wt, "gitdir: /code/app/.git/worktrees/wt\n");
        assert_eq!(
            link(&wt),
            Some(Link {
                record: PathBuf::from("/code/app/.git/worktrees/wt"),
                repo: PathBuf::from("/code/app"),
            })
        );
        write_git_file(&wt, "gitdir: ../app/.git/worktrees/wt\n");
        assert_eq!(link(&wt).unwrap().repo, home.path().join("app"));
        write_git_file(&wt, "gitdir: /code/app.git/worktrees/wt\n");
        assert_eq!(link(&wt).unwrap().repo, PathBuf::from("/code/app.git"));
    }

    #[test]
    fn a_submodule_or_a_broken_git_file_is_no_worktree() {
        let home = TempDir::new().unwrap();
        let dir = home.path().join("lib");

        write_git_file(&dir, "gitdir: ../.git/modules/lib\n");
        assert_eq!(link(&dir), None);
        let nested = home.path().join("tools/worktrees/lib");
        fs::create_dir_all(home.path().join(".git/modules/tools/worktrees/lib")).unwrap();
        write_git_file(
            &nested,
            "gitdir: ../../../.git/modules/tools/worktrees/lib\n",
        );
        assert_eq!(link(&nested), None);
        write_git_file(&dir, "");
        assert_eq!(link(&dir), None);
        assert_eq!(link(home.path()), None);
    }

    #[test]
    fn reads_every_worktree_but_the_repo_from_git_worktree_list() {
        let text = "worktree /code/app\nHEAD 1\nbranch refs/heads/main\n\n\
                    worktree /tmp/review\nHEAD 2\ndetached\n\n\
                    worktree /code/gone\nHEAD 3\nbranch refs/heads/feat/x\n\
                    prunable gitdir file points to non-existent location\n";

        assert_eq!(
            parse_list(text),
            [
                Listed {
                    path: PathBuf::from("/tmp/review"),
                    branch: None,
                    prunable: false,
                },
                Listed {
                    path: PathBuf::from("/code/gone"),
                    branch: Some("feat/x".to_owned()),
                    prunable: true,
                },
            ]
        );
    }

    /// A repo with one commit, pushed to a remote, so `main` has an upstream.
    fn pushed_repo(platform: &FakePlatform) -> PathBuf {
        let remote = platform.root.join("remote.git");
        let app = platform.root.join("app");
        fs::create_dir_all(&app).unwrap();
        git(&platform.root, &["init", "--quiet", "--bare", "remote.git"]);
        git(&app, &["init", "--quiet", "--initial-branch=main"]);
        git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
        git(&app, &["remote", "add", "origin", remote.to_str().unwrap()]);
        git(&app, &["push", "--quiet", "-u", "origin", "main"]);
        app
    }

    fn worktree(app: &Path, path: &Path, args: &[&str]) -> Item {
        let mut add = vec!["worktree", "add", "--quiet"];
        add.extend(args);
        add.push(path.to_str().unwrap());
        if args.contains(&"--track") {
            add.push("origin/main");
        }
        git(app, &add);
        detect(path).unwrap()
    }

    fn described(platform: &FakePlatform, mut item: Item) -> Item {
        let catalog = catalog();
        let git = Git::find(platform);
        let working = platform.working_folders().ok();
        Facts::new(&catalog, platform, git.as_ref(), working).describe_found(&mut item);
        item
    }

    #[test]
    fn a_clean_pushed_worktree_is_medium_risk_and_changes_or_commits_make_it_high() {
        let platform = FakePlatform::with_git();
        let app = pushed_repo(&platform);
        let clean = platform.root.join("clean");
        let clean_item = worktree(&app, &clean, &["--track", "-b", "clean"]);
        fs::write(clean.join(".watchman-cookie-mac-1"), "").unwrap();
        fs::create_dir_all(clean.join(".pnpm-store/v10")).unwrap();
        fs::write(clean.join(".pnpm-store/v10/index"), "").unwrap();
        let dirty = platform.root.join("dirty");
        let dirty_item = worktree(&app, &dirty, &["--track", "-b", "dirty"]);
        fs::write(dirty.join("notes.md"), "").unwrap();
        let local = platform.root.join("local");
        let local_item = worktree(&app, &local, &["-b", "local"]);
        git(
            &local,
            &["commit", "--quiet", "--allow-empty", "-m", "mine"],
        );
        let merged = platform.root.join("merged");
        let merged_item = worktree(&app, &merged, &["-b", "merged"]);
        git(
            &merged,
            &["commit", "--quiet", "--allow-empty", "-m", "merged"],
        );
        git(&merged, &["push", "--quiet", "-u", "origin", "merged"]);
        git(&app, &["push", "--quiet", "origin", "--delete", "merged"]);

        let clean = described(&platform, clean_item);
        let dirty = described(&platform, dirty_item);
        let local = described(&platform, local_item);
        let merged = described(&platform, merged_item);

        let summary = |item: &Item| {
            (
                item.risk,
                fact(item, "Uncommitted changes").to_owned(),
                fact(item, "Unpushed commits").to_owned(),
            )
        };
        assert_eq!(
            summary(&clean),
            (Risk::Medium, "None".into(), "None".into())
        );
        assert_eq!(summary(&dirty), (Risk::High, "1".into(), "None".into()));
        assert_eq!(
            summary(&local),
            (
                Risk::High,
                "None".into(),
                "1 on no remote or other branch, and its branch has no upstream".into()
            )
        );
        assert_eq!(
            fact(&merged, "Unpushed commits"),
            "1 on no remote or other branch, and the remote branch it tracked is gone"
        );
        assert_eq!(fact(&clean, "Branch"), "clean");
        assert_eq!(fact(&clean, "Repo"), app.to_str().unwrap());
        assert_eq!(clean.group.as_deref(), app.to_str());
    }

    #[test]
    fn counts_as_unpushed_only_commits_no_other_branch_holds_in_a_repo_with_no_remote() {
        let platform = FakePlatform::with_git();
        let app = platform.root.join("app");
        fs::create_dir_all(&app).unwrap();
        git(&app, &["init", "--quiet", "--initial-branch=main"]);
        for message in ["first", "second"] {
            git(&app, &["commit", "--quiet", "--allow-empty", "-m", message]);
        }
        let fresh = platform.root.join("fresh");
        let fresh_item = worktree(&app, &fresh, &["-b", "fresh"]);
        let detached = platform.root.join("detached");
        let detached_item = worktree(&app, &detached, &["--detach"]);
        git(
            &detached,
            &["commit", "--quiet", "--allow-empty", "-m", "loose"],
        );

        let unpushed = [fresh_item, detached_item]
            .map(|item| fact(&described(&platform, item), "Unpushed commits").to_owned());

        assert_eq!(
            unpushed,
            [
                "None, but its branch has no upstream",
                "1 on no remote or other branch, and no branch is checked out",
            ]
        );
    }

    #[test]
    fn counts_new_files_without_running_the_filters_the_repo_config_names() {
        let platform = FakePlatform::with_git();
        let app = platform.root.join("app");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join(".gitattributes"), "a filter=x\n").unwrap();
        fs::write(app.join("a"), "a").unwrap();
        git(&app, &["init", "--quiet", "--initial-branch=main"]);
        git(&app, &["add", "."]);
        git(&app, &["commit", "--quiet", "-m", "first"]);
        let ran = platform.root.join("ran");
        let touch = format!("touch '{}'; cat", ran.display());
        git(&app, &["config", "filter.x.clean", &touch]);
        git(&app, &["config", "filter.x.process", &touch]);
        git(&app, &["config", "status.showUntrackedFiles", "no"]);
        let wt = platform.root.join("wt");
        let item = worktree(&app, &wt, &["-b", "wt"]);
        fs::write(wt.join("a"), "a").unwrap();
        fs::write(wt.join("new.txt"), "").unwrap();
        // Making the worktree ran the filter, as it should.
        let _ = fs::remove_file(&ran);

        let item = described(&platform, item);

        assert!(!ran.exists(), "git ran the repo's clean filter");
        assert_eq!(fact(&item, "Uncommitted changes"), "1");
    }

    #[test]
    fn runs_the_filters_the_user_set_up_for_every_repo() {
        let platform = FakePlatform::with_git();
        let app = platform.root.join("app");
        fs::create_dir_all(&app).unwrap();
        fs::write(app.join(".gitattributes"), "a filter=pointer\n").unwrap();
        fs::write(app.join("a"), "content").unwrap();
        let pointer = ["-c", "filter.pointer.clean=echo pointer"];
        git(&app, &["init", "--quiet", "--initial-branch=main"]);
        git(&app, &[&pointer[..], &["add", "."]].concat());
        git(
            &app,
            &[&pointer[..], &["commit", "--quiet", "-m", "first"]].concat(),
        );
        let wt = platform.root.join("wt");
        let wt_arg = wt.to_str().unwrap();
        git(
            &app,
            &[
                &pointer[..],
                &["worktree", "add", "--quiet", "-b", "wt", wt_arg],
            ]
            .concat(),
        );
        fs::write(
            platform.root.join(".gitconfig"),
            "[filter \"pointer\"]\n\tclean = echo pointer\n",
        )
        .unwrap();
        // As big as the "pointer" it cleans to, so git reads it again.
        fs::write(wt.join("a"), "POINTER\n").unwrap();

        let item = described(&platform, detect(&wt).unwrap());

        assert_eq!(fact(&item, "Uncommitted changes"), "None");
    }

    #[test]
    fn an_orphan_whose_repo_is_on_a_missing_disk_says_so() {
        let platform = FakePlatform::with_git();
        let wt = platform.root.join("wt");
        write_git_file(
            &wt,
            "gitdir: /Volumes/reclaim-test-missing-disk/app/.git/worktrees/wt\n",
        );

        let item = described(&platform, detect(&wt).unwrap());

        assert_eq!(
            fact(&item, "Repo"),
            "/Volumes/reclaim-test-missing-disk/app, on a disk that is not connected"
        );
    }

    #[test]
    fn does_not_count_the_changes_of_a_worktree_with_submodules() {
        let platform = FakePlatform::with_git();
        let app = pushed_repo(&platform);
        let wt = platform.root.join("wt");
        let item = worktree(&app, &wt, &["-b", "wt"]);
        fs::write(wt.join(".gitmodules"), "").unwrap();

        let item = described(&platform, item);

        assert_eq!(fact(&item, "Uncommitted changes"), "Unknown");
        assert_eq!(item.risk, Risk::High);
    }

    #[test]
    fn a_worktree_is_in_use_while_a_process_or_a_recent_chat_works_in_it() {
        let mut platform = FakePlatform::with_git();
        let app = pushed_repo(&platform);
        let busy = platform.root.join("busy");
        let chatted = platform.root.join("chatted");
        let agent = app.join(".claude/worktrees/agent");
        let idle = platform.root.join("idle");
        let items = [
            worktree(&app, &busy, &["-b", "busy"]),
            worktree(&app, &chatted, &["-b", "chatted"]),
            worktree(&app, &agent, &["-b", "agent"]),
            worktree(&app, &idle, &["-b", "idle"]),
        ];
        platform.working_folders = Some(vec![OpenFile::Path(busy.join("src"))]);
        for chatted in [&chatted, &app] {
            let chats = platform.root.join("chats").join(chat_folder(chatted));
            fs::create_dir_all(&chats).unwrap();
            fs::write(chats.join("session.jsonl"), "{}").unwrap();
        }

        let in_use = items
            .clone()
            .map(|item| fact(&described(&platform, item), "In use").to_owned());
        platform.working_folders = None;
        let unknown = described(&platform, items[3].clone());

        assert_eq!(
            in_use,
            [
                "Yes, a process works in it",
                "Yes, a Claude Code chat worked in it in the last 12 hours",
                "Maybe, a Claude Code chat worked in the repo around it in the last 12 hours",
                "No",
            ]
        );
        assert_eq!(fact(&unknown, "In use"), "Unknown");
    }

    #[test]
    fn names_the_chat_folder_as_claude_code_does() {
        assert_eq!(
            chat_folder(Path::new("/Users/me/my_app/.claude/worktrees/a b+é")),
            "-Users-me-my-app--claude-worktrees-a-b--"
        );
    }

    #[test]
    fn names_who_made_a_worktree_from_where_it_lives() {
        let platform = FakePlatform::new();
        let catalog = catalog();
        let facts = Facts::new(&catalog, &platform, None, None);
        let home = &platform.root;

        assert_eq!(
            facts.creator(&home.join(".t3/worktrees/app/t3-1")),
            "T3 Code"
        );
        assert_eq!(
            facts.creator(&home.join("code/app/.claude/worktrees/agent-1")),
            "Claude Code"
        );
        assert_eq!(facts.creator(&home.join(".t3/worktrees")), "By hand");
        assert_eq!(facts.creator(&home.join("code/app-feature")), "By hand");
    }
}
