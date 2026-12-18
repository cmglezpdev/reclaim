use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{Dir, Mode, OFlags};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::git::Git;
use crate::history::{History, HistoryEntry};
use crate::measure::measure_whole;
use crate::project;
use crate::removal::{self, NO_GIT};
use crate::snapshot;
use crate::worktree;
use crate::{
    ActionKind, Backup, Bytes, Item, ItemId, Locate, Measurement, OpenFile, Platform, Registry,
    Risk, ToolCommand,
};

const CLEAN_TIME_LIMIT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub steps: Vec<PlanStep>,
    pub left_out: Vec<LeftOut>,
    pub total: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanStep {
    pub id: ItemId,
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
    pub action: StepAction,
    pub size: Bytes,
    pub risk: Risk,
    pub identity: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepAction {
    Delete,
    RunTool {
        command: ToolCommand,
        executable: PathBuf,
        locate: Locate,
    },
    RemoveWorktree {
        repo: PathBuf,
        backup: bool,
    },
    /// Uses `git worktree remove`, which drops only this record, where
    /// `git worktree prune` would drop every stale one.
    PruneWorktree {
        repo: PathBuf,
    },
    Docker {
        command: ToolCommand,
        executable: PathBuf,
    },
}

pub(crate) struct Cleaning {
    pub action: StepAction,
    pub risk: Risk,
    pub identity: Option<String>,
    pub notes: Vec<String>,
    pub size: Option<Bytes>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub id: ItemId,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlanError {
    BulkHighRisk { names: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Approved {
    pub id: ItemId,
    pub identity: Option<String>,
    pub notes: Vec<String>,
}

impl From<ItemId> for Approved {
    fn from(id: ItemId) -> Self {
        Self {
            id,
            identity: None,
            notes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub steps: Vec<StepOutcome>,
    pub estimated: Bytes,
    pub freed: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StepOutcome {
    pub id: ItemId,
    pub result: StepResult,
    pub backup: Option<Backup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepResult {
    Done { freed: Bytes },
    Skipped { reason: String },
    Failed { error: String, freed: Bytes },
}

pub fn plan(registry: &Registry, ids: &[ItemId]) -> Result<Plan, PlanError> {
    let (items, mut left_out) = select(registry, ids);
    let high_risk: Vec<String> = items
        .iter()
        .filter(|item| risky_in_bulk(items.len())(item))
        .map(|(item, _)| item.name.clone())
        .collect();
    if !high_risk.is_empty() {
        return Err(PlanError::BulkHighRisk { names: high_risk });
    }
    let mut steps: Vec<PlanStep> = Vec::new();
    for (item, cleaning) in items {
        let outer = steps
            .iter()
            .find(|outer| outer.action.deletes_folder() && item.path.starts_with(&outer.path));
        let reason = match outer {
            Some(outer) => Some(format!(
                "It is inside {}, which the plan deletes.",
                outer.name
            )),
            None => off_limits_for(&cleaning.action, &item.path, registry.platform()),
        };
        match reason {
            Some(reason) => left_out.push(LeftOut {
                id: item.id,
                reason,
            }),
            None => {
                let measurement = measure_for(&cleaning, &item.path);
                match holds_repo(&item.kind, &cleaning.action, &measurement) {
                    Some(reason) => left_out.push(LeftOut {
                        id: item.id,
                        reason,
                    }),
                    None => steps.push(step(item, cleaning, measurement.size)),
                }
            }
        }
    }
    let total = Bytes(
        steps
            .iter()
            .filter(|step| {
                !steps.iter().any(|outer| {
                    outer.id != step.id
                        && !matches!(outer.action, StepAction::Docker { .. })
                        && step.path.starts_with(&outer.path)
                })
            })
            .map(|step| step.size.0)
            .sum(),
    );
    Ok(Plan {
        steps,
        left_out,
        total,
    })
}

impl StepAction {
    fn deletes_folder(&self) -> bool {
        matches!(self, Self::Delete | Self::RemoveWorktree { .. })
    }
}

type Cleanable = (Item, Cleaning);

fn select(registry: &Registry, ids: &[ItemId]) -> (Vec<Cleanable>, Vec<LeftOut>) {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    let mut left_out = Vec::new();
    for id in ids.iter().filter(|id| seen.insert(*id)) {
        match registry.find(id) {
            Some(item) => items.push(item),
            None => left_out.push(LeftOut {
                id: id.clone(),
                reason: "It no longer exists.".to_owned(),
            }),
        }
    }

    let mut removals = registry.removals(&items);
    let mut found = Vec::new();
    for item in items {
        let cleaning = removals
            .remove(&item.id)
            .unwrap_or_else(|| cleaning(&item, registry.platform()));
        match cleaning {
            Ok(cleaning) => found.push((item, cleaning)),
            Err(reason) => left_out.push(LeftOut {
                id: item.id,
                reason,
            }),
        }
    }

    found.sort_by(|(a, _), (b, _)| a.path.cmp(&b.path));

    (found, left_out)
}

/// A whole project is the exception: the user picks each one on its own,
/// and the review shows each with its own notes.
fn risky_in_bulk(count: usize) -> impl Fn(&Cleanable) -> bool {
    move |(item, cleaning)| {
        let whole_project = project::is_whole(&item.kind) && cleaning.action == StepAction::Delete;
        count > 1 && cleaning.risk == Risk::High && !whole_project
    }
}

fn cleaning(item: &Item, platform: &dyn Platform) -> Result<Cleaning, String> {
    let action = item
        .actions
        .iter()
        .find_map(|action| match action {
            ActionKind::Reveal
            | ActionKind::DeleteProject
            | ActionKind::RemoveWorktree
            | ActionKind::Docker
            | ActionKind::Start { .. } => None,
            ActionKind::Delete => Some(Ok(StepAction::Delete)),
            ActionKind::RunTool { command, locate } => Some(match command.find(platform) {
                Some(executable) => Ok(StepAction::RunTool {
                    command: command.clone(),
                    executable,
                    locate: locate.clone(),
                }),
                None => Err(format!(
                    "Reclaim did not find {} in your PATH, so it cannot run {command}.",
                    command.program()
                )),
            }),
            ActionKind::Unavailable { reason } => Some(Err(reason.clone())),
        })
        .unwrap_or_else(|| Err("Reclaim cannot clean it yet.".to_owned()))?;
    Ok(Cleaning {
        action,
        risk: item.risk,
        identity: None,
        notes: Vec::new(),
        size: None,
    })
}

fn measure_for(cleaning: &Cleaning, path: &Path) -> Measurement {
    match cleaning.size {
        Some(size) => Measurement {
            size,
            ..Measurement::default()
        },
        None => measure_whole(path),
    }
}

fn step(item: Item, cleaning: Cleaning, size: Bytes) -> PlanStep {
    PlanStep {
        size,
        id: item.id,
        kind: item.kind,
        name: item.name,
        path: item.path,
        action: cleaning.action,
        risk: cleaning.risk,
        identity: cleaning.identity,
        notes: cleaning.notes,
    }
}

/// A tool is asked again where its cache is, since the user may have moved
/// the cache after Reclaim listed it.
pub fn execute(registry: &Registry, approved: &[Approved]) -> Outcome {
    let ids: Vec<ItemId> = approved.iter().map(|step| step.id.clone()).collect();
    let (items, mut left_out) = select(registry, &ids);
    // A plan never cleans a high-risk item with others, so one that turned
    // high risk since, such as a worktree with new changes, waits.
    let risky = risky_in_bulk(items.len());
    let (risky, items): (Vec<_>, Vec<_>) = items.into_iter().partition(risky);
    left_out.extend(risky.into_iter().map(|(item, _)| {
        LeftOut {
            id: item.id,
            reason: "It is high risk now, but was not when you reviewed the plan. Clean it on \
                 its own."
                .to_owned(),
        }
    }));
    let platform = registry.platform();
    let mut outcome = Outcome {
        steps: left_out
            .into_iter()
            .map(|left_out| StepOutcome {
                id: left_out.id,
                result: StepResult::Skipped {
                    reason: left_out.reason,
                },
                backup: None,
            })
            .collect(),
        ..Outcome::default()
    };

    let mut history = History::open(platform.data_dir())
        .map_err(|error| format!("Could not open the history file: {error}"));
    for (item, cleaning) in items {
        let id = item.id.clone();
        let seen = approved.iter().find(|approved| approved.id == id);
        let (result, backup) = match &mut history {
            Err(reason) => (
                StepResult::Skipped {
                    reason: reason.clone(),
                },
                None,
            ),
            Ok(file) => {
                let measurement = match off_limits_for(&cleaning.action, &item.path, platform) {
                    None => measure_for(&cleaning, &item.path),
                    Some(_) => Measurement::default(),
                };
                let step = step(item, cleaning, measurement.size);
                let (result, backup, stop) = match run(registry, &step, seen, &measurement) {
                    Ok((result, backup)) => (result, backup, None),
                    Err(reason) => (
                        StepResult::Skipped {
                            reason: reason.clone(),
                        },
                        None,
                        Some(reason),
                    ),
                };
                let entry = HistoryEntry {
                    at: snapshot::now(),
                    step,
                    result,
                    backup,
                };
                if let Err(error) = file.record(&entry) {
                    history = Err(format!(
                        "Reclaim stopped because it could not write the history file: {error}"
                    ));
                } else if let Some(reason) = stop {
                    history = Err(reason);
                }
                if let StepResult::Done { freed } | StepResult::Failed { freed, .. } = entry.result
                {
                    outcome.estimated.0 += entry.step.size.0;
                    outcome.freed.0 += freed.0;
                }
                (entry.result, entry.backup)
            }
        };
        outcome.steps.push(StepOutcome { id, result, backup });
    }
    let touched = outcome
        .steps
        .iter()
        .any(|step| !matches!(step.result, StepResult::Skipped { .. }));
    if touched {
        registry.forget_last_scan();
    }
    outcome
}

/// Fails, touching nothing, when it cannot tell what is open: the next steps
/// could not be checked either.
fn run(
    registry: &Registry,
    step: &PlanStep,
    seen: Option<&Approved>,
    measurement: &Measurement,
) -> Result<(StepResult, Option<Backup>), String> {
    let platform = registry.platform();
    let skipped = |reason: String| Ok((StepResult::Skipped { reason }, None));
    let git = Git::find(platform);
    if let Some(reason) = recheck(registry, git.as_ref(), step, seen, measurement)? {
        return skipped(reason);
    }
    let volume = match &step.action {
        StepAction::PruneWorktree { repo } => repo.as_path(),
        StepAction::Docker { .. } => platform.home_dir(),
        _ => step.path.parent().unwrap_or(&step.path),
    };
    let Ok(before) = platform.free_space(volume) else {
        return skipped("Could not read the free space on its disk.".to_owned());
    };
    if let Some(reason) = off_limits_for(&step.action, &step.path, platform) {
        return skipped(reason);
    }

    let mut backup = None;
    let cleaned = match &step.action {
        StepAction::Delete => delete(&step.path).map_err(|error| error.to_string()),
        StepAction::RunTool {
            command,
            executable,
            ..
        }
        | StepAction::Docker {
            command,
            executable,
        } => command
            .run(executable, platform, CLEAN_TIME_LIMIT)
            .map(|_| ()),
        StepAction::RemoveWorktree {
            repo,
            backup: backs_up,
        } => {
            let Some(git) = &git else {
                return skipped(NO_GIT.to_owned());
            };
            if *backs_up {
                match removal::back_up(git, repo, &step.path) {
                    Ok(made) => backup = Some(made),
                    Err(error) => {
                        return skipped(format!(
                            "Reclaim could not back it up, so it kept it. {error}"
                        ));
                    }
                }
            }
            removal::remove(git, repo, &step.path)
        }
        StepAction::PruneWorktree { repo } => match &git {
            Some(git) => removal::remove(git, repo, &step.path),
            None => return skipped(NO_GIT.to_owned()),
        },
    };

    let after = platform.free_space(volume).unwrap_or(before);
    let freed = Bytes(after.0.saturating_sub(before.0));
    let result = match cleaned {
        Ok(()) => StepResult::Done { freed },
        Err(error) => StepResult::Failed { error, freed },
    };
    Ok((result, backup))
}

/// Docker checks for itself whether a container uses what it removes.
fn recheck(
    registry: &Registry,
    git: Option<&Git>,
    step: &PlanStep,
    seen: Option<&Approved>,
    measurement: &Measurement,
) -> Result<Option<String>, String> {
    let platform = registry.platform();
    let seen_notes = seen.map_or(&[][..], |seen| &seen.notes);
    let seen = seen.and_then(|seen| seen.identity.as_deref());
    if step.identity.as_deref() != seen {
        return Ok(Some(changed_since(seen, step.identity.as_deref())));
    }
    if step.notes != seen_notes {
        return Ok(Some(
            "What Reclaim found about it changed since you reviewed the plan, such as the \
             files git ignores in it. Review it again."
                .to_owned(),
        ));
    }
    if let StepAction::Docker { .. } = step.action {
        return Ok(docker_changed(registry, step));
    }
    if let Some(reason) = off_limits_for(&step.action, &step.path, platform) {
        return Ok(Some(reason));
    }
    if let StepAction::PruneWorktree { .. } = step.action {
        return Ok(None);
    }
    if measurement.other_volumes > 0 {
        return Ok(Some(
            "It holds another disk or volume mounted inside it, which Reclaim never deletes."
                .to_owned(),
        ));
    }
    if let Some(reason) = holds_repo(&step.kind, &step.action, measurement) {
        return Ok(Some(reason));
    }
    if let StepAction::RunTool {
        command, locate, ..
    } = &step.action
        && !locate.still_reports(&step.path, platform)
    {
        return Ok(Some(format!(
            "{} no longer says its cache is this folder, so Reclaim did not run {command}.",
            command.program()
        )));
    }
    let open_files = platform
        .open_files()
        .map_err(|error| format!("Could not check whether it is in use: {error}"))?;
    if let Some(file) = open_files.iter().find(|file| file.may_be_in(&step.path)) {
        return Ok(Some(match file {
            OpenFile::Path(path) => format!("It is in use: {} is open.", path.display()),
            OpenFile::StartsWith(start) => format!(
                "It may be in use: a file whose path starts with {} is open.",
                Path::new(start).display()
            ),
        }));
    }
    if let StepAction::RemoveWorktree { backup, .. } = step.action {
        let now = git.and_then(|git| removal::identity(git, &step.path));
        if now != step.identity {
            return Ok(Some(changed_since(seen, now.as_deref())));
        }
        // Without a backup, git removes it even with changes, so it must
        // still have none.
        if !backup && registry.changes(&step.path) != Some(0) {
            return Ok(Some(
                "It may have uncommitted changes since you reviewed the plan, and it has no \
                 backup. Review it again."
                    .to_owned(),
            ));
        }
    }
    Ok(None)
}

/// An earlier step, such as a long prune, may have given a container time
/// to run again or a volume time to be made again.
fn docker_changed(registry: &Registry, step: &PlanStep) -> Option<String> {
    let now = registry.find(&step.id).and_then(|item| {
        registry
            .removals(std::slice::from_ref(&item))
            .remove(&item.id)
    });
    match now {
        None => Some("Docker no longer has it.".to_owned()),
        Some(Err(reason)) => Some(reason),
        Some(Ok(cleaning)) if cleaning.identity != step.identity => Some(changed_since(
            step.identity.as_deref(),
            cleaning.identity.as_deref(),
        )),
        Some(Ok(cleaning)) if cleaning.notes != step.notes || cleaning.action != step.action => {
            Some("What Docker says about it changed since the plan. Review it again.".to_owned())
        }
        Some(Ok(_)) => None,
    }
}

fn changed_since(seen: Option<&str>, now: Option<&str>) -> String {
    format!(
        "It changed since you reviewed the plan. Then: {}. Now: {}. Review it again.",
        seen.unwrap_or("unknown"),
        now.unwrap_or("unknown")
    )
}

/// Go makes the folders of its module cache read-only, so on a permission
/// error the owner gets to read, write in and enter each one, and it tries
/// once more.
fn delete(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let Ok(folder) = rustix::fs::open(path, NO_FOLLOW_DIR, Mode::empty()) else {
                return Err(error);
            };
            allow_owner_writes(&folder);
            allow_owner_writes_inside(&folder);
            fs::remove_dir_all(path)
        }
        result => result,
    }
}

const NO_FOLLOW_DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn allow_owner_writes(folder: impl AsFd) {
    if let Ok(stat) = rustix::fs::fstat(&folder) {
        let _ = rustix::fs::fchmod(&folder, Mode::from_raw_mode(stat.st_mode) | Mode::RWXU);
    }
}

/// Opens each folder from its parent and never through a link, so nothing
/// outside `folder` changes.
fn allow_owner_writes_inside(folder: impl AsFd) {
    let Ok(entries) = Dir::read_from(&folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name == c"." || name == c".." {
            continue;
        }
        let Ok(inside) = rustix::fs::openat(&folder, name, NO_FOLLOW_DIR, Mode::empty()) else {
            continue;
        };
        allow_owner_writes(&inside);
        allow_owner_writes_inside(inside);
    }
}

fn off_limits(path: &Path, platform: &dyn Platform) -> Option<&'static str> {
    if holds_shared_folder(path, platform) {
        return Some(
            "It is or holds a folder with your files or one other apps share, such as \
             your home, Downloads, Library, cache or temporary folder, which Reclaim \
             never cleans.",
        );
    }
    changed(path).or_else(|| {
        mounted_at(path)
            .then_some("Another disk or volume is mounted at it, which Reclaim never deletes.")
    })
}

fn holds_repo(kind: &str, action: &StepAction, measurement: &Measurement) -> Option<String> {
    let checked = matches!(action, StepAction::RemoveWorktree { .. })
        || worktree::State::of(kind) == Some(worktree::State::Orphan)
        || project::is_whole(kind);
    (checked && measurement.repos > 0).then(|| {
        "It holds a submodule, or another repo or worktree, whose commits removing it could \
         lose. Deinit, move or remove that one first."
            .to_owned()
    })
}

fn off_limits_for(action: &StepAction, path: &Path, platform: &dyn Platform) -> Option<String> {
    match action {
        StepAction::PruneWorktree { .. } => removal::folder_left(path),
        StepAction::Docker { .. } => None,
        _ => off_limits(path, platform).map(str::to_owned),
    }
}

const SHARED_FOLDERS: &[&str] = &[
    "/",
    "/Applications",
    "/Library",
    "/System",
    "/Users",
    "/Volumes",
    "/etc",
    "/opt",
    "/opt/homebrew",
    "/private",
    "/tmp",
    "/usr",
    "/usr/local",
    "/var",
    "~",
    "~/.cache",
    "~/.config",
    "~/.local",
    "~/.local/share",
    "~/.ssh",
    "~/Applications",
    "~/Desktop",
    "~/Documents",
    "~/Downloads",
    "~/Library",
    "~/Library/Application Support",
    "~/Library/Caches",
    "~/Movies",
    "~/Music",
    "~/Pictures",
    "~/Public",
];

pub(crate) fn holds_shared_folder(path: &Path, platform: &dyn Platform) -> bool {
    let home = platform.home_dir();
    let xdg_cache = platform
        .user_env()
        .get(OsStr::new("XDG_CACHE_HOME"))
        .map(PathBuf::from);
    SHARED_FOLDERS
        .iter()
        .map(|folder| match Path::new(folder).strip_prefix("~") {
            Ok(rest) => home.join(rest),
            Err(_) => PathBuf::from(folder),
        })
        .chain([
            platform.cache_dir().to_owned(),
            platform.temp_dir().to_owned(),
        ])
        .chain(xdg_cache)
        .flat_map(|shared| [fs::canonicalize(&shared).ok(), Some(shared)])
        .flatten()
        .any(|shared| shared.starts_with(path))
}

fn mounted_at(path: &Path) -> bool {
    let device = |path: &Path| {
        fs::symlink_metadata(path)
            .map(|metadata| metadata.dev())
            .ok()
    };
    let own = device(path);
    own.is_none() || path.parent().and_then(device) != own
}

fn changed(path: &Path) -> Option<&'static str> {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return Some("It no longer exists.");
    };
    if !metadata.is_dir() {
        return Some("It is no longer a folder; it may have become a link.");
    }
    match fs::canonicalize(path) {
        Err(_) => Some("Could not find its real location."),
        Ok(real) if real != path => {
            Some("Its real location changed; a folder above it may have become a link.")
        }
        Ok(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::ops::ControlFlow;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;

    use super::*;
    use crate::history::HISTORY_FILE;
    use crate::platform::fake::FakePlatform;
    use crate::{AppCaches, CatalogCaches, Discovery, Provider, Section, SystemFolders, Timestamp};

    fn write_bytes(path: &Path, len: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; len]).unwrap();
    }

    fn registry(platform: FakePlatform) -> Registry {
        Registry::new(
            Box::new(platform),
            vec![Box::new(AppCaches), Box::new(SystemFolders)],
            Discovery::none(),
        )
    }

    fn platform_with_cache(len: usize) -> (FakePlatform, PathBuf, ItemId) {
        let platform = FakePlatform::new();
        let folder = platform.cache.join("com.example.app");
        write_bytes(&folder.join("data/blob"), len);
        let id = ItemId::new("app-cache", &folder);
        (platform, folder, id)
    }

    fn results(outcome: &Outcome) -> Vec<&StepResult> {
        outcome.steps.iter().map(|step| &step.result).collect()
    }

    fn is_skipped(result: &StepResult) -> bool {
        matches!(result, StepResult::Skipped { .. })
    }

    #[test]
    fn plans_a_cache_folder_with_its_size_and_touches_nothing() {
        let (platform, folder, id) = platform_with_cache(300);
        let registry = registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

        assert_eq!(plan.total, Bytes(300));
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].action, StepAction::Delete);
        assert!(folder.join("data/blob").exists());
    }

    #[test]
    fn leaves_out_a_cache_folder_reached_through_a_new_link() {
        let (platform, _, id) = platform_with_cache(300);
        let elsewhere = platform.root.join("elsewhere");
        fs::rename(&platform.cache, &elsewhere).unwrap();
        symlink(&elsewhere, &platform.cache).unwrap();
        let registry = registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();

        assert!(plan.steps.is_empty());
        assert_eq!(plan.total, Bytes(0));
        assert_eq!(plan.left_out[0].id, id);
        assert!(plan.left_out[0].reason.contains("real location changed"));
    }

    #[test]
    fn deletes_a_cache_folder_and_measures_what_it_freed() {
        let (platform, folder, id) = platform_with_cache(300);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(300) }]);
        assert_eq!((outcome.estimated, outcome.freed), (Bytes(300), Bytes(300)));
        assert!(!folder.exists());
    }

    #[test]
    fn a_cleanup_that_deletes_something_drops_the_last_scan() {
        let (platform, _, id) = platform_with_cache(300);
        let data = platform.data.clone();
        let registry = registry(platform);
        let _ = registry.scan(|_| ControlFlow::Continue(()));
        assert!(registry.last_scan().snapshot.is_some());

        execute(&registry, &[id.into()]);

        assert!(registry.last_scan().snapshot.is_none());
        assert!(!data.join("last-scan.json").exists());
    }

    #[test]
    fn a_cleanup_that_skips_everything_keeps_the_last_scan() {
        let (platform, folder, id) = platform_with_cache(300);
        let registry = registry(platform);
        let _ = registry.scan(|_| ControlFlow::Continue(()));
        fs::remove_dir_all(&folder).unwrap();

        let outcome = execute(&registry, &[id.into()]);

        assert!(outcome.steps.iter().all(|step| is_skipped(&step.result)));
        assert!(registry.last_scan().snapshot.is_some());
    }

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn deletes_a_cache_with_a_read_only_folder_inside() {
        let (platform, folder, id) = platform_with_cache(300);
        set_mode(&folder.join("data"), 0o555);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(300) }]);
        assert!(!folder.exists());
    }

    #[test]
    fn deletes_a_cache_whose_own_folder_is_read_only() {
        let (platform, folder, id) = platform_with_cache(300);
        set_mode(&folder, 0o555);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(300) }]);
        assert!(!folder.exists());
    }

    #[test]
    fn never_makes_a_folder_outside_writable_through_a_link() {
        let (platform, folder, id) = platform_with_cache(10);
        let elsewhere = TempDir::new().unwrap();
        let outside = elsewhere.path().join("read-only");
        fs::create_dir(&outside).unwrap();
        set_mode(&outside, 0o555);
        symlink(&outside, folder.join("data/link")).unwrap();
        set_mode(&folder.join("data"), 0o555);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        let mode = fs::metadata(&outside).unwrap().permissions().mode() & 0o777;
        set_mode(&outside, 0o755);
        assert!(matches!(results(&outcome)[0], StepResult::Done { .. }));
        assert!(!folder.exists());
        assert_eq!(mode, 0o555);
    }

    #[test]
    fn reports_freed_space_from_the_disk_not_from_the_plan() {
        let (platform, folder, id) = platform_with_cache(1000);
        fs::hard_link(folder.join("data/blob"), platform.root.join("kept")).unwrap();
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(0) }]);
        assert_eq!((outcome.estimated, outcome.freed), (Bytes(1000), Bytes(0)));
    }

    #[test]
    fn skips_a_folder_swapped_for_a_symlink_after_planning() {
        let (platform, folder, id) = platform_with_cache(10);
        let elsewhere = TempDir::new().unwrap();
        write_bytes(&elsewhere.path().join("precious"), 10);
        let registry = registry(platform);
        plan(&registry, std::slice::from_ref(&id)).unwrap();

        fs::remove_dir_all(&folder).unwrap();
        symlink(elsewhere.path(), &folder).unwrap();
        let outcome = execute(&registry, &[id.into()]);

        assert!(is_skipped(results(&outcome)[0]));
        assert!(elsewhere.path().join("precious").exists());
        assert!(fs::symlink_metadata(&folder).unwrap().is_symlink());
    }

    #[test]
    fn skips_a_folder_that_vanished_after_planning() {
        let (platform, folder, id) = platform_with_cache(10);
        let registry = registry(platform);
        plan(&registry, std::slice::from_ref(&id)).unwrap();

        fs::remove_dir_all(&folder).unwrap();
        let outcome = execute(&registry, &[id.into()]);

        assert!(is_skipped(results(&outcome)[0]));
        assert_eq!(outcome.freed, Bytes(0));
    }

    #[test]
    fn never_follows_a_symlink_out_of_the_deleted_folder() {
        let (platform, folder, id) = platform_with_cache(10);
        let elsewhere = TempDir::new().unwrap();
        write_bytes(&elsewhere.path().join("precious"), 10);
        symlink(elsewhere.path(), folder.join("data/linked-folder")).unwrap();
        symlink(
            elsewhere.path().join("precious"),
            folder.join("linked-file"),
        )
        .unwrap();
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert!(matches!(results(&outcome)[0], StepResult::Done { .. }));
        assert!(!folder.exists());
        assert!(elsewhere.path().join("precious").exists());
    }

    #[test]
    fn skips_a_folder_with_a_file_open_inside() {
        let (mut platform, folder, id) = platform_with_cache(10);
        platform.open_files = vec![Some(vec![OpenFile::Path(folder.join("data/blob"))])];
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert!(is_skipped(results(&outcome)[0]));
        assert!(folder.join("data/blob").exists());
    }

    #[test]
    fn a_file_open_in_a_sibling_with_a_longer_name_does_not_block() {
        let (mut platform, folder, id) = platform_with_cache(10);
        platform.open_files = vec![Some(vec![OpenFile::Path(
            platform.cache.join("com.example.app2/file"),
        )])];
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert!(matches!(results(&outcome)[0], StepResult::Done { .. }));
        assert!(!folder.exists());
    }

    #[test]
    fn skips_everything_when_it_cannot_check_what_is_in_use() {
        let (mut platform, folder, id) = platform_with_cache(10);
        platform.open_files = vec![None];
        let registry = registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert!(is_skipped(results(&outcome)[0]));
        assert!(folder.exists());
    }

    fn platform_with_two_caches() -> (FakePlatform, [PathBuf; 2], [ItemId; 2]) {
        let platform = FakePlatform::new();
        let folders = ["a", "b"].map(|name| platform.cache.join(name));
        for folder in &folders {
            write_bytes(&folder.join("blob"), 10);
        }
        let ids = folders
            .clone()
            .map(|folder| ItemId::new("app-cache", &folder));
        (platform, folders, ids)
    }

    #[test]
    fn catches_a_file_opened_after_the_cleanup_started() {
        let (mut platform, [_, b], ids) = platform_with_two_caches();
        platform.open_files = vec![Some(Vec::new()), Some(vec![OpenFile::Path(b.join("blob"))])];
        let registry = registry(platform);

        let outcome = execute(&registry, &ids.map(Approved::from));

        assert!(matches!(results(&outcome)[0], StepResult::Done { .. }));
        assert!(is_skipped(results(&outcome)[1]));
        assert!(b.join("blob").exists());
    }

    #[test]
    fn skips_every_step_left_once_the_in_use_check_fails() {
        let (mut platform, [a, b], ids) = platform_with_two_caches();
        platform.open_files = vec![None, Some(Vec::new())];
        let registry = registry(platform);

        let outcome = execute(&registry, &ids.map(Approved::from));

        let reason = "Could not check whether it is in use: lsof is missing".to_owned();
        let skipped = StepResult::Skipped { reason };
        assert_eq!(results(&outcome), [&skipped, &skipped]);
        assert!(a.join("blob").exists());
        assert!(b.join("blob").exists());
    }

    #[test]
    fn skips_a_folder_an_unreadable_open_name_may_be_in() {
        let (mut platform, [a, b], ids) = platform_with_two_caches();
        let start = platform.cache.join("a").into_os_string();
        platform.open_files = vec![Some(vec![OpenFile::StartsWith(start)])];
        let registry = registry(platform);

        let outcome = execute(&registry, &ids.map(Approved::from));

        assert!(is_skipped(results(&outcome)[0]));
        assert!(matches!(results(&outcome)[1], StepResult::Done { .. }));
        assert!(a.join("blob").exists());
        assert!(!b.exists());
    }

    #[test]
    fn counts_a_repeated_id_once() {
        let (platform, _, id) = platform_with_cache(300);
        let registry = registry(platform);
        let ids = [id.clone(), id];

        let plan = plan(&registry, &ids).unwrap();
        let outcome = execute(&registry, &ids.map(Approved::from));

        assert_eq!((plan.steps.len(), plan.total), (1, Bytes(300)));
        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(300) }]);
    }

    #[test]
    fn leaves_out_the_temp_folder() {
        let platform = FakePlatform::new();
        write_bytes(&platform.temp.join("scratch"), 10);
        let temp_id = ItemId::new("temp-files", &platform.temp);
        let temp = platform.temp.clone();
        let registry = registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&temp_id)).unwrap();
        let outcome = execute(&registry, &[temp_id.into()]);

        assert!(plan.steps.is_empty());
        assert_eq!(plan.left_out.len(), 1);
        assert!(is_skipped(results(&outcome)[0]));
        assert!(temp.join("scratch").exists());
    }

    #[test]
    fn writes_a_history_line_for_each_step_it_ran() {
        let (platform, folder, id) = platform_with_cache(300);
        let history = platform.data.join(HISTORY_FILE);
        let registry = registry(platform);

        execute(&registry, &[id.clone().into()]);

        let text = fs::read_to_string(history).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 1);
        let entry = &lines[0];
        assert_eq!(entry["id"], serde_json::to_value(&id).unwrap());
        assert_eq!(entry["path"], folder.to_str().unwrap());
        assert_eq!(entry["kind"], "app-cache");
        assert_eq!(entry["action"]["type"], "delete");
        assert_eq!(entry["size"], 300);
        assert_eq!(entry["result"]["type"], "done");
        assert_eq!(entry["result"]["freed"], 300);
        assert!(entry["at"].as_u64().unwrap() > 0);
        assert!(entry.get("backup").is_none());
    }

    #[test]
    fn lists_what_each_clean_did_newest_first() {
        let (platform, first, first_id) = platform_with_cache(300);
        let second = platform.cache.join("com.example.other");
        write_bytes(&second.join("data/blob"), 500);
        let second_id = ItemId::new("app-cache", &second);
        let registry = registry(platform);

        execute(&registry, &[first_id.clone().into()]);
        execute(&registry, &[second_id.clone().into()]);

        let entries = crate::history(&registry).unwrap();
        let listed: Vec<(&ItemId, &Path, &StepAction, &StepResult)> = entries
            .iter()
            .map(|entry| {
                (
                    &entry.step.id,
                    entry.step.path.as_path(),
                    &entry.step.action,
                    &entry.result,
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                (
                    &second_id,
                    second.as_path(),
                    &StepAction::Delete,
                    &StepResult::Done { freed: Bytes(500) }
                ),
                (
                    &first_id,
                    first.as_path(),
                    &StepAction::Delete,
                    &StepResult::Done { freed: Bytes(300) }
                ),
            ]
        );
        assert!(entries[0].at >= entries[1].at);
    }

    #[test]
    fn lists_no_history_before_the_first_clean() {
        let (platform, _, _) = platform_with_cache(300);
        let registry = registry(platform);

        assert_eq!(crate::history(&registry), Ok(Vec::new()));
    }

    #[test]
    fn a_clean_after_a_torn_line_still_shows_in_the_history() {
        let (platform, folder, id) = platform_with_cache(300);
        fs::create_dir_all(&platform.data).unwrap();
        fs::write(
            platform.data.join(HISTORY_FILE),
            r#"{"at":1797606529,"id":"app-cache:/Users/x/Library/Caches/com.exa"#,
        )
        .unwrap();
        let registry = registry(platform);

        execute(&registry, &[id.into()]);

        let entries = crate::history(&registry).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].step.path, folder);
    }

    #[test]
    fn reads_lines_from_earlier_versions_and_skips_a_torn_last_line() {
        let platform = FakePlatform::new();
        fs::create_dir_all(&platform.data).unwrap();
        fs::write(
            platform.data.join(HISTORY_FILE),
            concat!(
                r#"{"at":1797606528,"id":"pnpm-store-in-project:/Users/x/Dev/dogear/.pnpm-store","kind":"pnpm-store-in-project","name":"dogear/.pnpm-store","path":"/Users/x/Dev/dogear/.pnpm-store","action":{"type":"delete"},"size":8192,"risk":"low","identity":null,"notes":[],"result":{"type":"done","freed":45056}}"#,
                "\n",
                r#"{"at":1797606529,"id":"app-cache:/Users/x/Library/Caches/com.exa"#,
            ),
        )
        .unwrap();
        let registry = registry(platform);

        let entries = crate::history(&registry).unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].at, Timestamp(1_797_606_528));
        assert_eq!(entries[0].step.name, "dogear/.pnpm-store");
        assert_eq!(entries[0].step.action, StepAction::Delete);
        assert_eq!(
            entries[0].result,
            StepResult::Done {
                freed: Bytes(45056)
            }
        );
        assert_eq!(entries[0].backup, None);
    }

    #[test]
    fn lists_by_time_when_the_clock_went_back_between_cleans() {
        let platform = FakePlatform::new();
        fs::create_dir_all(&platform.data).unwrap();
        let line = |at: u64, name: &str| {
            format!(
                r#"{{"at":{at},"id":"app-cache:/x/{name}","kind":"app-cache","name":"{name}","path":"/x/{name}","action":{{"type":"delete"}},"size":0,"risk":"low","identity":null,"notes":[],"result":{{"type":"done","freed":0}}}}"#
            )
        };
        fs::write(
            platform.data.join(HISTORY_FILE),
            [line(200, "first"), line(100, "second")].join("\n"),
        )
        .unwrap();
        let registry = registry(platform);

        let names: Vec<String> = crate::history(&registry)
            .unwrap()
            .into_iter()
            .map(|entry| entry.step.name)
            .collect();

        assert_eq!(names, ["first", "second"]);
    }

    struct Fixed(Vec<Item>);

    impl Provider for Fixed {
        fn id(&self) -> &'static str {
            "fixed"
        }

        fn items(&self, _platform: &dyn Platform) -> Vec<Item> {
            self.0.clone()
        }
    }

    fn deletable(dir: &Path, name: &str, risk: Risk) -> Item {
        let path = dir.join(name);
        fs::create_dir(&path).unwrap();
        Item {
            id: ItemId::new("fixed", &path),
            kind: "fixed".to_owned(),
            name: name.to_owned(),
            path,
            section: Section::Caches,
            risk,
            facts: Vec::new(),
            actions: vec![ActionKind::Delete],
            parent: None,
            last_change: None,
            group: None,
            verdict: None,
            icon: None,
            size: None,
        }
    }

    #[test]
    fn rejects_a_high_risk_item_in_bulk_but_plans_it_alone() {
        let platform = FakePlatform::new();
        let risky = deletable(&platform.root, "risky", Risk::High);
        let safe = deletable(&platform.root, "safe", Risk::Low);
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(Fixed(vec![risky.clone(), safe.clone()]))],
            Discovery::none(),
        );

        let bulk = plan(&registry, &[risky.id.clone(), safe.id.clone()]);
        let alone = plan(&registry, std::slice::from_ref(&risky.id));

        assert_eq!(
            bulk,
            Err(PlanError::BulkHighRisk {
                names: vec!["risky".to_owned()]
            })
        );
        assert_eq!(alone.unwrap().steps.len(), 1);
    }

    #[test]
    fn plans_and_cleans_a_folder_once_when_an_item_inside_it_is_selected_too() {
        let platform = FakePlatform::new();
        let outer = deletable(&platform.root, "app", Risk::Low);
        let inner = deletable(&outer.path, "node_modules", Risk::Low);
        write_bytes(&inner.path.join("dep/index.js"), 700);
        write_bytes(&outer.path.join("package.json"), 50);
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(Fixed(vec![outer.clone(), inner.clone()]))],
            Discovery::none(),
        );
        let ids = [inner.id.clone(), outer.id.clone(), inner.id.clone()];

        let plan = plan(&registry, &ids).unwrap();
        let outcome = execute(&registry, &ids.map(Approved::from));

        let planned: Vec<&ItemId> = plan.steps.iter().map(|step| &step.id).collect();
        let left_out: Vec<&ItemId> = plan.left_out.iter().map(|left| &left.id).collect();
        assert_eq!(planned, [&outer.id]);
        assert_eq!(left_out, [&inner.id]);
        assert_eq!(plan.total, Bytes(750));
        assert!(plan.left_out[0].reason.contains("inside app"));
        assert!(
            matches!(results(&outcome)[..], [StepResult::Done { .. }, StepResult::Skipped { reason }] if reason == "It no longer exists."),
            "{outcome:?}"
        );
        assert!(!outer.path.exists());
    }

    #[test]
    fn cleans_a_folder_inside_one_that_is_skipped() {
        let mut platform = FakePlatform::new();
        let outer = deletable(&platform.root, "app", Risk::Low);
        let inner = deletable(&outer.path, "node_modules", Risk::Low);
        write_bytes(&inner.path.join("dep/index.js"), 700);
        write_bytes(&outer.path.join("package.json"), 50);
        platform.open_files = vec![Some(vec![OpenFile::Path(outer.path.join("package.json"))])];
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(Fixed(vec![outer.clone(), inner.clone()]))],
            Discovery::none(),
        );

        let outcome = execute(&registry, &[outer.id.into(), inner.id.into()]);

        assert!(
            matches!(
                results(&outcome)[..],
                [StepResult::Skipped { .. }, StepResult::Done { .. }]
            ),
            "{outcome:?}"
        );
        assert!(!inner.path.exists());
        assert!(outer.path.join("package.json").exists());
    }

    #[test]
    fn a_high_risk_item_inside_another_still_counts_as_high_risk() {
        let platform = FakePlatform::new();
        let outer = deletable(&platform.root, "app", Risk::Low);
        let risky = deletable(&outer.path, "risky", Risk::High);
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(Fixed(vec![outer.clone(), risky.clone()]))],
            Discovery::none(),
        );

        let planned = plan(&registry, &[outer.id, risky.id]);

        assert_eq!(
            planned.map(|plan| plan.steps.len()),
            Err(PlanError::BulkHighRisk {
                names: vec!["risky".to_owned()]
            })
        );
    }

    #[test]
    fn never_cleans_a_shared_or_personal_folder_or_one_that_holds_one() {
        for case in 0..8 {
            let mut platform = FakePlatform::new();
            let root = platform.root.clone();
            platform
                .env
                .insert("XDG_CACHE_HOME".into(), root.join("xdg").into());
            let (folder, runs_tool) = [
                (root.clone(), false),
                (root.join("Library"), false),
                (platform.cache.clone(), true),
                (root.join(".cache"), false),
                (platform.temp.clone(), true),
                (root.join("Downloads"), true),
                (root.join("Documents"), false),
                (root.join("xdg"), false),
            ][case]
                .clone();
            write_bytes(&folder.join("blob"), 10);
            platform.install_tool("cleaner", &format!("/bin/rm {}/blob", folder.display()));
            let command = ToolCommand::try_from(vec!["cleaner".to_owned()]).unwrap();
            let locate = Locate {
                command: command.clone(),
                subfolder: None,
            };
            let item = Item {
                id: ItemId::new("fixed", &folder),
                kind: "fixed".to_owned(),
                name: "Shared".to_owned(),
                path: folder.clone(),
                section: Section::Caches,
                risk: Risk::Low,
                facts: Vec::new(),
                actions: vec![if runs_tool {
                    ActionKind::RunTool { command, locate }
                } else {
                    ActionKind::Delete
                }],
                parent: None,
                last_change: None,
                group: None,
                verdict: None,
                icon: None,
                size: None,
            };
            let registry = Registry::new(
                Box::new(platform),
                vec![Box::new(Fixed(vec![item.clone()]))],
                Discovery::none(),
            );

            let plan = plan(&registry, std::slice::from_ref(&item.id)).unwrap();
            let outcome = execute(&registry, &[item.id.into()]);

            assert!(plan.steps.is_empty(), "{folder:?}");
            assert!(
                plan.left_out[0].reason.contains("other apps share"),
                "{folder:?}"
            );
            assert!(is_skipped(results(&outcome)[0]), "{folder:?}");
            assert!(folder.join("blob").exists(), "{folder:?}");
        }
    }

    #[test]
    fn never_cleans_a_system_folder_or_one_above_it() {
        let platform = FakePlatform::new();

        for folder in [
            "/",
            "/usr",
            "/usr/local",
            "/opt",
            "/Users",
            "/private/tmp",
            "/private/var",
        ] {
            assert!(
                holds_shared_folder(Path::new(folder), &platform),
                "{folder}"
            );
        }
        assert!(!holds_shared_folder(
            &platform.root.join("tool-cache"),
            &platform
        ));
    }

    fn repo_with_node_modules(open: &[&str]) -> (Registry, PathBuf, ItemId) {
        let mut platform = FakePlatform::new();
        let app = platform.root.join("app");
        fs::create_dir_all(app.join(".git")).unwrap();
        write_bytes(&app.join("package.json"), 20);
        write_bytes(&app.join("node_modules/dep/addon.node"), 500);
        platform.open_files = vec![Some(
            open.iter()
                .map(|file| OpenFile::Path(app.join(file)))
                .collect(),
        )];
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::builtin());
        registry.discover();
        let id = ItemId::new("node-modules", &app.join("node_modules"));
        (registry, app, id)
    }

    #[test]
    fn deletes_the_node_modules_of_a_repo_and_keeps_the_repo() {
        let (registry, app, id) = repo_with_node_modules(&[]);

        let item = registry.find(&id).unwrap();
        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();
        let outcome = execute(&registry, &[id.into()]);

        assert_eq!(item.parent, Some(ItemId::new("git-repo", &app)));
        assert_eq!((plan.steps.len(), plan.total), (1, Bytes(500)));
        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(500) }]);
        assert!(!app.join("node_modules").exists());
        assert!(app.join("package.json").exists());
    }

    #[test]
    fn skips_node_modules_that_a_running_dev_server_loaded_or_works_in() {
        for open in ["node_modules/dep/addon.node", "node_modules"] {
            let (registry, app, id) = repo_with_node_modules(&[open]);

            let outcome = execute(&registry, &[id.into()]);

            assert!(is_skipped(results(&outcome)[0]), "{open}");
            assert!(app.join("node_modules/dep/addon.node").exists());
        }
    }

    fn platform_with_tool_cache() -> (FakePlatform, PathBuf, ItemId) {
        let platform = FakePlatform::new();
        let folder = platform.root.join("tool-cache");
        write_bytes(&folder.join("blob"), 400);
        write_bytes(&folder.join("kept"), 100);
        let id = ItemId::new("tool", &folder);
        (platform, folder, id)
    }

    fn install_cleaner(platform: &FakePlatform, script: &str) {
        platform.install_tool(
            "cleaner",
            &format!("if [ \"$1\" = where ]; then echo \"$HOME/tool-cache\"; exit; fi\n{script}"),
        );
    }

    fn tool_registry(platform: FakePlatform) -> Registry {
        tool_registry_and(platform, Vec::new())
    }

    fn tool_registry_and(platform: FakePlatform, items: Vec<Item>) -> Registry {
        let catalog = CatalogCaches::parse(
            r#"
            [[cache]]
            id = "tool"
            name = "Tool cache"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            locate = { command = ["cleaner", "where"] }
            paths.fake = ["~/tool-cache"]
            clean = ["cleaner", "--all"]
            "#,
        )
        .unwrap();
        Registry::new(
            Box::new(platform),
            vec![Box::new(catalog), Box::new(Fixed(items))],
            Discovery::none(),
        )
    }

    #[test]
    fn plans_a_folder_inside_a_tool_cache_as_its_own_step() {
        let (platform, folder, id) = platform_with_tool_cache();
        install_cleaner(&platform, "/bin/rm \"$HOME/tool-cache/blob\"");
        let inner = deletable(&folder, "sub", Risk::Low);
        write_bytes(&inner.path.join("file"), 50);
        let registry = tool_registry_and(platform, vec![inner.clone()]);

        let plan = plan(&registry, &[id, inner.id]).unwrap();

        assert_eq!(plan.steps.len(), 2, "{plan:?}");
        assert!(plan.left_out.is_empty());
        assert_eq!(plan.total, Bytes(550));
    }

    #[test]
    fn never_runs_a_tool_command_read_back_from_the_last_scan() {
        let (platform, _, id) = platform_with_tool_cache();
        install_cleaner(&platform, "true");
        let data = platform.data.clone();
        let listing = tool_registry(platform);
        let mut item = listing.find(&id).unwrap();
        assert!(matches!(item.actions[1], ActionKind::RunTool { .. }));
        item.section = Section::Projects;
        let kept = crate::Snapshot {
            taken_at: crate::Timestamp(0),
            items: vec![item],
            sizes: Vec::new(),
        };
        crate::snapshot::write(&data, &kept).unwrap();
        let mut relaunched = FakePlatform::new();
        relaunched.data = data;
        let restoring = registry(relaunched);

        restoring.restore();

        let restored = restoring.items().into_iter().find(|item| item.id == id);
        let actions = restored.unwrap().actions;
        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, ActionKind::RunTool { .. }))
        );
    }

    #[test]
    fn runs_the_tool_clean_command_with_the_user_environment() {
        let (platform, folder, id) = platform_with_tool_cache();
        let cleaner = platform.bin.join("cleaner");
        install_cleaner(&platform, r#"helper "$@""#);
        platform.install_tool(
            "helper",
            r#"[ "$1" = "--all" ] || exit 9; /bin/rm "$HOME/tool-cache/blob""#,
        );
        let registry = tool_registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();
        let outcome = execute(&registry, &[id.into()]);

        let StepAction::RunTool { executable, .. } = &plan.steps[0].action else {
            panic!("plans the clean command, not a delete");
        };
        assert_eq!(executable, &cleaner);
        assert_eq!(plan.total, Bytes(500));
        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(400) }]);
        assert!(!folder.join("blob").exists());
        assert!(folder.join("kept").exists());
    }

    #[test]
    fn deletes_the_cache_a_missing_tool_left_behind() {
        let (platform, folder, id) = platform_with_tool_cache();
        let registry = tool_registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();
        let outcome = execute(&registry, &[id.into()]);

        assert_eq!(plan.steps[0].action, StepAction::Delete);
        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(500) }]);
        assert!(!folder.exists());
    }

    #[test]
    fn never_deletes_a_cache_whose_clean_tool_is_gone_since_it_was_listed() {
        let platform = FakePlatform::new();
        let mut listed = deletable(&platform.root, "tool-cache", Risk::Low);
        let blob = listed.path.join("blob");
        write_bytes(&blob, 400);
        let command =
            ToolCommand::try_from(vec!["cleaner".to_owned(), "--all".to_owned()]).unwrap();
        listed.actions = vec![ActionKind::RunTool {
            command: command.clone(),
            locate: Locate {
                command,
                subfolder: None,
            },
        }];
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(Fixed(vec![listed.clone()]))],
            Discovery::none(),
        );

        let plan = plan(&registry, std::slice::from_ref(&listed.id)).unwrap();
        let outcome = execute(&registry, &[listed.id.into()]);

        assert!(plan.steps.is_empty());
        assert_eq!(
            plan.left_out[0].reason,
            "Reclaim did not find cleaner in your PATH, so it cannot run cleaner --all."
        );
        assert!(is_skipped(results(&outcome)[0]));
        assert!(blob.exists());
    }

    #[test]
    fn never_runs_a_clean_command_on_a_folder_its_tool_did_not_report() {
        let (platform, folder, id) = platform_with_tool_cache();
        platform.install_tool(
            "cleaner",
            r#"[ "$1" = "--all" ] && /bin/rm "$HOME/tool-cache/blob"; exit 1"#,
        );
        let registry = tool_registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();
        let outcome = execute(&registry, &[id.into()]);

        let reason = "cleaner did not say where its cache is, so Reclaim will not run \
                      cleaner --all on a folder it only guessed.";
        assert!(plan.steps.is_empty());
        assert_eq!(plan.left_out[0].reason, reason);
        assert!(is_skipped(results(&outcome)[0]));
        assert!(folder.join("blob").exists());
    }

    #[test]
    fn never_runs_a_clean_command_once_its_tool_names_another_folder() {
        let (platform, folder, id) = platform_with_tool_cache();
        let home = platform.root.clone();
        let moved = home.join("moved-cache");
        fs::create_dir(&moved).unwrap();
        fs::write(home.join("answer"), folder.to_str().unwrap()).unwrap();
        platform.install_tool(
            "cleaner",
            "if [ \"$1\" = where ]; then /bin/cat \"$HOME/answer\"; exit; fi\n/usr/bin/touch \"$HOME/cleaned\"",
        );
        let registry = tool_registry(platform);
        let plan = plan(&registry, std::slice::from_ref(&id)).unwrap();
        assert!(matches!(plan.steps[0].action, StepAction::RunTool { .. }));

        for answer in [moved.to_str().unwrap(), "off"] {
            fs::write(home.join("answer"), answer).unwrap();
            let outcome = execute(&registry, &[id.clone().into()]);

            let reason = "cleaner no longer says its cache is this folder, so Reclaim did \
                          not run cleaner --all."
                .to_owned();
            assert_eq!(results(&outcome), [&StepResult::Skipped { reason }]);
        }
        assert!(!home.join("cleaned").exists());
        assert!(folder.join("blob").exists());
    }

    #[test]
    fn reports_a_clean_command_that_fails() {
        let (platform, folder, id) = platform_with_tool_cache();
        install_cleaner(&platform, "echo 'disk on fire' >&2; exit 4");
        let registry = tool_registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        let StepResult::Failed { error, freed } = results(&outcome)[0] else {
            panic!("the step fails");
        };
        assert!(error.contains("cleaner --all"), "{error}");
        assert!(error.contains("disk on fire"), "{error}");
        assert_eq!(*freed, Bytes(0));
        assert!(folder.join("blob").exists());
    }

    #[test]
    fn never_runs_a_clean_command_while_a_file_in_its_folder_is_open() {
        let (mut platform, folder, id) = platform_with_tool_cache();
        install_cleaner(&platform, r#"/bin/rm "$HOME/tool-cache/blob""#);
        platform.open_files = vec![Some(vec![OpenFile::Path(folder.join("kept"))])];
        let registry = tool_registry(platform);

        let outcome = execute(&registry, &[id.into()]);

        assert!(is_skipped(results(&outcome)[0]));
        assert!(folder.join("blob").exists());
    }
}
