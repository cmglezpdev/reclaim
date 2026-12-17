//! Removing worktrees with git, so their repo forgets them too. Before it
//! removes a worktree that is not safe to delete, Reclaim saves what it holds
//! in a commit under its own refs in the repo.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rayon::prelude::*;
use serde::Serialize;
use specta::Type;

use crate::action::Cleaning;
use crate::detect::Regenerated;
use crate::git::{self, Answer, Git, Head};
use crate::worktree::{self, Facts, InUse, State};
use crate::{FactValue, Item, ItemId, Risk, Safety, StepAction};

/// The longest one git command that backs up or removes a worktree may take.
const TIME_LIMIT: Duration = Duration::from_secs(10 * 60);

/// Where Reclaim keeps its backups in a repo.
const BACKUPS: &str = "refs/reclaim/backups";

/// How many ignored entries a plan names before it counts the rest.
const IGNORED_SHOWN: usize = 5;

pub(crate) const NO_GIT: &str = "Reclaim did not find git in your PATH.";

const NOT_UTF8: &str = "Its path is not valid UTF-8, so Reclaim cannot hand it to git.";

/// What a worktree held, saved in its repo before Reclaim removed it: its
/// uncommitted changes and new files on top of the commit it had checked out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// The repo that keeps it.
    pub repo: PathBuf,
    /// Its ref, such as `refs/reclaim/backups/feature/2026-12-15-101500`.
    pub reference: String,
    /// Commands that bring the worktree back as it was.
    pub restore: String,
}

/// How to remove each worktree among `items` right now, or why Reclaim keeps
/// it. `items` carry verdicts Reclaim has just made. The map leaves out
/// every item that is not a worktree.
pub(crate) fn plan(
    facts: &Facts,
    git: Option<&Git>,
    regenerated: &[Regenerated],
    items: &[Item],
) -> HashMap<ItemId, Result<Cleaning, String>> {
    // Its own threads, as for the verdict: waiting on git must not hold up
    // the threads that measure.
    rayon::ThreadPoolBuilder::new()
        .build()
        .expect("threads to plan worktrees start")
        .install(|| {
            items
                .par_iter()
                .filter_map(|item| {
                    let state = State::of(&item.kind)?;
                    let cleaning = match state {
                        State::Linked | State::Prunable if item.path.to_str().is_none() => {
                            Err(NOT_UTF8.to_owned())
                        }
                        State::Linked => linked(facts, git, regenerated, item),
                        State::Orphan => orphan(facts, item),
                        State::Prunable => match &item.group {
                            Some(repo) => Ok(Cleaning {
                                action: StepAction::PruneWorktree {
                                    repo: PathBuf::from(repo),
                                },
                                risk: Risk::Low,
                                identity: None,
                                notes: Vec::new(),
                                size: None,
                            }),
                            None => Err("Reclaim does not know its repo.".to_owned()),
                        },
                    };
                    Some((item.id.clone(), cleaning))
                })
                .collect()
        })
}

/// Why Reclaim keeps the record of a worktree whose folder git cannot reach,
/// if it does: the folder is there again, or may still hold files, as on a
/// disk that is not connected. Dropping the record would cut it off.
pub(crate) fn folder_left(path: &Path) -> Option<String> {
    if fs::symlink_metadata(path).is_ok() {
        return Some("Its folder is back, so it is more than a record now.".to_owned());
    }
    worktree::prunable_folder(path)
        .map(|folder| format!("{folder}, so Reclaim cannot check what it holds."))
}

/// A linked worktree is removed with `git worktree remove`. One that is not
/// safe to delete is high risk and backed up first. One that is locked, or
/// that a process or a chat works in, is kept.
fn linked(
    facts: &Facts,
    git: Option<&Git>,
    regenerated: &[Regenerated],
    item: &Item,
) -> Result<Cleaning, String> {
    let git = git.ok_or(NO_GIT)?;
    let link = worktree::link(&item.path).ok_or("It is no longer a git worktree.")?;
    if link.record.join("locked").exists() {
        return Err("It is locked. Run git worktree unlock first to remove it.".to_owned());
    }
    // A chat of the repo around it may not have worked in it, so the
    // verdict leaves that unknown and the worktree is backed up instead.
    not_in_use(facts, &item.path, &link.repo, true)?;
    let identity =
        identity(git, &item.path).ok_or("Git cannot tell which commit it has checked out.")?;

    let verdict = item.verdict.as_ref();
    let backup = verdict.is_none_or(|verdict| verdict.safety() != Safety::Safe);
    if backup && worktree::repo_filters(git, &item.path).is_none_or(|filters| !filters.is_empty()) {
        return Err(
            "Its repo's own config names git filters, which a backup would run. Reclaim does \
             not run them, so it keeps it."
                .to_owned(),
        );
    }
    let mut notes = Vec::new();
    if backup {
        let reasons: Vec<&str> = verdict
            .map_or(&[][..], |verdict| verdict.checks())
            .iter()
            .filter(|check| check.safety != Safety::Safe)
            .map(|check| check.text.as_str())
            .collect();
        let reasons = if reasons.is_empty() {
            "Reclaim could not check whether it is safe to delete".to_owned()
        } else {
            reasons.join(". ")
        };
        notes.push(format!(
            "{reasons}. Reclaim first saves its uncommitted work and its commits under \
             {BACKUPS}/{} in {}, so you can restore them.",
            ref_name(&item.path),
            link.repo.display()
        ));
    }
    notes.extend(ignored_note(facts, &item.path, regenerated));
    Ok(Cleaning {
        action: StepAction::RemoveWorktree {
            repo: link.repo,
            backup,
        },
        risk: if backup { Risk::High } else { Risk::Medium },
        identity: Some(identity),
        notes,
        size: None,
    })
}

