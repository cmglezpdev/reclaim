use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::ops::ControlFlow;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant};

use jwalk::WalkDirGeneric;
use serde::Serialize;
use specta::Type;

use crate::{Bytes, Item, ItemId};

/// The least time between two progress reports for one folder.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// What measuring a folder found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Measurement {
    /// Apparent size: the sum of file lengths, not the blocks they use.
    pub size: Bytes,
    pub files: u64,
    /// Entries that could not be read, usually for lack of permission.
    pub unreadable: u64,
    /// Folders inside that belong to another volume, such as a disk mounted
    /// there. The walk does not enter them.
    pub other_volumes: u64,
}

/// What a scan reports while it measures items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ScanEvent {
    /// The item is being measured and has this much so far.
    Progress { id: ItemId, size: Bytes, files: u64 },
    Measured {
        id: ItemId,
        size: Bytes,
        files: u64,
        unreadable: u64,
    },
    /// Every item has been measured.
    Finished,
}

/// Measures each item in turn and ends with [`ScanEvent::Finished`].
///
/// Items run one at a time because [`measure`] already reads folders in parallel.
/// When `on_event` returns [`ControlFlow::Break`], the scan stops at once and
/// sends nothing more, not even `Finished`.
pub fn scan(items: &[Item], on_event: impl Fn(ScanEvent) -> ControlFlow<()>) -> ControlFlow<()> {
    for item in items {
        // `?` on a `ControlFlow` returns the `Break` at once and unwraps a `Continue`.
        let measurement = measure(&item.path, |size, files| {
            on_event(ScanEvent::Progress {
                id: item.id.clone(),
                size,
                files,
            })
        })?;
        on_event(ScanEvent::Measured {
            id: item.id.clone(),
            size: measurement.size,
            files: measurement.files,
            unreadable: measurement.unreadable,
        })?;
    }
    on_event(ScanEvent::Finished)
}

/// Adds up the files under `root`, reading folders in parallel.
///
/// Never follows symlinks and never enters another volume. A file with several
/// hard links counts once. Entries it cannot read count as unreadable and the
/// walk goes on. Calls `on_progress` with the running size and file count at
/// most every [`PROGRESS_INTERVAL`], whatever the walk is reading; when it
/// returns [`ControlFlow::Break`], the walk stops and `measure` returns that
/// `Break`.
pub fn measure(
    root: &Path,
    on_progress: impl Fn(Bytes, u64) -> ControlFlow<()>,
) -> ControlFlow<(), Measurement> {
    measure_every(root, PROGRESS_INTERVAL, on_progress)
}

/// [`measure`] to the end, with no progress reports.
pub(crate) fn measure_whole(root: &Path) -> Measurement {
    match measure(root, |_, _| ControlFlow::Continue(())) {
        ControlFlow::Continue(measurement) => measurement,
        ControlFlow::Break(()) => unreachable!("nothing tells the walk to stop"),
    }
}

