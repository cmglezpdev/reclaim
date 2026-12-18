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

pub trait Platform: Send + Sync {
    fn id(&self) -> &'static str;
    fn home_dir(&self) -> &Path;
    fn cache_dir(&self) -> &Path;
    fn temp_dir(&self) -> &Path;
    fn data_dir(&self) -> &Path;
    fn free_space(&self, path: &Path) -> io::Result<Bytes>;
    fn open_files(&self) -> io::Result<Vec<OpenFile>>;
    fn working_folders(&self) -> io::Result<Vec<OpenFile>>;
    fn user_env(&self) -> &HashMap<OsString, OsString>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenFile {
    Path(PathBuf),
    StartsWith(OsString),
}

impl OpenFile {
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

pub(crate) fn current() -> Result<Box<dyn Platform>, PlatformError> {
    #[cfg(target_os = "macos")]
    return Ok(Box::new(macos::MacOs::new()?));

    #[cfg(not(target_os = "macos"))]
    Err(PlatformError::Unsupported)
}