/// Git no longer knows an orphan, so it can only be deleted like any folder,
/// and nothing can back it up. One whose repo is on a disk that is not
/// connected is kept, since its repo still knows it, and so is one that may
/// be in use.
fn orphan(facts: &Facts, item: &Item) -> Result<Cleaning, String> {
    let link = worktree::link(&item.path).ok_or("It is no longer a git worktree.")?;
    if worktree::on_missing_disk(&link.record) {
        return Err(
            "Its repo is on a disk that is not connected. Connect it to check this worktree."
                .to_owned(),
        );
    }
    not_in_use(facts, &item.path, &link.repo, false)?;
    let mut notes = vec![
        "Git no longer knows this folder, so Reclaim cannot back up what it holds. \
         Everything in it is deleted, ignored files too."
            .to_owned(),
    ];
    notes.extend(
        item.facts
            .iter()
            .filter(|fact| fact.label == worktree::REPAIR)
            .find_map(|fact| match &fact.value {
                FactValue::Text(text) => Some(text.clone()),
                FactValue::Bytes(_) => None,
            }),
    );
    Ok(Cleaning {
        action: StepAction::Delete,
        risk: Risk::High,
        identity: None,
        notes,
        size: None,
    })
}

/// Fails when the worktree at `path` may be in use, or when Reclaim cannot
/// tell. When it is backed up first, a chat that worked in its repo, maybe
/// not in it, does not keep it.
fn not_in_use(facts: &Facts, path: &Path, repo: &Path, backed_up: bool) -> Result<(), String> {
    match facts.in_use(path, repo) {
        Some(InUse::No) => Ok(()),
        Some(InUse::RepoChat { .. }) if backed_up => Ok(()),
        Some(InUse::Process) => Err("It is in use: a process works in it.".to_owned()),
        Some(InUse::Chat { tool, hours }) => Err(format!(
            "It is in use: a {tool} chat worked in it in the last {hours} hours."
        )),
        Some(InUse::RepoChat { tool, hours }) => Err(format!(
            "It may be in use: a {tool} chat worked in its repo in the last {hours} hours, \
             and nothing can back it up."
        )),
        None => Err("Reclaim could not check whether a process works in it.".to_owned()),
    }
}

/// What the worktree at `path` has checked out: its branch, if any, and its
/// commit. `None` if git cannot tell.
pub(crate) fn identity(git: &Git, path: &Path) -> Option<String> {
    let Answer::Yes(commit) = git.ask(path, &["rev-parse", "--verify", "--quiet", "HEAD"])? else {
        return None;
    };
    Some(match git::head(Some(git), path)? {
        Head::Branch(branch) => format!("branch {branch} at {commit}"),
        Head::Detached => format!("no branch, at {commit}"),
    })
}

/// What the plan says about the files git ignores in the worktree, which
/// `git worktree remove` deletes without a word. Leaves out what tools make
/// again, such as `node_modules` next to `package.json`, but not what is
/// inside a folder of that name.
fn ignored_note(facts: &Facts, path: &Path, regenerated: &[Regenerated]) -> Option<String> {
    let Some(status) = facts.status(path, &["--ignored=matching"]) else {
        return Some(
            "Reclaim could not list the files git ignores in it. They are deleted too, \
             and nothing backs them up."
                .to_owned(),
        );
    };
    let ignored: Vec<&str> = status
        .split('\0')
        .filter_map(|entry| entry.strip_prefix("!! "))
        .filter(|entry| {
            let entry = path.join(entry);
            !regenerated.iter().any(|junk| junk.holds(&entry))
        })
        .collect();
    let (shown, rest) = ignored.split_at(ignored.len().min(IGNORED_SHOWN));
    let names = match rest.len() {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    };
    match ignored.len() {
        0 => None,
        1 => Some(format!(
            "Git ignores {names}, so it is deleted too, and nothing backs it up."
        )),
        _ => Some(format!(
            "Git ignores {names}, so they are deleted too, and nothing backs them up."
        )),
    }
}

