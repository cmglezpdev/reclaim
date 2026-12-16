#[cfg(test)]
pub(crate) mod fake;
#[cfg(target_os = "macos")]
mod macos;

use std::fmt;
use std::io;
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
    fn open_files(&self) -> io::Result<Vec<PathBuf>>;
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
