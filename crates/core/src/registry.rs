use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock, TryLockError};
use std::thread;

use crate::action::Cleaning;
use crate::{
    ActionKind, AppCaches, CatalogCaches, Discovery, Docker, Item, ItemId, LastScan, Measured,
    Platform, PlatformError, Provider, ScanEvent, Section, Snapshot, SystemFolders,
};
use crate::{docker, platform, snapshot};

/// Everything the engine knows how to find, wired once at startup.
pub struct Registry {
    platform: Box<dyn Platform>,
    providers: Vec<Box<dyn Provider>>,
    discovery: Discovery,
    /// What the last search of the home folder found. It only says where to
    /// look: [`Registry::find`] checks the folder again.
    discovered: RwLock<Vec<Item>>,
    /// Held while a search runs.
    searching: Mutex<()>,
    docker: Docker,
    /// What Docker held at the last search. [`Registry::removals`] asks
    /// Docker again.
    in_docker: RwLock<Vec<Item>>,
    /// The last scan that measured every item, kept in the data folder too.
    last_scan: RwLock<Option<Snapshot>>,
}

impl Registry {
    pub fn new(
        platform: Box<dyn Platform>,
        providers: Vec<Box<dyn Provider>>,
        discovery: Discovery,
    ) -> Self {
        Self {
            platform,
            providers,
            discovery,
            discovered: RwLock::new(Vec::new()),
            searching: Mutex::new(()),
            docker: Docker::none(),
            in_docker: RwLock::new(Vec::new()),
            last_scan: RwLock::new(None),
        }
    }

    /// This registry, listing the VM disks of these Docker engines and what
    /// the current one holds.
    pub fn with_docker(mut self, docker: Docker) -> Self {
        self.docker = docker;
        self
    }