/// Saves the worktree at `path` in a commit on top of the one it has checked
/// out, with every change and new file but the ignored ones, and points a
/// ref of Reclaim's in `repo` at it.
///
/// Uses an index of its own, so the user's staged changes and stashes stay
/// as they are.
pub(crate) fn back_up(git: &Git, repo: &Path, path: &Path) -> Result<Backup, String> {
    let link = worktree::link(path).ok_or("It is no longer a git worktree.")?;
    let index = link.record.join("reclaim-backup-index");
    let saved = save(git, path, &link.record.join("index"), &index);
    let _ = fs::remove_file(&index);
    let commit = saved?;
    let date = git.run(
        path,
        &[
            "show",
            "-s",
            "--format=%cd",
            "--date=format:%Y-%m-%d-%H%M%S",
            &commit,
        ],
        &[],
        TIME_LIMIT,
    )?;
    let reference = format!("{BACKUPS}/{}/{date}-{}", ref_name(path), &commit[..7]);
    // An empty old value makes git refuse to replace a backup with the same name.
    git.run(
        path,
        &["update-ref", &reference, &commit, ""],
        &[],
        TIME_LIMIT,
    )?;
    let branch = match git::head(Some(git), path) {
        Some(Head::Branch(branch)) => Some(branch),
        _ => None,
    };
    Ok(Backup {
        restore: restore(repo, path, &reference, branch.as_deref()),
        repo: repo.to_owned(),
        reference,
    })
}

/// Builds the backup commit with `index`, starting from a copy of the
/// worktree's own index at `own` so git hashes only the files that changed,
/// and returns its id.
fn save(git: &Git, path: &Path, own: &Path, index: &Path) -> Result<String, String> {
    let with_index = [("GIT_INDEX_FILE", index.as_os_str())];
    if fs::copy(own, index).is_err() {
        git.run(path, &["read-tree", "HEAD"], &with_index, TIME_LIMIT)?;
    }
    git.run(path, &["add", "--all"], &with_index, TIME_LIMIT)?;
    let tree = git.run(path, &["write-tree"], &with_index, TIME_LIMIT)?;
    let reclaim = OsStr::new("Reclaim");
    let email = OsStr::new("reclaim@localhost");
    let message = format!("Reclaim backup of {} before removing it", path.display());
    git.run(
        path,
        &["commit-tree", &tree, "-p", "HEAD", "-m", &message],
        &[
            ("GIT_AUTHOR_NAME", reclaim),
            ("GIT_AUTHOR_EMAIL", email),
            ("GIT_COMMITTER_NAME", reclaim),
            ("GIT_COMMITTER_EMAIL", email),
        ],
        TIME_LIMIT,
    )
}

/// Removes the worktree at `path` from `repo` with git: its folder, if it
/// still has one, and the repo's record of it. Removes it even with changes,
/// so call it only once they are backed up or known to be none. A locked
/// worktree stays.
pub(crate) fn remove(git: &Git, repo: &Path, path: &Path) -> Result<(), String> {
    let path = path.to_str().ok_or(NOT_UTF8)?;
    git.run(
        repo,
        &["worktree", "remove", "--force", path],
        &[],
        TIME_LIMIT,
    )
    .map(|_| ())
}

/// The worktree's folder name as a ref name: letters, digits, `-` and `_`.
fn ref_name(path: &Path) -> String {
    let name: String = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if name.is_empty() {
        "worktree".to_owned()
    } else {
        name
    }
}

/// Shell commands that make the worktree again from its backup: check out
/// the backup, step back to the commit it was on, keeping the files, and
/// go back to its branch.
fn restore(repo: &Path, path: &Path, reference: &str, branch: Option<&str>) -> String {
    let repo = quote(&repo.to_string_lossy());
    let path = quote(&path.to_string_lossy());
    let mut commands = format!(
        "git -C {repo} worktree add --detach {path} {reference} && \
         git -C {path} reset --quiet HEAD~1"
    );
    if let Some(branch) = branch {
        // The branch may be gone by then, as after its pull request merged.
        let branch = quote(branch);
        commands.push_str(&format!(
            " && {{ git -C {path} switch {branch} || git -C {path} switch -c {branch} || \
             echo 'The changes are back, with no branch checked out: {branch} moved since.'; }}"
        ));
    }
    commands
}

