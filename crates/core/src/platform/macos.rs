use std::path::{Path, PathBuf};

use super::{Platform, PlatformError};

pub struct MacOs {
    home: PathBuf,
    cache: PathBuf,
    temp: PathBuf,
}

impl MacOs {
    pub fn new() -> Result<Self, PlatformError> {
        let home = std::env::home_dir().ok_or(PlatformError::HomeNotFound)?;
        Ok(Self {
            cache: home.join("Library/Caches"),
            temp: std::env::temp_dir(),
            home,
        })
    }
}

impl Platform for MacOs {
    fn id(&self) -> &'static str {
        "macos"
    }

    fn home_dir(&self) -> &Path {
        &self.home
    }

    fn cache_dir(&self) -> &Path {
        &self.cache
    }

    fn temp_dir(&self) -> &Path {
        &self.temp
    }
}
