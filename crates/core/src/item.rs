use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Locate, ToolCommand};

/// Something the app shows: a folder, a cache, a repo, an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    /// What the item is, such as `user-caches`.
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
    /// Where the UI lists the item.
    pub section: Section,
    pub risk: Risk,
    pub facts: Vec<Fact>,
    /// What the UI may offer to do with the item.
    pub actions: Vec<ActionKind>,
    /// The nearest listed item whose folder holds this one, such as the repo
    /// around a nested repo. Its size already includes this item's size.
    pub parent: Option<ItemId>,
    /// When the user last changed the work the item belongs to, if Reclaim
    /// knows: the newest file of its project, repos inside it included,
    /// leaving out build junk and the folders the search skips.
    pub last_change: Option<Timestamp>,
    /// What the UI lists the item under, together with the other items of
    /// the same group, such as the folder of the repo a worktree belongs to.
    /// The repo can be anywhere, or gone.
    pub group: Option<String>,
}

/// Stable identity of an item, made from its kind and path.
///
/// The UI sends ids back to name items; it never sends paths.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct ItemId(String);

impl ItemId {
    pub fn new(kind: &str, path: &Path) -> Self {
        Self(format!("{kind}:{}", path.display()))
    }
}

/// A size on disk, in bytes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Type)]
pub struct Bytes(pub u64);

/// A moment in time, in whole seconds since 1970-01-01 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Type)]
pub struct Timestamp(pub u64);

/// Where the UI lists an item. A section is a filter over items, not a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    Caches,
    Projects,
    Worktrees,
    Docker,
}

/// How much the user could lose by removing an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

/// A labeled piece of information about an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub label: String,
    pub value: FactValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum FactValue {
    Text(String),
    Bytes(Bytes),
}

/// An action the UI may offer for an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ActionKind {
    /// Show the item in Finder.
    Reveal,
    Delete,
    /// Run the tool's own clean command, which may clean only part of the folder.
    RunTool {
        command: ToolCommand,
        /// How to ask the tool which folder the command cleans.
        locate: Locate,
    },
    /// It cannot be cleaned now, for this reason. A plan leaves it out with it.
    Unavailable {
        reason: String,
    },
}
