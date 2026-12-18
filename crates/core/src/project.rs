//! Deleting a whole project or repo folder, the user's own work included,
//! when the user asks for that folder.

use std::fs;
use std::io;
use std::path::Path;

use crate::action::Cleaning;
use crate::git::{Answer, Git};
use crate::worktree::{self, Facts};
use crate::{Item, Risk, StepAction};

/// What a plan always says about deleting a whole project.
pub(crate) const GONE_FOR_GOOD: &str = "Reclaim deletes the whole folder, your own files \
     included. It skips the Trash, so Reclaim cannot bring it back.";

/// Whether items of this kind are whole projects: a folder of the user's
/// work, or a git repo.
pub(crate) fn is_whole(kind: &str) -> bool {
    matches!(kind, "project" | "git-repo")
}

/// How to delete the project `item` whole, or why Reclaim keeps it. The
/// notes say what of the user's work only this folder holds.
pub(crate) fn deletion(facts: &Facts, git: Option<&Git>, item: &Item) -> Result<Cleaning, String> {
    let mut notes = vec![GONE_FOR_GOOD.to_owned()];
    if item.kind == "git-repo" {
        check_worktrees(&item.path)?;
        notes.extend(unsaved_work(facts, git, &item.path));
    }
    Ok(Cleaning {
        action: StepAction::Delete,
        risk: Risk::High,
        identity: None,
        notes,
        size: None,
    })
}

/// Fails when the repo at `repo` has linked worktrees: they keep their
/// commits in its git folder, so deleting it would lose them. A record whose
/// worktree folder is gone counts too, until git prunes it.
fn check_worktrees(repo: &Path) -> Result<(), String> {
    let unreadable = "Reclaim could not read whether worktrees use it, so it keeps it.";
    let git_dir = worktree::git_dir(repo).ok_or(unreadable)?;
    let mut records = match fs::read_dir(git_dir.join("worktrees")) {
        Ok(records) => records,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(unreadable.to_owned()),
    };
    match records.next() {
        None => Ok(()),
        Some(_) => Err(
            "Its worktrees keep their commits in it. Remove them in Worktrees first.".to_owned(),
        ),
    }
}

