use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{IconSource, Locate, ToolCommand};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
    pub size: Option<Bytes>,
    pub section: Section,
    pub risk: Risk,
    pub facts: Vec<Fact>,
    pub actions: Vec<ActionKind>,
    pub parent: Option<ItemId>,
    pub last_change: Option<Timestamp>,
    pub group: Option<String>,
    pub verdict: Option<Verdict>,
    pub icon: Option<IconSource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
pub struct ItemId(String);

impl ItemId {
    pub fn new(kind: &str, path: &Path) -> Self {
        Self(format!("{kind}:{}", path.display()))
    }

    pub(crate) fn named(kind: &str, name: &str) -> Self {
        Self(format!("{kind}:{name}"))
    }
}

impl From<String> for ItemId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type,
)]
pub struct Bytes(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
pub struct Timestamp(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    Caches,
    Projects,
    Worktrees,
    Docker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
    Low,
    Medium,
    High,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    safety: Safety,
    checks: Vec<Check>,
}

impl Verdict {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Safety {
    Safe,
    /// Reclaim could not check, so it keeps the item.
    Unknown,
    NotSafe,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ActionKind {
    Reveal,
    Delete,
    /// Delete the whole folder, the user's own work included. Offered by the
    /// project's own Delete checkbox, never by a checkbox that selects junk.
    DeleteProject,
    RunTool {
        command: ToolCommand,
        locate: Locate,
    },
    Unavailable {
        reason: String,
    },
    /// Remove a git worktree with git, so its repo forgets it too.
    RemoveWorktree,
    /// Remove it with the `docker` command, which refuses while a container
    /// uses it.
    Docker,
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