/// [`measure`] with its own interval, so tests can report on every entry.
fn measure_every(
    root: &Path,
    interval: Duration,
    on_progress: impl Fn(Bytes, u64) -> ControlFlow<()>,
) -> ControlFlow<(), Measurement> {
    let mut total = Measurement::default();
    let Ok(root_metadata) = fs::metadata(root) else {
        total.unreadable = 1;
        return ControlFlow::Continue(total);
    };
    let root_device = root_metadata.dev();

    // Each entry carries its metadata, read on the walker's worker threads.
    let walk = WalkDirGeneric::<((), Option<Metadata>)>::new(root)
        .skip_hidden(false)
        .follow_links(false)
        .process_read_dir(move |_, _, _, children| {
            for entry in children.iter_mut().flatten() {
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                if metadata.is_dir() && metadata.dev() != root_device {
                    entry.read_children = None;
                }
                entry.client_state = Some(metadata);
            }
        });

    let mut seen_links = HashSet::new();
    let mut last_report = Instant::now();
    for entry in walk {
        // Checked before each entry of any kind, so a walk through folders or
        // unreadable entries alone still reports, and can still be stopped.
        if last_report.elapsed() >= interval {
            // Returning drops `walk`, which stops its worker threads.
            on_progress(total.size, total.files)?;
            last_report = Instant::now();
        }
        let Ok(entry) = entry else {
            total.unreadable += 1;
            continue;
        };
        let unreadable_folder = entry
            .read_children
            .as_ref()
            .is_some_and(|children| children.error().is_some());
        if unreadable_folder {
            total.unreadable += 1;
        }
        let Some(metadata) = &entry.client_state else {
            // The entry vanished or could not be read after it was listed.
            total.unreadable += 1;
            continue;
        };
        if metadata.is_dir() {
            if metadata.dev() != root_device {
                total.other_volumes += 1;
            }
            continue;
        }
        if metadata.nlink() > 1 && !seen_links.insert((metadata.dev(), metadata.ino())) {
            continue;
        }
        total.size.0 += metadata.len();
        total.files += 1;
    }
    ControlFlow::Continue(total)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs::{self, Permissions};
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;

    use tempfile::TempDir;

    use super::*;

    fn write_bytes(path: &Path, len: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; len]).unwrap();
    }

    /// Progress events depend on timing, so the scan tests skip them.
    fn is_progress(event: &ScanEvent) -> bool {
        matches!(event, ScanEvent::Progress { .. })
    }

    fn folder_item(path: &Path) -> Item {
        Item {
            id: ItemId::new("test", path),
            kind: "test".into(),
            name: "test".into(),
            path: path.to_path_buf(),
            section: crate::Section::Caches,
            risk: crate::Risk::Low,
            facts: Vec::new(),
            actions: Vec::new(),
            parent: None,
            last_change: None,
        }
    }

    #[test]
    fn sums_nested_and_hidden_files() {
        let root = TempDir::new().unwrap();
        write_bytes(&root.path().join("a"), 10);
        write_bytes(&root.path().join("sub/b"), 20);
        write_bytes(&root.path().join("sub/deep/c"), 30);
        write_bytes(&root.path().join(".hidden/d"), 40);

        let measurement = measure_whole(root.path());

        assert_eq!(
            measurement,
            Measurement {
                size: Bytes(100),
                files: 4,
                unreadable: 0,
                other_volumes: 0
            }
        );
    }

    #[test]
    fn counts_a_hard_linked_file_once() {
        let root = TempDir::new().unwrap();
        write_bytes(&root.path().join("original"), 1000);
        fs::create_dir(root.path().join("other")).unwrap();
        fs::hard_link(root.path().join("original"), root.path().join("other/link")).unwrap();

        let measurement = measure_whole(root.path());

        assert_eq!((measurement.size, measurement.files), (Bytes(1000), 1));
    }

    #[test]
    fn does_not_follow_symlinks_out_of_the_folder() {
        let outside = TempDir::new().unwrap();
        let big_file = outside.path().join("big");
        write_bytes(&big_file, 1_000_000);
        let root = TempDir::new().unwrap();
        symlink(&big_file, root.path().join("file-link")).unwrap();
        symlink(outside.path(), root.path().join("folder-link")).unwrap();

        let measurement = measure_whole(root.path());

        // A symlink's own length is the length of the path it stores.
        let link_lengths = big_file.as_os_str().len() + outside.path().as_os_str().len();
        assert_eq!(
            (measurement.size, measurement.files),
            (Bytes(link_lengths as u64), 2)
        );
    }

    #[test]
    fn counts_an_unreadable_folder_and_sums_the_rest() {
        let root = TempDir::new().unwrap();
        write_bytes(&root.path().join("readable"), 10);
        let locked = root.path().join("locked");
        write_bytes(&locked.join("secret"), 100);
        fs::set_permissions(&locked, Permissions::from_mode(0o000)).unwrap();

        let measurement = measure_whole(root.path());
        fs::set_permissions(&locked, Permissions::from_mode(0o755)).unwrap();

        assert_eq!(
            measurement,
            Measurement {
                size: Bytes(10),
                files: 1,
                unreadable: 1,
                other_volumes: 0
            }
        );
    }

    #[test]
    fn scan_sends_every_item_then_finished() {
        let root = TempDir::new().unwrap();
        write_bytes(&root.path().join("a/file"), 10);
        write_bytes(&root.path().join("b/file"), 20);
        let items = [
            folder_item(&root.path().join("a")),
            folder_item(&root.path().join("b")),
        ];
        let events = RefCell::new(Vec::new());

        let flow = scan(&items, |event| {
            if !is_progress(&event) {
                events.borrow_mut().push(event);
            }
            ControlFlow::Continue(())
        });

        assert_eq!(flow, ControlFlow::Continue(()));
        let events = events.into_inner();
        assert!(matches!(
            events.as_slice(),
            [
                ScanEvent::Measured {
                    size: Bytes(10),
                    ..
                },
                ScanEvent::Measured {
                    size: Bytes(20),
                    ..
                },
                ScanEvent::Finished,
            ]
        ));
    }

    #[test]
    fn scan_stops_when_told_to() {
        let root = TempDir::new().unwrap();
        write_bytes(&root.path().join("a/file"), 10);
        write_bytes(&root.path().join("b/file"), 20);
        let items = [
            folder_item(&root.path().join("a")),
            folder_item(&root.path().join("b")),
        ];
        let events = RefCell::new(Vec::new());

        // Stop right after the first item is measured.
        let flow = scan(&items, |event| {
            if is_progress(&event) {
                return ControlFlow::Continue(());
            }
            events.borrow_mut().push(event);
            ControlFlow::Break(())
        });

        assert_eq!(flow, ControlFlow::Break(()));
        let events = events.into_inner();
        assert!(matches!(
            events.as_slice(),
            [ScanEvent::Measured {
                size: Bytes(10),
                ..
            }]
        ));
    }

    #[test]
    fn measure_stops_partway_when_told_to() {
        let root = TempDir::new().unwrap();
        write_bytes(&root.path().join("a/file"), 10);
        write_bytes(&root.path().join("b/file"), 20);
        let reports = RefCell::new(Vec::new());

        // With no interval, every entry reports. Stop once one file is counted.
        let flow = measure_every(root.path(), Duration::ZERO, |_, files| {
            reports.borrow_mut().push(files);
            if files > 0 {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });

        assert_eq!(flow, ControlFlow::Break(()));
        let reports = reports.into_inner();
        // Some entries were walked first, and nothing came after the stop.
        assert!(reports.len() > 1);
        assert_eq!(reports.last(), Some(&1));
    }

    #[test]
    fn a_missing_folder_is_unreadable() {
        let root = TempDir::new().unwrap();

        let measurement = measure_whole(&root.path().join("gone"));

        assert_eq!(measurement.unreadable, 1);
    }
}
