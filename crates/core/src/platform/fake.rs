use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use tempfile::TempDir;

use super::{OpenFile, Platform};
use crate::Bytes;
use crate::measure::measure_whole;

/// The size of the fake disk.
const CAPACITY: u64 = 1_000_000_000;

/// A platform whose folders live in a fresh temporary folder.
///
/// Its disk holds only that folder, so free space drops by exactly what the
/// folder holds.
pub struct FakePlatform {
    _home: TempDir,
    pub root: PathBuf,
    pub cache: PathBuf,
    pub temp: PathBuf,
    pub data: PathBuf,
    /// What each call to `open_files` reports, in turn, the last one again
    /// once they run out; `None` makes that call fail.
    pub open_files: Vec<Option<Vec<OpenFile>>>,
    open_files_calls: AtomicUsize,
}

impl FakePlatform {
    pub fn new() -> Self {
        let home = TempDir::new().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let cache = root.join("caches");
        let temp = root.join("tmp");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&temp).unwrap();
        Self {
            _home: home,
            data: root.join("data"),
            root,
            cache,
            temp,
            open_files: vec![Some(Vec::new())],
            open_files_calls: AtomicUsize::new(0),
        }
    }
}

impl Platform for FakePlatform {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn home_dir(&self) -> &Path {
        &self.root
    }

    fn cache_dir(&self) -> &Path {
        &self.cache
    }

    fn temp_dir(&self) -> &Path {
        &self.temp
    }

    fn data_dir(&self) -> &Path {
        &self.data
    }

    fn free_space(&self, _path: &Path) -> io::Result<Bytes> {
        Ok(Bytes(CAPACITY - measure_whole(&self.root).size.0))
    }

    fn open_files(&self) -> io::Result<Vec<OpenFile>> {
        let call = self.open_files_calls.fetch_add(1, Ordering::Relaxed);
        self.open_files[call.min(self.open_files.len() - 1)]
            .clone()
            .ok_or_else(|| io::Error::other("lsof is missing"))
    }
}
