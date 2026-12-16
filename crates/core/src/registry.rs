use crate::platform;
use crate::{AppCaches, Item, ItemId, Platform, PlatformError, Provider, SystemFolders};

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
            vec![Box::new(AppCaches), Box::new(SystemFolders)],
        ))
    }

    /// Items from every provider.
    pub fn items(&self) -> Vec<Item> {
        self.providers
            .iter()
            .flat_map(|provider| provider.items(self.platform.as_ref()))
            .collect()
    }

    /// The item with this id, if a provider still lists it.
    pub fn find(&self, id: &ItemId) -> Option<Item> {
        self.items().into_iter().find(|item| &item.id == id)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};

    use tempfile::TempDir;

    use super::*;

    struct FakePlatform {
        home: TempDir,
        cache: PathBuf,
        temp: PathBuf,
    }

    impl FakePlatform {
        fn new() -> Self {
            let home = TempDir::new().unwrap();
            let cache = home.path().join("caches");
            let temp = home.path().join("tmp");
            fs::create_dir_all(&cache).unwrap();
            fs::create_dir_all(&temp).unwrap();
            Self { home, cache, temp }
        }
    }

    impl Platform for FakePlatform {
        fn id(&self) -> &'static str {
            "fake"
        }

        fn home_dir(&self) -> &Path {
            self.home.path()
        }

        fn cache_dir(&self) -> &Path {
            &self.cache
        }

        fn temp_dir(&self) -> &Path {
            &self.temp
        }
    }

    fn registry(platform: FakePlatform) -> Registry {
        Registry::new(
            Box::new(platform),
            vec![Box::new(AppCaches), Box::new(SystemFolders)],
        )
    }

    #[test]
    fn lists_each_app_cache_folder_and_the_temp_folder() {
        let platform = FakePlatform::new();
        let cache = platform.cache.clone();
        let temp = platform.temp.clone();
        fs::create_dir(cache.join("com.example.b")).unwrap();
        fs::create_dir(cache.join("com.example.a")).unwrap();
        fs::write(cache.join("loose-file"), "x").unwrap();

        let paths: Vec<PathBuf> = registry(platform)
            .items()
            .into_iter()
            .map(|item| item.path)
            .collect();

        assert_eq!(
            paths,
            [
                cache.join("com.example.a"),
                cache.join("com.example.b"),
                temp
            ]
        );
    }

    #[test]
    fn skips_symlinked_cache_folders() {
        let platform = FakePlatform::new();
        let elsewhere = TempDir::new().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), platform.cache.join("linked")).unwrap();

        let names: Vec<String> = registry(platform)
            .items()
            .into_iter()
            .map(|item| item.name)
            .collect();

        assert_eq!(names, ["Temporary files"]);
    }

    #[test]
    fn item_ids_are_unique() {
        let platform = FakePlatform::new();
        fs::create_dir(platform.cache.join("com.example.a")).unwrap();
        let items = registry(platform).items();
        let ids: HashSet<_> = items.iter().map(|item| &item.id).collect();

        assert_eq!(ids.len(), items.len());
    }

    #[test]
    fn finds_an_item_by_id() {
        let platform = FakePlatform::new();
        fs::create_dir(platform.cache.join("com.example.a")).unwrap();
        let registry = registry(platform);
        let wanted = registry.items().remove(0);

        assert_eq!(registry.find(&wanted.id), Some(wanted));
    }

    #[test]
    fn finds_nothing_for_an_unknown_id() {
        let registry = registry(FakePlatform::new());

        assert_eq!(
            registry.find(&ItemId::new("app-cache", Path::new("/nope"))),
            None
        );
    }
}
