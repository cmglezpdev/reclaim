use std::fs;
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Bytes, Item, ItemId, Timestamp};

/// The file in the platform's data folder that keeps the last complete scan.
const LAST_SCAN_FILE: &str = "last-scan.json";

/// Where the next snapshot is written before it replaces the last one.
const PARTIAL_FILE: &str = "last-scan.json.tmp";

/// A snapshot older than this is scanned again on launch.
pub const STALE_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

/// The size the last scan measured for one item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Measured {
    pub id: ItemId,
    pub size: Bytes,
    pub files: u64,
    pub unreadable: u64,
}

/// What the last complete scan found: the items and the size of each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub taken_at: Timestamp,
    pub items: Vec<Item>,
    pub sizes: Vec<Measured>,
}

impl Snapshot {
    /// Whether the snapshot is too old to show at `now` without scanning
    /// again. One taken after `now`, because the clock moved back, is.
    pub fn is_stale(&self, now: Timestamp) -> bool {
        now.0
            .checked_sub(self.taken_at.0)
            .is_none_or(|age| age > STALE_AFTER.as_secs())
    }
}

/// The last scan, and whether it is too old to show without scanning again.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LastScan {
    pub snapshot: Snapshot,
    pub stale: bool,
}

/// A snapshot as the file keeps it, with the version of Reclaim that wrote
/// it. Detectors and the catalog change between versions, so a snapshot
/// from another version is not used.
#[derive(Serialize, Deserialize)]
struct Stored<S> {
    version: String,
    #[serde(flatten)]
    snapshot: S,
}

pub(crate) fn now() -> Timestamp {
    Timestamp(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    )
}

/// The snapshot in `dir`, if this version of Reclaim wrote one there.
pub(crate) fn read(dir: &Path) -> Option<Snapshot> {
    let text = fs::read(dir.join(LAST_SCAN_FILE)).ok()?;
    let stored: Stored<Snapshot> = serde_json::from_slice(&text).ok()?;
    (stored.version == env!("CARGO_PKG_VERSION")).then_some(stored.snapshot)
}

/// Replaces the snapshot in `dir`, creating `dir` if needed. A reader sees
/// the old file or the new one whole, never part of one.
pub(crate) fn write(dir: &Path, snapshot: &Snapshot) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let partial = dir.join(PARTIAL_FILE);
    let json = serde_json::to_vec(&Stored {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        snapshot,
    })?;
    fs::write(&partial, json)?;
    fs::rename(partial, dir.join(LAST_SCAN_FILE))
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    const HOUR: u64 = 60 * 60;

    fn taken_at(seconds: u64) -> Snapshot {
        Snapshot {
            taken_at: Timestamp(seconds),
            items: Vec::new(),
            sizes: Vec::new(),
        }
    }

    #[test]
    fn a_snapshot_is_stale_after_a_day_or_when_taken_in_the_future() {
        let now = Timestamp(100 * HOUR);

        assert!(!taken_at(now.0 - 23 * HOUR).is_stale(now));
        assert!(taken_at(now.0 - 25 * HOUR).is_stale(now));
        assert!(taken_at(now.0 + HOUR).is_stale(now));
    }

    #[test]
    fn reads_back_what_it_wrote() {
        let dir = TempDir::new().unwrap();
        let snapshot = taken_at(42);

        write(dir.path(), &snapshot).unwrap();

        assert_eq!(read(dir.path()), Some(snapshot));
        assert!(!dir.path().join(PARTIAL_FILE).exists());
    }

    #[test]
    fn ignores_a_snapshot_from_another_version() {
        let dir = TempDir::new().unwrap();
        let file = |version: &str| {
            format!(r#"{{"version":"{version}","takenAt":42,"items":[],"sizes":[]}}"#)
        };

        fs::write(dir.path().join(LAST_SCAN_FILE), file("0.0.0-other")).unwrap();
        assert_eq!(read(dir.path()), None);

        fs::write(
            dir.path().join(LAST_SCAN_FILE),
            file(env!("CARGO_PKG_VERSION")),
        )
        .unwrap();
        assert_eq!(read(dir.path()), Some(taken_at(42)));
    }

    #[test]
    fn ignores_a_file_that_is_not_a_snapshot() {
        let dir = TempDir::new().unwrap();
        fs::write(dir.path().join(LAST_SCAN_FILE), "{ not json").unwrap();

        assert_eq!(read(dir.path()), None);
    }

    #[test]
    fn finds_nothing_without_a_file() {
        let dir = TempDir::new().unwrap();

        assert_eq!(read(&dir.path().join("missing")), None);
    }
}