    /// The registry for the current platform with every built-in provider
    /// and detector.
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
            Discovery::builtin(),
        )
        .with_docker(Docker::builtin()))
    }

    pub fn platform(&self) -> &dyn Platform {
        self.platform.as_ref()
    }

    /// Searches the home folder again for repos, worktrees and projects, and
    /// asks Docker what it holds at the same time. Keeps what both find for
    /// [`Registry::items`].
    ///
    /// Slow: it reads every folder the search does not skip, asks `git`
    /// about each repo and worktree, and Docker adds up every volume. When a
    /// search is already running, waits for it and keeps what it finds
    /// instead of starting another.
    pub fn discover(&self) {
        let _searching = match self.searching.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                let _finished = self.searching.lock();
                return;
            }
        };
        let listed: Vec<PathBuf> = self.provided().into_iter().map(|item| item.path).collect();
        let (found, in_docker) = thread::scope(|scope| {
            let in_docker = scope.spawn(|| self.docker.list(self.platform()));
            let found = self.discovery.discover(self.platform(), &listed);
            (
                found,
                in_docker.join().expect("listing Docker never panics"),
            )
        });
        *self
            .discovered
            .write()
            .expect("no one panics holding the lock") = found;
        *self
            .in_docker
            .write()
            .expect("no one panics holding the lock") = in_docker;
    }

    /// Takes back the last scan that this version of Reclaim kept in the
    /// data folder, if any, so its items are listed and found before the
    /// next search. Like a search's, they only say where to look:
    /// [`Registry::find`] checks the folder again.
    ///
    /// Caches are left out, because providers list them on each call.
    pub fn restore(&self) {
        let Some(snapshot) = snapshot::read(self.platform.data_dir()) else {
            return;
        };
        let mut discovered = Vec::new();
        let mut in_docker = Vec::new();
        for item in &snapshot.items {
            match item.section {
                Section::Projects | Section::Worktrees => discovered.push(item.clone()),
                Section::Docker => in_docker.push(item.clone()),
                Section::Caches => {}
            }
        }
        *self
            .discovered
            .write()
            .expect("no one panics holding the lock") = discovered;
        *self
            .in_docker
            .write()
            .expect("no one panics holding the lock") = in_docker;
        *self
            .last_scan
            .write()
            .expect("no one panics holding the lock") = Some(snapshot);
    }

    /// The last scan that measured every item, and whether it is too old to
    /// show without scanning again.
    pub fn last_scan(&self) -> Option<LastScan> {
        let snapshot = self
            .last_scan
            .read()
            .expect("no one panics holding the lock")
            .clone()?;
        Some(LastScan {
            stale: snapshot.is_stale(snapshot::now()),
            snapshot,
        })
    }

    /// Measures [`Registry::items`] with [`crate::scan`]. A scan that runs to
    /// the end becomes the last scan, in memory and in the data folder,
    /// before `on_event` hears `Finished`. One that stops early keeps
    /// nothing.
    pub fn scan(&self, on_event: impl Fn(ScanEvent) -> ControlFlow<()>) -> ControlFlow<()> {
        let items = self.items();
        let sizes = RefCell::new(Vec::new());
        crate::scan(&items, |event| {
            match event {
                ScanEvent::Measured {
                    ref id,
                    size,
                    files,
                    unreadable,
                } => sizes.borrow_mut().push(Measured {
                    id: id.clone(),
                    size,
                    files,
                    unreadable,
                }),
                ScanEvent::Finished => return ControlFlow::Continue(()),
                ScanEvent::Progress { .. } => {}
            }
            on_event(event)
        })?;
        self.keep(Snapshot {
            taken_at: snapshot::now(),
            items,
            sizes: sizes.into_inner(),
        });
        on_event(ScanEvent::Finished)
    }

    /// Makes `snapshot` the last scan. Writing the file fails only when the
    /// data folder cannot be written, and then the next launch scans again.
    fn keep(&self, snapshot: Snapshot) {
        let mut last_scan = self
            .last_scan
            .write()
            .expect("no one panics holding the lock");
        let _ = snapshot::write(self.platform.data_dir(), &snapshot);
        *last_scan = Some(snapshot);
    }

    /// The worktrees of the last search, each with its verdict: whether
    /// deleting it is safe.
    ///
    /// Slow: asks git about each worktree, and GitHub or Azure DevOps about
    /// the pull request of each branch, over the network. Run it after
    /// [`Registry::discover`], so the list shows before it ends.
    pub fn inspect(&self) -> Vec<Item> {
        self.discovery.inspect(self.platform(), &self.items())
    }

    /// How to remove each worktree and each Docker item among `items` right
    /// now, from a verdict made again for those items only and from what
    /// Docker says now, or why Reclaim keeps it. Other items are not in the map.
    pub(crate) fn removals(&self, items: &[Item]) -> HashMap<ItemId, Result<Cleaning, String>> {
        let mut removals = self.discovery.removals(self.platform(), items);
        removals.extend(self.docker.cleanings(self.platform(), items));
        removals
    }

    /// Starts the engine of the item with this id, if the item offers it,
    /// and waits until Docker answers.
    pub fn start(&self, id: &ItemId) -> Result<(), String> {
        let item = self
            .find(id)
            .ok_or("This item no longer exists. Rescan and try again.")?;
        let command = item
            .actions
            .iter()
            .find_map(|action| match action {
                ActionKind::Start { command } => Some(command),
                _ => None,
            })
            .ok_or_else(|| format!("Reclaim cannot start {}.", item.name))?;
        docker::start(self.platform(), command)?;
        // A search that began before the engine answered lists it as
        // stopped. Waiting for it means the rescan after this starts anew.
        drop(self.searching.lock());
        Ok(())
    }

    /// How many uncommitted changes the worktree at `path` has now, leaving
    /// out the ones the catalog ignores. `None` if git cannot tell.
    pub(crate) fn changes(&self, path: &Path) -> Option<u64> {
        self.discovery.changes(self.platform(), path)
    }

    /// Items from every provider and from the last search, one per folder:
    /// when two list the same folder, the one that comes first wins. Then
    /// what Docker held at the last search.
    ///
    /// Each item's `parent` is the nearest item whose folder holds it, or
    /// for something inside Docker, the VM disk that holds it. Add sizes
    /// only of items whose parent is not added too, so that no size counts
    /// twice.
    pub fn items(&self) -> Vec<Item> {
        let mut items = self.merged(self.provided());
        items.extend(self.in_docker_now());
        items
    }

    /// The item with this id, if a provider still lists it, or if the search
    /// found it and its folder is still what the search found there. A
    /// worktree whose folder is gone stays while its repo still lists it.
    /// Docker items come from the last search; planning asks Docker again.
    pub fn find(&self, id: &ItemId) -> Option<Item> {
        if let Some(item) = self.in_docker_now().into_iter().find(|item| &item.id == id) {
            return Some(item);
        }
        let provided = self.provided();
        let is_provided = provided.iter().any(|listed| &listed.id == id);
        let item = self
            .merged(provided)
            .into_iter()
            .find(|item| &item.id == id)?;
        (is_provided || self.discovery.confirm(self.platform(), &item)).then_some(item)
    }

    /// What Docker held at the last search.
    fn in_docker_now(&self) -> Vec<Item> {
        self.in_docker
            .read()
            .expect("no one panics holding the lock")
            .clone()
    }

    /// `provided` followed by what the last search found, one item per
    /// folder, with parents linked.
    fn merged(&self, provided: Vec<Item>) -> Vec<Item> {
        let discovered = self
            .discovered
            .read()
            .expect("no one panics holding the lock")
            .clone();
        let mut folders = HashSet::new();
        let mut items: Vec<Item> = provided
            .into_iter()
            .chain(discovered)
            .filter(|item| folders.insert(item.path.clone()))
            .collect();
        link_parents(&mut items);
        items
    }

    fn provided(&self) -> Vec<Item> {
        self.providers
            .iter()
            .flat_map(|provider| provider.items(self.platform.as_ref()))
            .collect()
    }
}

