use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use specta::Type;

use crate::history::History;
use crate::{ActionKind, Bytes, Item, ItemId, Platform, Registry, Risk, measure};

/// What cleaning some items would do. Making a plan touches nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub steps: Vec<PlanStep>,
    /// Items the plan leaves out, and why.
    pub left_out: Vec<LeftOut>,
    /// What the steps hold now, so the most the plan can free.
    pub total: Bytes,
}

/// One item and what the plan does to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PlanStep {
    pub id: ItemId,
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
    pub action: ActionKind,
    pub size: Bytes,
    pub risk: Risk,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub id: ItemId,
    pub reason: String,
}

/// Why no plan could be made for the items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PlanError {
    /// High-risk items are cleaned one at a time, never in bulk.
    BulkHighRisk { names: Vec<String> },
}

/// What running a plan did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub steps: Vec<StepOutcome>,
    /// What the steps that ran held just before they ran.
    pub estimated: Bytes,
    /// The growth in free disk space while the steps ran.
    pub freed: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StepOutcome {
    pub id: ItemId,
    pub result: StepResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StepResult {
    /// `freed` is measured from free disk space, not from the plan.
    Done { freed: Bytes },
    /// Nothing was touched.
    Skipped { reason: String },
    /// The step stopped partway after freeing `freed`.
    Failed { error: String, freed: Bytes },
}

/// Plans cleaning the items with these ids, measuring each one now.
///
/// Items that are gone or cannot be cleaned are left out. Fails when the plan
/// would clean a high-risk item together with any other item.
pub fn plan(registry: &Registry, ids: &[ItemId]) -> Result<Plan, PlanError> {
    let mut items = Vec::new();
    let mut left_out = Vec::new();
    for id in ids {
        match registry.find(id) {
            None => left_out.push(LeftOut {
                id: id.clone(),
                reason: "It no longer exists.".to_owned(),
            }),
            Some(item) if !item.actions.contains(&ActionKind::Delete) => left_out.push(LeftOut {
                id: id.clone(),
                reason: "Reclaim cannot clean it yet.".to_owned(),
            }),
            Some(item) => items.push(item),
        }
    }

    let high_risk: Vec<String> = items
        .iter()
        .filter(|item| item.risk == Risk::High)
        .map(|item| item.name.clone())
        .collect();
    if items.len() > 1 && !high_risk.is_empty() {
        return Err(PlanError::BulkHighRisk { names: high_risk });
    }

    let steps: Vec<PlanStep> = items.into_iter().map(step).collect();
    let total = Bytes(steps.iter().map(|step| step.size.0).sum());
    Ok(Plan {
        steps,
        left_out,
        total,
    })
}

fn step(item: Item) -> PlanStep {
    PlanStep {
        size: measure(&item.path, |_, _| {}).size,
        id: item.id,
        kind: item.kind,
        name: item.name,
        path: item.path,
        action: ActionKind::Delete,
        risk: item.risk,
    }
}

/// Plans the items again from their ids and runs the plan.
///
/// Right before each step it checks again that the folder is the same and that
/// no process has a file open inside it, and skips the step otherwise. Every
/// step that gets that far is recorded in the history.
pub fn execute(registry: &Registry, ids: &[ItemId]) -> Result<Outcome, PlanError> {
    let plan = plan(registry, ids)?;
    let platform = registry.platform();
    let mut outcome = Outcome {
        steps: plan
            .left_out
            .into_iter()
            .map(|left_out| StepOutcome {
                id: left_out.id,
                result: StepResult::Skipped {
                    reason: left_out.reason,
                },
            })
            .collect(),
        ..Outcome::default()
    };

    let mut ready = platform
        .open_files()
        .map_err(|error| format!("Could not check whether it is in use: {error}"))
        .and_then(|open_files| {
            let history = History::open(platform.data_dir())
                .map_err(|error| format!("Could not open the history file: {error}"))?;
            Ok((open_files, history))
        });

    for step in plan.steps {
        let (result, recorded) = match &mut ready {
            Err(reason) => (
                StepResult::Skipped {
                    reason: reason.clone(),
                },
                Ok(()),
            ),
            Ok((open_files, history)) => {
                let result = run(platform, &step, open_files);
                let recorded = history.record(&step, &result);
                (result, recorded)
            }
        };
        if let Err(error) = recorded {
            ready = Err(format!(
                "Reclaim stopped because it could not write the history file: {error}"
            ));
        }
        if let StepResult::Done { freed } | StepResult::Failed { freed, .. } = result {
            outcome.estimated.0 += step.size.0;
            outcome.freed.0 += freed.0;
        }
        outcome.steps.push(StepOutcome {
            id: step.id,
            result,
        });
    }
    Ok(outcome)
}

fn run(platform: &dyn Platform, step: &PlanStep, open_files: &[PathBuf]) -> StepResult {
    let skipped = |reason: String| StepResult::Skipped { reason };
    if let Some(reason) = changed(&step.path) {
        return skipped(reason.to_owned());
    }
    if let Some(file) = open_files.iter().find(|file| file.starts_with(&step.path)) {
        return skipped(format!("It is in use: {} is open.", file.display()));
    }
    let volume = step.path.parent().unwrap_or(&step.path);
    let Ok(before) = platform.free_space(volume) else {
        return skipped("Could not read the free space on its disk.".to_owned());
    };

    let removed = match step.action {
        ActionKind::Delete => fs::remove_dir_all(&step.path),
        ActionKind::Reveal => unreachable!("plans only hold actions that free space"),
    };

    let after = platform.free_space(volume).unwrap_or(before);
    let freed = Bytes(after.0.saturating_sub(before.0));
    match removed {
        Ok(()) => StepResult::Done { freed },
        Err(error) => StepResult::Failed {
            error: error.to_string(),
            freed,
        },
    }
}

/// Why the folder at `path` is no longer the one that was planned, if it is not.
fn changed(path: &Path) -> Option<&'static str> {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return Some("It no longer exists.");
    };
    if !metadata.is_dir() {
        return Some("It is no longer a folder; it may have become a link.");
    }
    if fs::canonicalize(path).ok().as_deref() != Some(path) {
        return Some("Its real location changed; a folder above it may have become a link.");
    }
    None
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;

    use super::*;
    use crate::history::HISTORY_FILE;
    use crate::platform::fake::FakePlatform;
    use crate::{AppCaches, Provider, Section, SystemFolders};

    fn write_bytes(path: &Path, len: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; len]).unwrap();
    }

    fn registry(platform: FakePlatform) -> Registry {
        Registry::new(
            Box::new(platform),
            vec![Box::new(AppCaches), Box::new(SystemFolders)],
        )
    }

    /// A platform with one app cache folder holding `len` bytes.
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
        assert_eq!(plan.steps[0].action, ActionKind::Delete);
        assert!(folder.join("data/blob").exists());
    }

    #[test]
    fn deletes_a_cache_folder_and_measures_what_it_freed() {
        let (platform, folder, id) = platform_with_cache(300);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id]).unwrap();

        assert_eq!(results(&outcome), [&StepResult::Done { freed: Bytes(300) }]);
        assert_eq!((outcome.estimated, outcome.freed), (Bytes(300), Bytes(300)));
        assert!(!folder.exists());
    }

    #[test]
    fn reports_freed_space_from_the_disk_not_from_the_plan() {
        let (platform, folder, id) = platform_with_cache(1000);
        fs::hard_link(folder.join("data/blob"), platform.root.join("kept")).unwrap();
        let registry = registry(platform);

        let outcome = execute(&registry, &[id]).unwrap();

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
        let outcome = execute(&registry, &[id]).unwrap();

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
        let outcome = execute(&registry, &[id]).unwrap();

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

        let outcome = execute(&registry, &[id]).unwrap();

        assert!(matches!(results(&outcome)[0], StepResult::Done { .. }));
        assert!(!folder.exists());
        assert!(elsewhere.path().join("precious").exists());
    }

    #[test]
    fn skips_a_folder_with_a_file_open_inside() {
        let (mut platform, folder, id) = platform_with_cache(10);
        platform.open_files = Some(vec![folder.join("data/blob")]);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id]).unwrap();

        assert!(is_skipped(results(&outcome)[0]));
        assert!(folder.join("data/blob").exists());
    }

    #[test]
    fn a_file_open_in_a_sibling_with_a_longer_name_does_not_block() {
        let (mut platform, folder, id) = platform_with_cache(10);
        platform.open_files = Some(vec![platform.cache.join("com.example.app2/file")]);
        let registry = registry(platform);

        let outcome = execute(&registry, &[id]).unwrap();

        assert!(matches!(results(&outcome)[0], StepResult::Done { .. }));
        assert!(!folder.exists());
    }

    #[test]
    fn skips_everything_when_it_cannot_check_what_is_in_use() {
        let (mut platform, folder, id) = platform_with_cache(10);
        platform.open_files = None;
        let registry = registry(platform);

        let outcome = execute(&registry, &[id]).unwrap();

        assert!(is_skipped(results(&outcome)[0]));
        assert!(folder.exists());
    }

    #[test]
    fn leaves_out_the_temp_folder() {
        let platform = FakePlatform::new();
        write_bytes(&platform.temp.join("scratch"), 10);
        let temp_id = ItemId::new("temp-files", &platform.temp);
        let temp = platform.temp.clone();
        let registry = registry(platform);

        let plan = plan(&registry, std::slice::from_ref(&temp_id)).unwrap();
        let outcome = execute(&registry, &[temp_id]).unwrap();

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

        execute(&registry, std::slice::from_ref(&id)).unwrap();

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
        assert_eq!(entry["action"], "delete");
        assert_eq!(entry["size"], 300);
        assert_eq!(entry["result"]["type"], "done");
        assert_eq!(entry["result"]["freed"], 300);
        assert!(entry["at"].as_u64().unwrap() > 0);
    }

    /// Lists the items it was given, to plan items no real provider makes yet.
    struct Fixed(Vec<Item>);

    impl Provider for Fixed {
        fn id(&self) -> &'static str {
            "fixed"
        }

        fn items(&self, _platform: &dyn Platform) -> Vec<Item> {
            self.0.clone()
        }
    }

    fn deletable(name: &str, risk: Risk) -> Item {
        let path = PathBuf::from("/nowhere").join(name);
        Item {
            id: ItemId::new("fixed", &path),
            kind: "fixed".to_owned(),
            name: name.to_owned(),
            path,
            section: Section::Caches,
            risk,
            facts: Vec::new(),
            actions: vec![ActionKind::Delete],
        }
    }

    #[test]
    fn rejects_a_high_risk_item_in_bulk_but_plans_it_alone() {
        let risky = deletable("risky", Risk::High);
        let safe = deletable("safe", Risk::Low);
        let registry = Registry::new(
            Box::new(FakePlatform::new()),
            vec![Box::new(Fixed(vec![risky.clone(), safe.clone()]))],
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
}
