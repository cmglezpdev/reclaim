use std::fs;
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Bytes, Item, ItemId, Timestamp};

const LAST_SCAN_FILE: &str = "last-scan.json";

const PARTIAL_FILE: &str = "last-scan.json.tmp";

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
    /// again: whether it was taken on an earlier calendar day in `zone`.
    /// One taken after `now`, because the clock moved back, is too old.
    pub fn is_stale(&self, now: Timestamp, zone: &TimeZone) -> bool {
        match (day(self.taken_at, zone), day(now, zone)) {
            (Some(taken), Some(today)) => self.taken_at > now || taken != today,
            _ => true,
        }
    }
}

/// The calendar day `at` falls on in `zone`.
fn day(at: Timestamp, zone: &TimeZone) -> Option<Date> {
    let second = i64::try_from(at.0).ok()?;
    let instant = jiff::Timestamp::from_second(second).ok()?;
    Some(zone.to_datetime(instant).date())
}

/// The last scan, and whether it is too old to show without scanning again.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LastScan {
    pub snapshot: Snapshot,
    pub stale: bool,
}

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

pub(crate) fn read(dir: &Path) -> Option<Snapshot> {
    let text = fs::read(dir.join(LAST_SCAN_FILE)).ok()?;
    let stored: Stored<Snapshot> = serde_json::from_slice(&text).ok()?;
    (stored.version == env!("CARGO_PKG_VERSION")).then_some(stored.snapshot)
}

/// Deletes the kept snapshot, if there is one. A file that cannot be
/// deleted is read back on the next launch, so it is a stale cache at worst.
pub(crate) fn remove(dir: &Path) {
    let _ = fs::remove_file(dir.join(LAST_SCAN_FILE));
}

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

    /// Five hours behind UTC, like Havana or New York in winter.
    fn zone() -> TimeZone {
        TimeZone::fixed(jiff::tz::offset(-5))
    }

    /// The moment it is `hour` o'clock on day `day` of December 2026 in `zone`.
    fn at(day: i8, hour: i8, minute: i8, zone: &TimeZone) -> Timestamp {
        let local = jiff::civil::date(2026, 12, day).at(hour, minute, 0, 0);
        let instant = zone.to_timestamp(local).unwrap();
        Timestamp(u64::try_from(instant.as_second()).unwrap())
    }

    fn taken_at(seconds: u64) -> Snapshot {
        Snapshot {
            taken_at: Timestamp(seconds),
            items: Vec::new(),
            sizes: Vec::new(),
        }
    }

    #[test]
    fn a_snapshot_is_stale_from_the_next_calendar_day_or_when_taken_in_the_future() {
        let zone = zone();
        let evening = taken_at(at(15, 17, 0, &zone).0);

        assert!(!evening.is_stale(at(15, 23, 59, &zone), &zone));
        assert!(evening.is_stale(at(16, 9, 0, &zone), &zone));
        assert!(taken_at(at(15, 23, 59, &zone).0).is_stale(at(16, 0, 1, &zone), &zone));
        assert!(!taken_at(at(16, 0, 1, &zone).0).is_stale(at(16, 23, 0, &zone), &zone));
        assert!(evening.is_stale(at(15, 16, 0, &zone), &zone));
    }

    #[test]
    fn the_calendar_day_is_the_one_in_the_users_time_zone() {
        let zone = zone();
        let before_utc_midnight = taken_at(at(15, 18, 0, &zone).0);
        let after_utc_midnight = at(15, 20, 0, &zone);

        assert!(!before_utc_midnight.is_stale(after_utc_midnight, &zone));
        assert!(before_utc_midnight.is_stale(after_utc_midnight, &TimeZone::UTC));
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
