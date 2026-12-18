#![cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        reason = "tests set up and inspect fixtures with plain commands"
    )
)]

//! Reclaim's engine: measures, detects and cleans. It has no UI.
//!
//! The Tauri app and the CLI are thin layers on top of this crate.
//! The UI only shows and asks; every decision and every deletion happens here.

mod action;
mod catalog;
mod detect;
mod discover;
mod docker;
mod forge;
mod git;
mod history;
mod icon;
mod item;
mod measure;
mod platform;
mod process;
mod project;
mod provider;
mod registry;
mod removal;
mod snapshot;
mod stack;
mod tool;
mod verdict;
mod worktree;

pub use action::{
    Approved, LeftOut, Outcome, Plan, PlanError, PlanStep, StepAction, StepOutcome, StepResult,
    execute, plan,
};
pub use catalog::{CatalogCaches, Locate};
pub use detect::{Detection, Detector, DirView, Entry, EntryKind};
pub use discover::Discovery;
pub use docker::Docker;
pub use icon::{Icon, IconSource};
pub use item::{
    ActionKind, Bytes, Check, Fact, FactValue, Item, ItemId, Risk, Safety, Section, Timestamp,
    Verdict,
};
pub use measure::{Measurement, ScanEvent, measure, scan};
pub use platform::{OpenFile, Platform, PlatformError};
pub use provider::{AppCaches, Provider, SystemFolders};
pub use registry::Registry;
pub use removal::Backup;
pub use snapshot::{LastScan, Measured, Snapshot};
pub use tool::ToolCommand;
