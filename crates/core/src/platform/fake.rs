use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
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
    /// The only folder in the fake `PATH`.
    pub bin: PathBuf,
    pub env: HashMap<OsString, OsString>,
    /// What each call to `open_files` reports, in turn, the last one again
    /// once they run out; `None` makes that call fail.
    pub open_files: Vec<Option<Vec<OpenFile>>>,
    open_files_calls: AtomicUsize,
    /// What `working_folders` reports; `None` makes it fail.
    pub working_folders: Option<Vec<OpenFile>>,
}

impl FakePlatform {
    pub fn new() -> Self {
        let home = TempDir::new().unwrap();
        let root = fs::canonicalize(home.path()).unwrap();
        let cache = root.join("caches");
        let temp = root.join("tmp");
        let bin = root.join("bin");
        for dir in [&cache, &temp, &bin] {
            fs::create_dir_all(dir).unwrap();
        }
        let env = HashMap::from([
            ("HOME".into(), root.clone().into()),
            ("PATH".into(), bin.clone().into()),
        ]);
        Self {
            _home: home,
            data: root.join("data"),
            root,
            cache,
            temp,
            bin,
            env,
            open_files: vec![Some(Vec::new())],
            open_files_calls: AtomicUsize::new(0),
            working_folders: Some(Vec::new()),
        }
    }

    /// A platform whose `PATH` holds the real `git`, after the tools that
    /// [`FakePlatform::install_tool`] puts in it.
    pub fn with_git() -> Self {
        let mut platform = Self::new();
        let real = std::env::var_os("PATH").unwrap();
        let path = std::env::join_paths(
            std::iter::once(platform.bin.clone()).chain(std::env::split_paths(&real)),
        )
        .unwrap();
        platform.env.insert("PATH".into(), path);
        platform
    }

    /// Puts a shell script named `name` in the fake `PATH`.
    pub fn install_tool(&self, name: &str, script: &str) {
        let path = self.bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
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

    fn working_folders(&self) -> io::Result<Vec<OpenFile>> {
        self.working_folders
            .clone()
            .ok_or_else(|| io::Error::other("lsof is missing"))
    }

    fn user_env(&self) -> &HashMap<OsString, OsString> {
        &self.env
    }
}

/// Runs the real `git` in `dir` as a test user, with fixed commit dates.
pub fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .env("GIT_COMMITTER_DATE", "2026-11-02T10:00:00Z")
        .env("GIT_AUTHOR_DATE", "2026-11-02T10:00:00Z")
        .output()
        .unwrap()
        .status;
    assert!(status.success(), "git {args:?}");
}