/// Notes on the work in the repo at `repo` that no remote holds: uncommitted
/// changes, commits on no remote, and stashes. Only counts above zero get a
/// note. When git cannot answer, one note says so.
///
/// `--ignore-missing` lets a repo with no commits, or with no stash, count
/// zero instead of failing.
fn unsaved_work(facts: &Facts, git: Option<&Git>, repo: &Path) -> Vec<String> {
    let count = |args: &[&str]| match git?.ask(repo, args)? {
        Answer::Yes(text) => text.parse::<u64>().ok(),
        Answer::No => None,
    };
    let counts = [
        (
            facts.changes(repo),
            "Uncommitted changes, new files included",
        ),
        (
            count(&[
                "rev-list",
                "--count",
                "--ignore-missing",
                "HEAD",
                "--branches",
                "--not",
                "--remotes",
            ]),
            "Commits on no remote",
        ),
        (
            count(&[
                "rev-list",
                "--walk-reflogs",
                "--count",
                "--ignore-missing",
                "refs/stash",
            ]),
            "Stashes",
        ),
    ];
    let mut notes: Vec<String> = counts
        .iter()
        .filter_map(|(count, label)| match count {
            Some(0) | None => None,
            Some(count) => Some(format!("{label}: {count}. Only this folder holds them.")),
        })
        .collect();
    if counts.iter().any(|(count, _)| count.is_none()) {
        notes.push(
            "Reclaim could not check all of its uncommitted changes, unpushed commits and \
             stashes. Check them yourself before you delete it."
                .to_owned(),
        );
    }
    notes
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;

    use super::*;
    use crate::platform::fake::{FakePlatform, git};
    use crate::{
        ActionKind, Approved, Discovery, ItemId, Plan, PlanError, Registry, StepResult, execute,
        plan,
    };

    const UNCHECKED: &str = "Reclaim could not check all of its uncommitted changes, unpushed \
                             commits and stashes. Check them yourself before you delete it.";

    fn registry(platform: FakePlatform) -> Registry {
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::builtin());
        registry.discover();
        registry
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A repo at `path` in the home folder with one commit.
    fn repo(platform: &FakePlatform, path: &str) -> PathBuf {
        let repo = platform.root.join(path);
        write(&repo.join("readme.md"), "first\n");
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "--quiet", "-m", "first"]);
        repo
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

    fn note(label: &str, count: u64) -> String {
        format!("{label}: {count}. Only this folder holds them.")
    }

    #[test]
    fn projects_and_repos_offer_deleting_them_whole_and_worktrees_do_not() {
        let platform = FakePlatform::with_git();
        write(&platform.root.join("plain/package.json"), "{}");
        let app = repo(&platform, "app");
        let wt = platform.root.join("wt");
        git(
            &app,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "b",
                wt.to_str().unwrap(),
            ],
        );
        let registry = registry(platform);

        let actions = |id: ItemId| registry.find(&id).unwrap().actions;

        let whole = [ActionKind::Reveal, ActionKind::DeleteProject];
        assert_eq!(
            actions(ItemId::new("project", &app.with_file_name("plain"))),
            whole
        );
        assert_eq!(actions(ItemId::new("git-repo", &app)), whole);
        assert_eq!(
            actions(ItemId::new("git-worktree", &wt)),
            [ActionKind::Reveal, ActionKind::RemoveWorktree]
        );
    }

    #[test]
    fn deletes_a_project_whole_in_one_high_risk_step_that_says_so() {
        let platform = FakePlatform::new();
        let app = platform.root.join("code/app");
        write(&app.join("package.json"), "{}");
        write(&app.join("src/index.js"), "console.log(1)");
        write(&app.join("node_modules/dep/index.js"), "");
        let registry = registry(platform);
        let id = ItemId::new("project", &app);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();
        let outcome = execute(&registry, &approve(&plan));

        assert_eq!(plan.steps.len(), 1);
        let step = &plan.steps[0];
        assert_eq!(step.action, StepAction::Delete);
        assert_eq!(step.risk, Risk::High);
        assert_eq!(step.notes, [GONE_FOR_GOOD]);
        assert!(
            matches!(outcome.steps[0].result, StepResult::Done { .. }),
            "{outcome:?}"
        );
        assert!(!app.exists());
    }

    #[test]
    fn notes_the_uncommitted_changes_unpushed_commits_and_stashes_of_a_repo() {
        let platform = FakePlatform::with_git();
        let app = repo(&platform, "app");
        let remote = TempDir::new().unwrap();
        git(remote.path(), &["init", "--quiet", "--bare"]);
        git(
            &app,
            &["remote", "add", "origin", remote.path().to_str().unwrap()],
        );
        git(&app, &["push", "--quiet", "origin", "main"]);
        let registry = registry(platform);
        let id = ItemId::new("git-repo", &app);
        let notes = || {
            plan(&registry, std::slice::from_ref(&id)).unwrap().steps[0]
                .notes
                .clone()
        };

        let pushed = notes();
        git(
            &app,
            &["commit", "--quiet", "--allow-empty", "-m", "second"],
        );
        fs::write(app.join("readme.md"), "changed\n").unwrap();
        git(&app, &["stash", "--quiet"]);
        fs::write(app.join("new.md"), "new\n").unwrap();
        let unsaved = notes();

        assert_eq!(pushed, [GONE_FOR_GOOD]);
        assert_eq!(
            unsaved,
            [
                GONE_FOR_GOOD.to_owned(),
                note("Uncommitted changes, new files included", 1),
                note("Commits on no remote", 1),
                note("Stashes", 1),
            ]
        );
    }

    #[test]
    fn without_git_a_repo_says_reclaim_could_not_check_it() {
        let platform = FakePlatform::new();
        let app = platform.root.join("app");
        fs::create_dir_all(app.join(".git")).unwrap();
        let registry = registry(platform);
        let id = ItemId::new("git-repo", &app);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

        assert_eq!(plan.steps[0].notes, [GONE_FOR_GOOD, UNCHECKED]);
    }

    #[test]
    fn skips_a_repo_whose_work_changed_since_the_plan() {
        let platform = FakePlatform::with_git();
        let app = repo(&platform, "app");
        let registry = registry(platform);
        let id = ItemId::new("git-repo", &app);
        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

        fs::write(app.join("new.md"), "new\n").unwrap();
        let outcome = execute(&registry, &approve(&plan));

        assert!(
            matches!(&outcome.steps[0].result, StepResult::Skipped { reason } if reason.contains("changed since you reviewed")),
            "{outcome:?}"
        );
        assert!(app.join("new.md").exists());
    }

    #[test]
    fn keeps_a_repo_that_its_worktrees_use_even_with_its_git_folder_elsewhere() {
        for separate in [false, true] {
            let platform = FakePlatform::with_git();
            let app = platform.root.join("app");
            fs::create_dir_all(&app).unwrap();
            let git_dir = platform.root.join("modules/app.git");
            fs::create_dir_all(git_dir.parent().unwrap()).unwrap();
            let mut init = vec!["init", "--quiet", "--initial-branch=main"];
            if separate {
                init.extend(["--separate-git-dir", git_dir.to_str().unwrap()]);
            }
            git(&app, &init);
            git(&app, &["commit", "--quiet", "--allow-empty", "-m", "first"]);
            let wt = platform.root.join("wt");
            git(
                &app,
                &[
                    "worktree",
                    "add",
                    "--quiet",
                    "-b",
                    "b",
                    wt.to_str().unwrap(),
                ],
            );
            let registry = registry(platform);
            let id = ItemId::new("git-repo", &app);

            let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

            assert!(plan.steps.is_empty(), "{separate}");
            assert_eq!(
                plan.left_out[0].reason,
                "Its worktrees keep their commits in it. Remove them in Worktrees first.",
                "{separate}"
            );
        }
    }

    #[test]
    fn keeps_a_project_or_repo_that_holds_another_repo() {
        for kind in ["project", "git-repo"] {
            let platform = FakePlatform::new();
            let app = platform.root.join("app");
            write(&app.join("package.json"), "{}");
            if kind == "git-repo" {
                fs::create_dir(app.join(".git")).unwrap();
            }
            fs::create_dir_all(app.join("vendor/lib/.git")).unwrap();
            let registry = registry(platform);
            let id = ItemId::new(kind, &app);

            let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

            assert!(plan.steps.is_empty(), "{kind}");
            assert!(
                plan.left_out[0].reason.contains("another repo or worktree"),
                "{kind}"
            );
            assert!(app.exists());
        }
    }

    #[test]
    fn skips_a_project_that_got_a_repo_inside_after_the_plan() {
        let platform = FakePlatform::new();
        let app = platform.root.join("app");
        write(&app.join("package.json"), "{}");
        let registry = registry(platform);
        let id = ItemId::new("project", &app);
        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

        fs::create_dir_all(app.join("vendor/lib/.git")).unwrap();
        let outcome = execute(&registry, &approve(&plan));

        assert!(
            matches!(&outcome.steps[0].result, StepResult::Skipped { reason } if reason.contains("another repo or worktree")),
            "{outcome:?}"
        );
        assert!(app.exists());
    }

    #[test]
    fn deletes_several_projects_at_once_and_leaves_out_the_junk_inside_them() {
        let platform = FakePlatform::new();
        let app = platform.root.join("app");
        write(&app.join("package.json"), "{}");
        write(&app.join("node_modules/dep/index.js"), "");
        write(&platform.root.join("site/package.json"), "{}");
        let registry = registry(platform);
        let project = ItemId::new("project", &app);
        let junk = ItemId::new("node-modules", &app.join("node_modules"));
        let other = ItemId::new("project", &app.with_file_name("site"));

        let plan = plan(&registry, &[project.clone(), junk.clone(), other.clone()]).unwrap();

        let planned: Vec<_> = plan.steps.iter().map(|step| step.id.clone()).collect();
        assert_eq!(planned, [project, other]);
        assert_eq!(plan.left_out.len(), 1);
        assert_eq!(plan.left_out[0].id, junk);
        assert_eq!(
            plan.left_out[0].reason,
            "It is inside app, which the plan deletes."
        );
        let outcome = execute(&registry, &approve(&plan));
        assert!(
            outcome
                .steps
                .iter()
                .all(|step| matches!(step.result, StepResult::Done { .. })),
            "{outcome:?}"
        );
        assert!(!app.exists());
        assert!(!app.with_file_name("site").exists());
    }

    #[test]
    fn never_plans_a_whole_project_with_another_high_risk_item() {
        let platform = FakePlatform::with_git();
        write(&platform.root.join("site/package.json"), "{}");
        let app = repo(&platform, "app");
        let wt = platform.root.join("wt");
        git(
            &app,
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "b",
                wt.to_str().unwrap(),
            ],
        );
        let registry = registry(platform);
        let project = ItemId::new("project", &wt.with_file_name("site"));
        let worktree = ItemId::new("git-worktree", &wt);

        assert_eq!(
            plan(&registry, &[project, worktree]),
            Err(PlanError::BulkHighRisk {
                names: vec!["wt".to_owned()]
            })
        );
    }
}
