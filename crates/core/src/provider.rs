use std::path::Path;

use crate::{ActionKind, Fact, FactValue, Item, ItemId, Platform, Risk};

/// Lists items by asking a tool or the system instead of walking folders.
pub trait Provider: Send + Sync {
    /// Short name of the provider, such as `system-folders`.
    fn id(&self) -> &'static str;
    fn items(&self, platform: &dyn Platform) -> Vec<Item>;
}

/// The system folders that hold caches and temporary files.
pub struct SystemFolders;

impl Provider for SystemFolders {
    fn id(&self) -> &'static str {
        "system-folders"
    }

    fn items(&self, platform: &dyn Platform) -> Vec<Item> {
        vec![
            folder("user-caches", "App caches", platform.cache_dir(), Risk::Low),
            folder(
                "temp-files",
                "Temporary files",
                platform.temp_dir(),
                Risk::Medium,
            ),
        ]
    }
}

fn folder(kind: &str, name: &str, path: &Path, risk: Risk) -> Item {
    Item {
        id: ItemId::new(kind, path),
        kind: kind.to_owned(),
        name: name.to_owned(),
        path: path.to_owned(),
        size: None,
        risk,
        facts: vec![Fact {
            label: "Regenerates".to_owned(),
            value: FactValue::Text("Yes, apps recreate it".to_owned()),
        }],
        actions: vec![ActionKind::Reveal],
    }
}
