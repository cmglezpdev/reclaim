use crate::platform;
use crate::{Item, Platform, PlatformError, Provider, SystemFolders};

/// Everything the engine knows how to find, wired once at startup.
pub struct Registry {
    platform: Box<dyn Platform>,
    providers: Vec<Box<dyn Provider>>,
}

impl Registry {
    pub fn new(platform: Box<dyn Platform>, providers: Vec<Box<dyn Provider>>) -> Self {
        Self {
            platform,
            providers,
        }
    }

    /// The registry for the current platform with every built-in provider.
    pub fn with_defaults() -> Result<Self, PlatformError> {
        Ok(Self::new(
            platform::current()?,
            vec![Box::new(SystemFolders)],
        ))
    }

    /// Items from every provider.
    pub fn items(&self) -> Vec<Item> {
        self.providers
            .iter()
            .flat_map(|provider| provider.items(self.platform.as_ref()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    use super::*;

    struct FakePlatform;

    impl Platform for FakePlatform {
        fn id(&self) -> &'static str {
            "fake"
        }

        fn home_dir(&self) -> &Path {
            Path::new("/fake")
        }

        fn cache_dir(&self) -> &Path {
            Path::new("/fake/caches")
        }

        fn temp_dir(&self) -> &Path {
            Path::new("/fake/tmp")
        }
    }

    fn registry() -> Registry {
        Registry::new(Box::new(FakePlatform), vec![Box::new(SystemFolders)])
    }

    #[test]
    fn lists_the_platform_cache_and_temp_folders() {
        let paths: Vec<PathBuf> = registry()
            .items()
            .into_iter()
            .map(|item| item.path)
            .collect();

        assert_eq!(
            paths,
            [PathBuf::from("/fake/caches"), PathBuf::from("/fake/tmp")]
        );
    }

    #[test]
    fn item_ids_are_unique() {
        let items = registry().items();
        let ids: HashSet<_> = items.iter().map(|item| &item.id).collect();

        assert_eq!(ids.len(), items.len());
    }
}
