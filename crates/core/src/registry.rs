use crate::platform;
use crate::{
    AppCaches, CatalogCaches, Item, ItemId, Platform, PlatformError, Provider, SystemFolders,
};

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
    ///
    /// The catalog comes first, so its caches win over generic app caches.
    pub fn with_defaults() -> Result<Self, PlatformError> {
        Ok(Self::new(
            platform::current()?,
            vec![
                Box::new(CatalogCaches::builtin()),
                Box::new(AppCaches),
                Box::new(SystemFolders),
            ],
        ))
    }

    pub fn platform(&self) -> &dyn Platform {
        self.platform.as_ref()
    }

    /// Items from every provider, in order, leaving out an item whose folder
    /// is the same as, or inside, the folder of an item listed before it. A
    /// later item whose folder holds an earlier one stays listed, so the bytes
    /// of the inner folder count in both.
    pub fn items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::new();
        for item in self
            .providers
            .iter()
            .flat_map(|provider| provider.items(self.platform.as_ref()))
        {
            if !items.iter().any(|kept| item.path.starts_with(&kept.path)) {
                items.push(item);
            }
        }
        items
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
    use crate::platform::fake::FakePlatform;
    use crate::{Risk, Section};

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
    fn a_catalog_cache_replaces_the_app_cache_for_the_same_folder() {
        let platform = FakePlatform::new();
        let folder = platform.cache.join("tool");
        fs::create_dir(&folder).unwrap();
        fs::create_dir(platform.cache.join("other")).unwrap();
        let catalog = CatalogCaches::parse(
            r#"
            [[cache]]
            id = "tool"
            name = "Tool cache"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            paths.fake = ["~/caches/tool"]
            "#,
        )
        .unwrap();
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(catalog), Box::new(AppCaches)],
        );

        let kinds: Vec<(String, PathBuf)> = registry
            .items()
            .into_iter()
            .map(|item| (item.kind, item.path))
            .collect();

        assert_eq!(
            kinds,
            [
                ("tool".to_owned(), folder.clone()),
                ("app-cache".to_owned(), folder.with_file_name("other")),
            ]
        );
    }

    struct Listed(Vec<PathBuf>);

    impl Provider for Listed {
        fn id(&self) -> &'static str {
            "listed"
        }

        fn items(&self, _platform: &dyn Platform) -> Vec<Item> {
            self.0
                .iter()
                .map(|path| Item {
                    id: ItemId::new("listed", path),
                    kind: "listed".to_owned(),
                    name: "Listed".to_owned(),
                    path: path.clone(),
                    section: Section::Caches,
                    risk: Risk::Low,
                    facts: Vec::new(),
                    actions: Vec::new(),
                })
                .collect()
        }
    }

    #[test]
    fn leaves_out_a_folder_inside_one_already_listed_but_keeps_one_around_it() {
        let first = Listed(vec![
            PathBuf::from("/caches/npm/_cacache"),
            PathBuf::from("/caches/pnpm"),
        ]);
        let second = Listed(vec![
            PathBuf::from("/caches/npm"),
            PathBuf::from("/caches/pnpm/v10"),
            PathBuf::from("/caches/pnpm"),
            PathBuf::from("/caches/npm-other"),
        ]);
        let registry = Registry::new(
            Box::new(FakePlatform::new()),
            vec![Box::new(first), Box::new(second)],
        );

        let paths: Vec<PathBuf> = registry.items().into_iter().map(|item| item.path).collect();

        assert_eq!(
            paths,
            [
                PathBuf::from("/caches/npm/_cacache"),
                PathBuf::from("/caches/pnpm"),
                PathBuf::from("/caches/npm"),
                PathBuf::from("/caches/npm-other"),
            ]
        );
    }

    #[test]
    fn keeps_the_temp_files_item_when_a_tool_cache_lives_inside_it() {
        let platform = FakePlatform::new();
        let folder = platform.temp.join("tool");
        fs::create_dir(&folder).unwrap();
        let temp = platform.temp.clone();
        let catalog = CatalogCaches::parse(
            r#"
            [[cache]]
            id = "tool"
            name = "Tool cache"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            paths.fake = ["~/tmp/tool"]
            "#,
        )
        .unwrap();
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(catalog), Box::new(SystemFolders)],
        );

        let kinds: Vec<(String, PathBuf)> = registry
            .items()
            .into_iter()
            .map(|item| (item.kind, item.path))
            .collect();

        assert_eq!(
            kinds,
            [("tool".to_owned(), folder), ("temp-files".to_owned(), temp),]
        );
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
