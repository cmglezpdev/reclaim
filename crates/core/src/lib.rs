//! Reclaim's engine: measures, detects and cleans. It has no UI.
//!
//! The Tauri app and the CLI are thin layers on top of this crate.
//! The UI only shows and asks; every decision and every deletion happens here.

/// Version of the engine, shown in the app to check the UI is wired to the core.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