/// `text` in single quotes for a shell.
pub(crate) fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    use super::*;
    use crate::history::HISTORY_FILE;
    use crate::platform::fake::{FakePlatform, git};
    use crate::{Approved, Discovery, OpenFile, Plan, PlanError, Registry, StepResult, execute};

    /// Runs the real `git` in `dir` and returns what it printed.
    fn output(dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    }

    /// A repo on GitHub, as far as its remote URL says, that ignores `.env`
    /// and `node_modules`, with a worktree per branch.
    fn repo_with_worktrees(platform: &FakePlatform, branches: &[&str]) -> (PathBuf, Vec<PathBuf>) {
        let app = platform.root.join("app");
        fs::create_dir_all(&app).unwrap();
        git(&app, &["init", "--quiet", "--initial-branch=main"]);
        fs::write(app.join(".gitignore"), ".env\nnode_modules\n").unwrap();
        fs::write(app.join("readme.md"), "first\n").unwrap();
        fs::write(app.join("package.json"), "{}").unwrap();
        git(&app, &["add", "."]);
        git(&app, &["commit", "--quiet", "-m", "first"]);
        git(
            &app,
            &["remote", "add", "origin", "git@github.com:me/app.git"],
        );
        let worktrees = branches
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
                path
            })
            .collect();
        (app, worktrees)
    }

    /// Puts a `gh` in the fake `PATH` that is signed in and says the pull
    /// request of each worktree's branch was merged at its current commit.
    fn merged_on_github(platform: &FakePlatform, worktrees: &[&Path]) {
        let cases: String = worktrees
            .iter()
            .map(|path| {
                let branch = output(path, &["branch", "--show-current"]);
                let head = output(path, &["rev-parse", "HEAD"]);
                format!(
                    "--head={branch}) echo '[{{\"number\": 1, \"state\": \"MERGED\", \
                     \"headRefOid\": \"{head}\", \"isCrossRepository\": false}}]' ;;\n"
                )
            })
            .collect();
        platform.install_tool(
            "gh",
            &format!(
                "case \"$1\" in\n  auth) exit 0 ;;\n  pr) for arg; do case \"$arg\" in\n\
                 {cases}--head=*) echo '[]' ;;\n  esac; done ;;\nesac"
            ),
        );
    }

    fn registry(platform: FakePlatform) -> Registry {
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::builtin());
        registry.discover();
        registry
    }

    fn worktree_id(path: &Path) -> ItemId {
        ItemId::new("git-worktree", path)
    }

    /// What the user approves when they press the button under `plan`.
    fn approve(plan: &Plan) -> Vec<Approved> {
        plan.steps
            .iter()
            .map(|step| Approved {
                id: step.id.clone(),
                identity: step.identity.clone(),
                notes: step.notes.clone(),
            })
            .collect()
    }

    #[test]
    fn backs_up_a_dirty_worktree_then_removes_it_and_the_backup_restores_it() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["dirty"]);
        let wt = &worktrees[0];
        fs::write(wt.join("readme.md"), "changed\n").unwrap();
        fs::write(wt.join("notes.md"), "new\n").unwrap();
        fs::write(wt.join(".env"), "SECRET=1\n").unwrap();
        fs::create_dir_all(wt.join("node_modules/dep")).unwrap();
        fs::write(wt.join("node_modules/dep/index.js"), "").unwrap();
        git(wt, &["add", "notes.md"]);
        let history = platform.data.join(HISTORY_FILE);
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(wt)]).unwrap();
        let outcome = execute(&registry, &approve(&plan));

        let step = &plan.steps[0];
        assert_eq!(
            step.action,
            StepAction::RemoveWorktree {
                repo: app.clone(),
                backup: true
            }
        );
        assert_eq!(step.risk, Risk::High);
        assert!(
            step.notes
                .iter()
                .any(|note| note.contains("2 uncommitted changes"))
        );
        assert!(
            step.notes
                .iter()
                .any(|note| note.contains("Git ignores .env,"))
        );
        assert!(!step.notes.iter().any(|note| note.contains("node_modules")));

        assert!(matches!(outcome.steps[0].result, StepResult::Done { .. }));
        assert!(!wt.exists());
        assert!(!output(&app, &["worktree", "list"]).contains("wt-dirty"));
        let backup = outcome.steps[0].backup.clone().unwrap();
        assert!(
            backup
                .reference
                .starts_with("refs/reclaim/backups/wt-dirty/")
        );
        let saved = output(&app, &["rev-parse", &backup.reference]);
        assert!(backup.reference.ends_with(&format!("-{}", &saved[..7])));
        assert_eq!(
            output(&app, &["ls-tree", "-r", "--name-only", &backup.reference]),
            ".gitignore\nnotes.md\npackage.json\nreadme.md"
        );
        assert_eq!(output(&app, &["stash", "list"]), "");
        assert!(
            fs::read_to_string(history)
                .unwrap()
                .contains(&backup.reference)
        );

        // Its pull request merged, so the user deleted its branch.
        git(&app, &["branch", "--quiet", "-D", "dirty"]);
        let restored = Command::new("sh")
            .args(["-c", &backup.restore])
            .status()
            .unwrap();
        assert!(restored.success(), "{}", backup.restore);
        assert_eq!(
            fs::read_to_string(wt.join("readme.md")).unwrap(),
            "changed\n"
        );
        assert_eq!(fs::read_to_string(wt.join("notes.md")).unwrap(), "new\n");
        assert_eq!(output(wt, &["branch", "--show-current"]), "dirty");
    }

    #[test]
    fn removes_safe_worktrees_together_without_a_backup() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["one", "two"]);
        merged_on_github(&platform, &[&worktrees[0], &worktrees[1]]);
        let registry = registry(platform);
        let ids: Vec<ItemId> = worktrees.iter().map(|path| worktree_id(path)).collect();

        let plan = crate::plan(&registry, &ids).unwrap();
        let outcome = execute(&registry, &approve(&plan));

        assert!(plan.steps.iter().all(|step| step.risk == Risk::Medium
            && step.action
                == StepAction::RemoveWorktree {
                    repo: app.clone(),
                    backup: false
                }));
        assert!(outcome.steps.iter().all(|step| step.backup.is_none()
            && matches!(step.result, StepResult::Done { .. })));
        assert!(worktrees.iter().all(|path| !path.exists()));
        assert_eq!(output(&app, &["for-each-ref", "refs/reclaim"]), "");
    }

    #[test]
    fn removes_a_safe_worktree_with_a_ds_store_and_skips_one_with_new_changes() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["finder", "edited"]);
        merged_on_github(&platform, &[&worktrees[0], &worktrees[1]]);
        fs::write(worktrees[0].join(".DS_Store"), "").unwrap();
        let registry = registry(platform);
        let ids: Vec<ItemId> = worktrees.iter().map(|path| worktree_id(path)).collect();

        let plan = crate::plan(&registry, &ids).unwrap();
        fs::write(worktrees[1].join("notes.md"), "new\n").unwrap();
        let outcome = execute(&registry, &approve(&plan));

        let result = |path: &Path| {
            let id = worktree_id(path);
            &outcome
                .steps
                .iter()
                .find(|step| step.id == id)
                .unwrap()
                .result
        };
        assert!(
            matches!(result(&worktrees[0]), StepResult::Done { .. }),
            "{:?}",
            result(&worktrees[0])
        );
        assert_eq!(
            result(&worktrees[1]),
            &StepResult::Skipped {
                reason: "It is high risk now, but was not when you reviewed the plan. Clean it \
                         on its own."
                    .to_owned()
            }
        );
        assert!(!worktrees[0].exists());
        assert!(worktrees[1].join("notes.md").exists());
        assert_eq!(output(&app, &["for-each-ref", "refs/reclaim"]), "");
    }

    #[test]
    fn warns_about_ignored_files_that_only_share_a_name_with_build_output() {
        let platform = FakePlatform::with_git();
        let (_, worktrees) = repo_with_worktrees(&platform, &["named"]);
        let wt = &worktrees[0];
        fs::write(wt.join(".gitignore"), ".env\nnode_modules\n*.key\n").unwrap();
        fs::create_dir_all(wt.join("build")).unwrap();
        fs::write(wt.join("build/release.key"), "").unwrap();
        fs::create_dir_all(wt.join("tools/node_modules")).unwrap();
        fs::write(wt.join("tools/node_modules/patched.js"), "").unwrap();
        fs::create_dir_all(wt.join("node_modules/dep")).unwrap();
        fs::write(wt.join("node_modules/dep/index.js"), "").unwrap();
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(wt)]).unwrap();

        assert!(
            plan.steps[0].notes.contains(
                &"Git ignores build/release.key, tools/node_modules/, so they are deleted too, \
                  and nothing backs them up."
                    .to_owned()
            ),
            "{:?}",
            plan.steps[0].notes
        );
    }

    #[test]
    fn never_runs_the_filters_the_repo_config_names() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["safe", "dirty"]);
        merged_on_github(&platform, &[&worktrees[0]]);
        let ran = platform.root.join("ran");
        let touch = format!("touch '{}'; cat", ran.display());
        git(&app, &["config", "filter.x.clean", &touch]);
        fs::write(app.join(".git/info/attributes"), "readme.md filter=x\n").unwrap();
        for wt in &worktrees {
            fs::write(wt.join("readme.md"), "first\n").unwrap();
            fs::write(wt.join(".env"), "").unwrap();
        }
        fs::write(worktrees[1].join("notes.md"), "new\n").unwrap();
        let registry = registry(platform);

        let safe = crate::plan(&registry, &[worktree_id(&worktrees[0])]).unwrap();
        let dirty = crate::plan(&registry, &[worktree_id(&worktrees[1])]).unwrap();

        assert!(!ran.exists(), "git ran the repo's clean filter");
        assert!(
            safe.steps[0]
                .notes
                .iter()
                .any(|note| note.starts_with("Git ignores .env,")),
            "{:?}",
            safe.steps[0].notes
        );
        assert_eq!(
            dirty.left_out[0].reason,
            "Its repo's own config names git filters, which a backup would run. Reclaim does not \
             run them, so it keeps it."
        );
    }

    #[test]
    fn keeps_a_worktree_that_holds_another_repo_or_worktree() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["outer", "cloned"]);
        let inner = worktrees[0].join("inner");
        git(
            &app,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "inner",
                inner.to_str().unwrap(),
            ],
        );
        let registry = registry(platform);
        let plan = crate::plan(&registry, &[worktree_id(&worktrees[1])]).unwrap();
        // Made after the review, where git ignores it and no search saw it.
        let nested = worktrees[1].join("node_modules/vendor");
        fs::create_dir_all(&nested).unwrap();
        git(&nested, &["init", "--quiet"]);

        let left_out = crate::plan(&registry, &[worktree_id(&worktrees[0])])
            .unwrap()
            .left_out;
        let outcome = execute(&registry, &approve(&plan));

        let holds = "It holds a submodule, or another repo or worktree, whose commits removing \
                     it could lose. Deinit, move or remove that one first.";
        assert_eq!(left_out[0].reason, holds);
        assert_eq!(
            outcome.steps[0].result,
            StepResult::Skipped {
                reason: holds.to_owned()
            }
        );
        assert!(inner.exists() && nested.join(".git").exists());
        assert_eq!(output(&app, &["for-each-ref", "refs/reclaim"]), "");
    }

    #[test]
    fn keeps_an_orphan_in_use_and_a_worktree_it_cannot_check() {
        let mut platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["orphan"]);
        fs::rename(&app, platform.root.join("moved-app")).unwrap();
        platform.working_folders = Some(vec![OpenFile::Path(worktrees[0].clone())]);
        let orphan = ItemId::new("orphan-worktree", &worktrees[0]);
        let in_use = crate::plan(&registry(platform), &[orphan])
            .unwrap()
            .left_out;

        let mut platform = FakePlatform::with_git();
        let (_, worktrees) = repo_with_worktrees(&platform, &["unchecked"]);
        platform.working_folders = None;
        let unchecked = crate::plan(&registry(platform), &[worktree_id(&worktrees[0])])
            .unwrap()
            .left_out;

        assert_eq!(in_use[0].reason, "It is in use: a process works in it.");
        assert_eq!(
            unchecked[0].reason,
            "Reclaim could not check whether a process works in it."
        );
    }

    #[test]
    fn skips_a_worktree_whose_ignored_files_changed_after_the_review() {
        let platform = FakePlatform::with_git();
        let (_, worktrees) = repo_with_worktrees(&platform, &["secret"]);
        let wt = &worktrees[0];
        merged_on_github(&platform, &[wt]);
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(wt)]).unwrap();
        fs::write(wt.join(".env"), "SECRET=1\n").unwrap();
        let outcome = execute(&registry, &approve(&plan));

        assert_eq!(
            outcome.steps[0].result,
            StepResult::Skipped {
                reason: "What Reclaim found about it changed since you reviewed the plan, such as \
                         the files git ignores in it. Review it again."
                    .to_owned()
            }
        );
        assert!(wt.join(".env").exists());
    }

    #[test]
    fn says_how_to_repair_a_worktree_that_moved_inside_its_repo() {
        let platform = FakePlatform::with_git();
        let (app, _) = repo_with_worktrees(&platform, &[]);
        fs::write(app.join(".gitignore"), ".env\nnode_modules\ninner\n").unwrap();
        git(&app, &["commit", "--quiet", "-am", "ignore inner"]);
        let inner = app.join("inner");
        git(
            &app,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "inner",
                inner.to_str().unwrap(),
            ],
        );
        let moved = platform.root.join("moved-app");
        fs::rename(&app, &moved).unwrap();
        let registry = registry(platform);
        let inner = moved.join("inner");

        let plan = crate::plan(&registry, &[ItemId::new("orphan-worktree", &inner)]).unwrap();

        let repair = plan.steps[0]
            .notes
            .iter()
            .find(|note| note.contains("worktree repair"))
            .unwrap_or_else(|| panic!("{:?}", plan.steps[0].notes));
        let command = repair.split("run: ").nth(1).unwrap();
        let repaired = Command::new("sh").args(["-c", command]).status().unwrap();
        assert!(repaired.success(), "{command}");
        assert_eq!(output(&inner, &["branch", "--show-current"]), "inner");
    }

    #[test]
    fn warns_about_an_ignored_venv_that_may_hold_packages_installed_by_hand() {
        let platform = FakePlatform::with_git();
        let (_, worktrees) = repo_with_worktrees(&platform, &["python"]);
        let wt = &worktrees[0];
        fs::write(wt.join(".gitignore"), ".env\nnode_modules\n.venv\n").unwrap();
        fs::write(wt.join("pyproject.toml"), "").unwrap();
        fs::create_dir_all(wt.join(".venv/lib")).unwrap();
        fs::write(wt.join(".venv/lib/by-hand.py"), "").unwrap();
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(wt)]).unwrap();

        assert!(
            plan.steps[0]
                .notes
                .iter()
                .any(|note| note.starts_with("Git ignores .venv/,")),
            "{:?}",
            plan.steps[0].notes
        );
    }

    #[test]
    fn plans_a_worktree_that_is_not_safe_only_on_its_own() {
        let platform = FakePlatform::with_git();
        let (_, worktrees) = repo_with_worktrees(&platform, &["safe", "open"]);
        merged_on_github(&platform, &[&worktrees[0]]);
        let registry = registry(platform);
        let ids: Vec<ItemId> = worktrees.iter().map(|path| worktree_id(path)).collect();

        assert_eq!(
            crate::plan(&registry, &ids),
            Err(PlanError::BulkHighRisk {
                names: vec!["wt-open".to_owned()]
            })
        );
    }

    #[test]
    fn skips_a_worktree_whose_commit_changed_after_the_review() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["busy"]);
        let wt = &worktrees[0];
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(wt)]).unwrap();
        git(
            wt,
            &["commit", "--quiet", "--allow-empty", "-m", "an agent"],
        );
        let outcome = execute(&registry, &approve(&plan));

        let StepResult::Skipped { reason } = &outcome.steps[0].result else {
            panic!("the step is skipped");
        };
        assert!(
            reason.starts_with("It changed since you reviewed the plan."),
            "{reason}"
        );
        assert!(wt.exists());
        assert_eq!(output(&app, &["for-each-ref", "refs/reclaim"]), "");
    }

    #[test]
    fn keeps_a_worktree_that_is_in_use_or_locked() {
        let mut platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["used", "locked"]);
        platform.working_folders = Some(vec![OpenFile::Path(worktrees[0].join("src"))]);
        git(&app, &["worktree", "lock", worktrees[1].to_str().unwrap()]);
        let registry = registry(platform);

        let reasons: Vec<String> = worktrees
            .iter()
            .map(|path| {
                let plan = crate::plan(&registry, &[worktree_id(path)]).unwrap();
                assert!(plan.steps.is_empty());
                plan.left_out[0].reason.clone()
            })
            .collect();

        assert_eq!(
            reasons,
            [
                "It is in use: a process works in it.",
                "It is locked. Run git worktree unlock first to remove it.",
            ]
        );
    }

    #[test]
    fn prunes_only_the_record_of_the_worktree_it_was_asked_to() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["gone", "also-gone"]);
        for path in &worktrees {
            fs::remove_dir_all(path).unwrap();
        }
        let registry = registry(platform);
        let id = ItemId::new("prunable-worktree", &worktrees[0]);

        let plan = crate::plan(&registry, std::slice::from_ref(&id)).unwrap();
        let outcome = execute(&registry, &approve(&plan));

        assert_eq!(
            plan.steps[0].action,
            StepAction::PruneWorktree { repo: app.clone() }
        );
        assert_eq!(plan.steps[0].risk, Risk::Low);
        assert!(matches!(outcome.steps[0].result, StepResult::Done { .. }));
        let listed = output(&app, &["worktree", "list"]);
        assert!(!listed.contains("wt-gone "), "{listed}");
        assert!(listed.contains("wt-also-gone"), "{listed}");
    }

    #[test]
    fn says_how_to_repair_an_orphan_whose_repo_moved_and_deletes_it_alone() {
        let platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["o'moved"]);
        let wt = &worktrees[0];
        let moved = platform.root.join("moved-app");
        fs::rename(&app, &moved).unwrap();
        let registry = registry(platform);
        let id = ItemId::new("orphan-worktree", wt);

        let plan = crate::plan(&registry, std::slice::from_ref(&id)).unwrap();

        let step = &plan.steps[0];
        assert_eq!((&step.action, step.risk), (&StepAction::Delete, Risk::High));
        let repair = step
            .notes
            .iter()
            .find(|note| note.contains("worktree repair"))
            .unwrap();
        let command = repair.split("run: ").nth(1).unwrap();
        let repaired = Command::new("sh").args(["-c", command]).status().unwrap();
        assert!(repaired.success(), "{command}");
        assert_eq!(output(wt, &["branch", "--show-current"]), "o'moved");
    }

    #[test]
    fn keeps_the_record_of_a_worktree_whose_folder_it_cannot_read() {
        let platform = FakePlatform::with_git();
        let (app, _) = repo_with_worktrees(&platform, &[]);
        let shut = platform.root.join("shut");
        let wt = shut.join("wt");
        fs::create_dir(&shut).unwrap();
        git(
            &app,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "shut",
                wt.to_str().unwrap(),
            ],
        );
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
        let registry = registry(platform);
        let id = ItemId::new("prunable-worktree", &wt);

        let plan = crate::plan(&registry, std::slice::from_ref(&id));
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();

        let plan = plan.unwrap();
        assert!(plan.steps.is_empty());
        assert_eq!(
            plan.left_out[0].reason,
            "Blocked by its permissions or by macOS privacy settings, so Reclaim cannot \
             check what it holds."
        );
        assert!(output(&app, &["worktree", "list"]).contains("shut/wt"));
    }

    #[test]
    fn leaves_out_what_is_inside_a_worktree_the_plan_removes() {
        let platform = FakePlatform::with_git();
        let (_, worktrees) = repo_with_worktrees(&platform, &["one"]);
        let wt = &worktrees[0];
        fs::create_dir_all(wt.join("node_modules/dep")).unwrap();
        fs::write(wt.join("node_modules/dep/index.js"), "").unwrap();
        merged_on_github(&platform, &[wt]);
        let registry = registry(platform);
        let modules = registry
            .items()
            .into_iter()
            .find(|item| item.path == wt.join("node_modules"))
            .unwrap();

        let plan = crate::plan(&registry, &[modules.id.clone(), worktree_id(wt)]).unwrap();

        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].id, worktree_id(wt));
        assert_eq!(
            plan.left_out,
            [crate::LeftOut {
                id: modules.id,
                reason: "It is inside wt-one, which the plan deletes.".to_owned(),
            }]
        );
    }

    #[test]
    fn skips_a_worktree_with_a_file_open_inside_it_and_backs_up_nothing() {
        let mut platform = FakePlatform::with_git();
        let (app, worktrees) = repo_with_worktrees(&platform, &["open"]);
        let wt = &worktrees[0];
        platform.open_files = vec![Some(vec![OpenFile::Path(wt.join("readme.md"))])];
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(wt)]).unwrap();
        let outcome = execute(&registry, &approve(&plan));

        let StepResult::Skipped { reason } = &outcome.steps[0].result else {
            panic!("the step is skipped");
        };
        assert!(reason.starts_with("It is in use:"), "{reason}");
        assert!(wt.exists());
        assert_eq!(output(&app, &["for-each-ref", "refs/reclaim"]), "");
    }

    #[test]
    fn backs_up_a_worktree_that_a_chat_of_its_repo_may_have_used() {
        let platform = FakePlatform::with_git();
        let (app, _) = repo_with_worktrees(&platform, &[]);
        let wt = app.join(".claude/worktrees/agent");
        git(
            &app,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "agent",
                wt.to_str().unwrap(),
            ],
        );
        let chat_folder: String = app
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let chats = platform.root.join(".claude/projects").join(chat_folder);
        fs::create_dir_all(&chats).unwrap();
        fs::write(chats.join("chat.jsonl"), "{}").unwrap();
        let registry = registry(platform);

        let plan = crate::plan(&registry, &[worktree_id(&wt)]).unwrap();

        let step = &plan.steps[0];
        assert_eq!(
            (&step.action, step.risk),
            (
                &StepAction::RemoveWorktree {
                    repo: app,
                    backup: true
                },
                Risk::High
            )
        );
        assert!(
            step.notes
                .iter()
                .any(|note| note.contains("chat worked in the repo around it")),
            "{:?}",
            step.notes
        );
    }
}
