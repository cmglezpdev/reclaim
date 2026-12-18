use std::fs;
use std::path::Path;

use crate::{ActionKind, Fact, FactValue, Item, ItemId, Platform, Risk, Section};

/// Lists items by asking a tool or the system instead of walking folders.
pub trait Provider: Send + Sync {
    /// Short name of the provider, such as `system-folders`.
    fn id(&self) -> &'static str;
    fn items(&self, platform: &dyn Platform) -> Vec<Item>;
}

/// The system folders that hold temporary files.
pub struct SystemFolders;

impl Provider for SystemFolders {
    fn id(&self) -> &'static str {
        "system-folders"
    }

    fn items(&self, platform: &dyn Platform) -> Vec<Item> {
        vec![regenerable_folder(
            "temp-files",
            "Temporary files",
            platform.temp_dir(),
            Risk::Medium,
            vec![ActionKind::Reveal],
        )]
    }
}

/// One item per app folder inside the user's cache folder.
pub struct AppCaches;

impl Provider for AppCaches {
    fn id(&self) -> &'static str {
        "app-caches"
    }

    fn items(&self, platform: &dyn Platform) -> Vec<Item> {
        let Ok(entries) = fs::read_dir(platform.cache_dir()) else {
            return Vec::new();
        };
        let mut items: Vec<Item> = entries
            .flatten()
            // `file_type` does not follow symlinks, so linked folders are skipped.
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                regenerable_folder(
                    "app-cache",
                    &name,
                    &entry.path(),
                    Risk::Low,
                    vec![ActionKind::Reveal, ActionKind::Delete],
                )
            })
            .collect();
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }
}

fn regenerable_folder(
    kind: &str,
    name: &str,
    path: &Path,
    risk: Risk,
    actions: Vec<ActionKind>,
) -> Item {
    Item {
        id: ItemId::new(kind, path),
        kind: kind.to_owned(),
        name: name.to_owned(),
        path: path.to_owned(),
        section: Section::Caches,
        risk,
        facts: vec![Fact {
            label: "Regenerates".to_owned(),
            value: FactValue::Text("Yes, apps recreate it".to_owned()),
        }],
        actions,
        parent: None,
        last_change: None,
        group: None,
        verdict: None,
        icon: None,
        size: None,
    }
}
