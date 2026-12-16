//! Reclaim's engine: measures, detects and cleans. It has no UI.
//!
//! The Tauri app and the CLI are thin layers on top of this crate.
//! The UI only shows and asks; every decision and every deletion happens here.

mod item;
mod platform;
mod provider;
mod registry;

pub use item::{ActionKind, Bytes, Fact, FactValue, Item, ItemId, Risk, Section};
pub use platform::{Platform, PlatformError};
pub use provider::{AppCaches, Provider, SystemFolders};
pub use registry::Registry;