/// Sets each item's parent to the nearest item whose folder holds it.
fn link_parents(items: &mut [Item]) {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| items[a].path.cmp(&items[b].path));
    // The items whose folders hold the current one, outermost first.
    let mut open: Vec<usize> = Vec::new();
    for index in order {
        while open
            .last()
            .is_some_and(|&outer| !items[index].path.starts_with(&items[outer].path))
        {
            open.pop();
        }
        items[index].parent = open.last().map(|&outer| items[outer].id.clone());
        open.push(index);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::thread;
    use std::time::Duration;

    use tempfile::TempDir;

    use super::*;
    use crate::platform::fake::FakePlatform;
    use crate::{Risk, Section};

    fn registry(platform: FakePlatform) -> Registry {
        Registry::new(
            Box::new(platform),
            vec![Box::new(AppCaches), Box::new(SystemFolders)],
            Discovery::none(),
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
            Discovery::none(),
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
                    parent: None,
                    last_change: None,
                    group: None,
                    verdict: None,
                    size: None,
                })
                .collect()
        }
    }

    #[test]
    fn lists_a_folder_once_and_links_folders_inside_it_to_it() {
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
            Discovery::none(),
        );

        let parents: Vec<(PathBuf, Option<ItemId>)> = registry
            .items()
            .into_iter()
            .map(|item| (item.path, item.parent))
            .collect();

        let listed = |path: &str| Some(ItemId::new("listed", Path::new(path)));
        assert_eq!(
            parents,
            [
                (PathBuf::from("/caches/npm/_cacache"), listed("/caches/npm")),
                (PathBuf::from("/caches/pnpm"), None),
                (PathBuf::from("/caches/npm"), None),
                (PathBuf::from("/caches/pnpm/v10"), listed("/caches/pnpm")),
                (PathBuf::from("/caches/npm-other"), None),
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
            Discovery::none(),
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

    fn discovering(platform: FakePlatform) -> Registry {
        Registry::new(
            Box::new(platform),
            vec![Box::new(AppCaches)],
            Discovery::builtin(),
        )
    }

    #[test]
    fn lists_repos_from_the_last_search_and_finds_them_while_they_last() {
        let platform = FakePlatform::new();
        let repo = platform.root.join("code/app");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let registry = discovering(platform);
        let id = ItemId::new("git-repo", &repo);

        assert_eq!(registry.find(&id), None);
        registry.discover();
        assert_eq!(registry.find(&id).map(|item| item.path), Some(repo.clone()));

        fs::remove_dir(repo.join(".git")).unwrap();
        assert!(registry.items().iter().any(|item| item.id == id));
        assert_eq!(registry.find(&id), None);
    }

    #[test]
    fn a_search_asked_for_while_one_runs_waits_for_it_instead() {
        let platform = FakePlatform::new();
        let calls = platform.root.join("git-calls");
        platform.install_tool(
            "git",
            &format!("echo call >> '{}'; /bin/sleep 0.3", calls.display()),
        );
        fs::create_dir_all(platform.root.join("code/app/.git")).unwrap();
        let registry = discovering(platform);

        thread::scope(|scope| {
            scope.spawn(|| registry.discover());
            thread::sleep(Duration::from_millis(100));
            registry.discover();
        });

        assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 3);
        assert_eq!(registry.items().len(), 1);
    }

    #[test]
    fn the_parent_of_an_item_is_the_nearest_item_around_it() {
        let platform = FakePlatform::new();
        let outer = platform.root.join("outer");
        let middle = outer.join("libs/middle");
        let inner = middle.join("packages/inner");
        let beside = platform.root.join("outer-2");
        for repo in [&outer, &middle, &inner, &beside] {
            fs::create_dir_all(repo.join(".git")).unwrap();
        }
        fs::create_dir(platform.cache.join("com.example.a")).unwrap();
        let registry = discovering(platform);
        registry.discover();

        let parents: Vec<(PathBuf, Option<ItemId>)> = registry
            .items()
            .into_iter()
            .map(|item| (item.path, item.parent))
            .collect();

        let repo = |path: &Path| Some(ItemId::new("git-repo", path));
        assert!(parents.contains(&(outer.clone(), None)));
        assert!(parents.contains(&(middle.clone(), repo(&outer))));
        assert!(parents.contains(&(inner, repo(&middle))));
        assert!(parents.contains(&(beside, None)));
        assert!(parents.iter().all(|(path, parent)| {
            !path.starts_with(registry.platform().cache_dir()) || parent.is_none()
        }));
    }

    /// A platform on the same folders as `platform`, as when Reclaim
    /// launches again.
    fn relaunched(platform: &FakePlatform) -> FakePlatform {
        let mut again = FakePlatform::new();
        again.root = platform.root.clone();
        again.cache = platform.cache.clone();
        again.temp = platform.temp.clone();
        again.data = platform.data.clone();
        again.env = platform.env.clone();
        again
    }

    #[test]
    fn the_next_launch_lists_and_finds_what_a_finished_scan_measured() {
        let platform = FakePlatform::new();
        let repo = platform.root.join("code/app");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join("main.rs"), "fn main() {}").unwrap();
        fs::create_dir(platform.cache.join("com.example.a")).unwrap();
        let next_launch = relaunched(&platform);
        let registry = discovering(platform);
        registry.discover();
        let measured = Mutex::new(Vec::new());

        let flow = registry.scan(|event| {
            match event {
                ScanEvent::Measured {
                    id,
                    size,
                    files,
                    unreadable,
                } => measured.lock().unwrap().push(Measured {
                    id,
                    size,
                    files,
                    unreadable,
                }),
                ScanEvent::Finished => assert!(registry.last_scan().is_some()),
                ScanEvent::Progress { .. } => {}
            }
            ControlFlow::Continue(())
        });
        let again = discovering(next_launch);
        again.restore();

        assert_eq!(flow, ControlFlow::Continue(()));
        let last = again.last_scan().unwrap();
        assert!(!last.stale);
        assert_eq!(last.snapshot.items, registry.items());
        assert_eq!(last.snapshot.sizes, measured.into_inner().unwrap());
        assert_eq!(again.items(), registry.items());
        assert_eq!(
            again
                .find(&ItemId::new("git-repo", &repo))
                .map(|item| item.path),
            Some(repo)
        );
    }

    #[test]
    fn a_scan_stopped_early_keeps_nothing() {
        let platform = FakePlatform::new();
        fs::create_dir(platform.cache.join("com.example.a")).unwrap();
        let next_launch = relaunched(&platform);
        let stopped = registry(platform);

        let flow = stopped.scan(|_| ControlFlow::Break(()));
        let again = registry(next_launch);
        again.restore();

        assert_eq!(flow, ControlFlow::Break(()));
        assert_eq!(stopped.last_scan().map(|last| last.snapshot), None);
        assert_eq!(again.last_scan().map(|last| last.snapshot), None);
    }
}
