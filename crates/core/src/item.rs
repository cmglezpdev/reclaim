use std::path::{Path, PathBuf};

use serde::Serialize;
use specta::Type;

/// Something the app shows: a folder, a cache, a repo, an app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    /// What the item is, such as `user-caches`.
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
    /// `None` until the item has been measured.
    pub size: Option<Bytes>,
    pub risk: Risk,
    pub facts: Vec<Fact>,
    /// What the UI may offer to do with the item.
    pub actions: Vec<ActionKind>,
}

/// Stable identity of an item, made from its kind and path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Type)]
pub struct ItemId(String);

impl ItemId {
    pub fn new(kind: &str, path: &Path) -> Self {
        Self(format!("{kind}:{}", path.display()))
    }
}

/// A size on disk, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Type)]
pub struct Bytes(pub u64);

/// How much the user could lose by removing an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ActionKind {
    /// Show the item in Finder.
    Reveal,
    Delete,
}
