#[cfg(test)]
pub(crate) mod fake;
#[cfg(target_os = "macos")]
mod macos;

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::Bytes;

/// Everything that differs between operating systems.
pub trait Platform: Send + Sync {
    /// Short name of the operating system, such as `macos`.
    fn id(&self) -> &'static str;
    fn home_dir(&self) -> &Path;
    /// Where apps keep per-user caches.
    fn cache_dir(&self) -> &Path;
    fn temp_dir(&self) -> &Path;
    /// Where Reclaim keeps its own files, such as the history of what it deleted.
    fn data_dir(&self) -> &Path;
    /// Space the user can still write on the volume that holds `path`.
    fn free_space(&self, path: &Path) -> io::Result<Bytes>;
    /// Every file and folder the user's processes have open right now,
    /// including each process's working folder.
    fn open_files(&self) -> io::Result<Vec<OpenFile>>;
    /// The working folder of each of the user's processes right now.
    fn working_folders(&self) -> io::Result<Vec<OpenFile>>;
    /// The environment the user's tools run with, `PATH` included, as a
    /// terminal would have it, even when the app was opened from the Finder.
    fn user_env(&self) -> &HashMap<OsString, OsString>;
}

/// A file or folder that a process has open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenFile {
    /// Its full path.
    Path(PathBuf),
    /// Its name could not be read for sure. Its path starts with these bytes,
    /// which may end partway through a file name.
    StartsWith(OsString),
}

impl OpenFile {
    /// Whether this may be `folder` itself or lie inside it.
    pub fn may_be_in(&self, folder: &Path) -> bool {
        match self {
            Self::Path(path) => path.starts_with(folder),
            Self::StartsWith(start) => {
                let start = start.as_bytes();
                let mut folder = folder.as_os_str().as_bytes().to_vec();
                folder.push(b'/');
                folder.starts_with(start) || start.starts_with(&folder)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    HomeNotFound,
    Unsupported,
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HomeNotFound => f.write_str("could not find the user's home directory"),
            Self::Unsupported => f.write_str("this operating system is not supported yet"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// The platform this build runs on.
pub(crate) fn current() -> Result<Box<dyn Platform>, PlatformError> {
    #[cfg(target_os = "macos")]
    return Ok(Box::new(macos::MacOs::new()?));

    #[cfg(not(target_os = "macos"))]
    Err(PlatformError::Unsupported)
}
