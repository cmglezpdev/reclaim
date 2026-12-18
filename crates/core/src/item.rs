use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{IconSource, Locate, ToolCommand};

/// Something the app shows: a folder, a cache, a repo, a Docker image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    /// What the item is, such as `user-caches`.
    pub kind: String,
    pub name: String,
    /// Where the item's bytes are on disk: its folder, or for something
    /// inside Docker, the disk file of Docker's VM.
    pub path: PathBuf,
    /// What the item takes on disk, when its source knows better than a walk
    /// of `path`: Docker for its images, containers and volumes, the blocks
    /// a sparse VM disk really uses. The scan walks `path` only without it.
    pub size: Option<Bytes>,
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
    /// Whether removing the item loses nothing the user could want, once
    /// Reclaim has checked. `None` until it has, or if it never checks
    /// items of this kind.
    pub verdict: Option<Verdict>,
    /// What stands for the item: an image inside its folder or the logo of
    /// one of its frameworks or languages, that the user picked or that
    /// Reclaim found. Only folders of projects, repos and worktrees have one.
    pub icon: Option<IconSource>,
}

/// Stable identity of an item, made from its kind and its path or name.
///
/// The UI sends ids back to name items; it never sends paths.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct ItemId(String);

impl ItemId {
    pub fn new(kind: &str, path: &Path) -> Self {
        Self(format!("{kind}:{}", path.display()))
    }

    /// The id of an item that is not a folder, named by its source, such as
    /// a Docker volume.
    pub(crate) fn named(kind: &str, name: &str) -> Self {
        Self(format!("{kind}:{name}"))
    }
}

/// An id the page sent in a URL, such as the address of an icon.
impl From<String> for ItemId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

/// A size on disk, in bytes.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type,
)]
pub struct Bytes(pub u64);

/// A moment in time, in whole seconds since 1970-01-01 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
pub struct Timestamp(pub u64);

/// Where the UI lists an item. A section is a filter over items, not a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Fact {
    pub label: String,
    pub value: FactValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum FactValue {
    Text(String),
    Bytes(Bytes),
}

/// Whether removing an item is safe, and the checks that decided it.
///
/// Its safety is always the worst safety of its checks, so a single check
/// that is not safe, or that Reclaim could not make, keeps the item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    safety: Safety,
    checks: Vec<Check>,
}

impl Verdict {
    /// The verdict of these checks. With no checks it is unknown.
    pub(crate) fn new(checks: Vec<Check>) -> Self {
        let safety = checks
            .iter()
            .map(|check| check.safety)
            .max()
            .unwrap_or(Safety::Unknown);
        Self { safety, checks }
    }

    pub fn safety(&self) -> Safety {
        self.safety
    }

    pub fn checks(&self) -> &[Check] {
        &self.checks
    }
}

/// How safe removing an item is, from best to worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Safety {
    Safe,
    /// Reclaim could not check, so it keeps the item.
    Unknown,
    NotSafe,
}

/// One thing Reclaim checked before calling an item safe to remove, such as
/// "No uncommitted changes".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub safety: Safety,
    pub text: String,
}

impl Check {
    pub(crate) fn new(safety: Safety, text: impl Into<String>) -> Self {
        Self {
            safety,
            text: text.into(),
        }
    }
}

/// An action the UI may offer for an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ActionKind {
    /// Show the item in Finder.
    Reveal,
    Delete,
    /// Delete the whole folder, the user's own work included. Offered by the
    /// project's own Delete checkbox, never by a checkbox that selects junk.
    DeleteProject,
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
    /// Remove a git worktree with git, so its repo forgets it too.
    RemoveWorktree,
    /// Remove it with the `docker` command, which refuses while a container
    /// uses it.
    Docker,
    /// Start the engine the item belongs to, so Reclaim can list what it
    /// holds. Only ever runs when the user asks.
    Start {
        command: ToolCommand,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(checks: &[Safety]) -> Safety {
        let checks = checks.iter().map(|safety| Check::new(*safety, ""));
        Verdict::new(checks.collect()).safety()
    }

    #[test]
    fn a_verdict_is_safe_only_when_every_check_is_safe() {
        assert_eq!(verdict(&[Safety::Safe, Safety::Safe]), Safety::Safe);
        assert_eq!(verdict(&[]), Safety::Unknown);
        assert_eq!(verdict(&[Safety::Safe, Safety::Unknown]), Safety::Unknown);
        assert_eq!(
            verdict(&[Safety::Unknown, Safety::NotSafe, Safety::Safe]),
            Safety::NotSafe
        );
    }
}
