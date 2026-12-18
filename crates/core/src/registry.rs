use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock, TryLockError};
use std::thread;

use jiff::tz::TimeZone;

use crate::action::Cleaning;
use crate::git::{self, Git};
use crate::icon::{self, Choice, Image};
use crate::{
    ActionKind, AppCaches, CatalogCaches, Discovery, Docker, Icon, IconSource, Item, ItemId,
    LastScan, Measured, Platform, PlatformError, Provider, ScanEvent, Section, Snapshot,
    SystemFolders, Timestamp,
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
    last_scan: RwLock<Option<Snapshot>>,
    /// Counts searches and cleanups. A scan keeps what it measured only if
    /// none of them started or ended while it ran.
    generation: AtomicU64,
    /// When the last search started, even one whose scan never ended.
    searched_at: Mutex<Option<Timestamp>>,
    /// Held while the icons the user picked are read or changed, so that a
    /// search never keeps icons from before a change.
    choosing: Mutex<()>,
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
            generation: AtomicU64::new(0),
            searched_at: Mutex::new(None),
            choosing: Mutex::new(()),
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
    /// [`Registry::items`], each folder with its icon.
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
        self.generation.fetch_add(1, Ordering::SeqCst);
        *self
            .searched_at
            .lock()
            .expect("no one panics holding the lock") = Some(snapshot::now());
        let listed: Vec<PathBuf> = self.provided().into_iter().map(|item| item.path).collect();
        let (mut found, in_docker) = thread::scope(|scope| {
            let in_docker = scope.spawn(|| self.docker.list(self.platform()));
            let found = self.discovery.discover(self.platform(), &listed);
            (
                found,
                in_docker.join().expect("listing Docker never panics"),
            )
        });
        let _choosing = self
            .choosing
            .lock()
            .expect("no one panics holding the lock");
        let choices = icon::choices(self.platform.data_dir());
        for item in found.iter_mut().filter(|item| icon::has_icon(&item.kind)) {
            item.icon = self.icon(item, &choices);
        }
        *self
            .discovered
            .write()
            .expect("no one panics holding the lock") = found;
        *self
            .in_docker
            .write()
            .expect("no one panics holding the lock") = in_docker;
        self.generation.fetch_add(1, Ordering::SeqCst);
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
            // Only catalog caches run a tool, and providers list those fresh,
            // so a command read back from the file is never run.
            let mut item = item.clone();
            item.actions
                .retain(|action| !matches!(action, ActionKind::RunTool { .. }));
            match item.section {
                Section::Projects | Section::Worktrees => discovered.push(item),
                Section::Docker => in_docker.push(item),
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

    /// The last scan that measured every item, if any, and whether to scan
    /// again: whether neither it nor a search happened today, in the Mac's
    /// time zone. A search that started today counts even if its scan failed,
    /// so Reclaim does not scan again and again on the same day.
    pub fn last_scan(&self) -> LastScan {
        let snapshot = self
            .last_scan
            .read()
            .expect("no one panics holding the lock")
            .clone();
        LastScan {
            stale: self.stale(snapshot.as_ref().map(|kept| kept.taken_at)),
            snapshot,
        }
    }

    /// Whether to scan again, as [`Registry::last_scan`] says, without
    /// copying the last scan.
    pub fn scan_due(&self) -> bool {
        let taken_at = self
            .last_scan
            .read()
            .expect("no one panics holding the lock")
            .as_ref()
            .map(|kept| kept.taken_at);
        self.stale(taken_at)
    }

    /// Whether neither the scan taken at `taken_at` nor the last search
    /// happened today, in the Mac's time zone.
    fn stale(&self, taken_at: Option<Timestamp>) -> bool {
        let searched_at = *self
            .searched_at
            .lock()
            .expect("no one panics holding the lock");
        let (now, zone) = (snapshot::now(), TimeZone::system());
        let stale = |at| snapshot::is_stale(at, now, &zone);
        stale(taken_at) && stale(searched_at)
    }

    /// Measures [`Registry::items`] with [`crate::scan`]. A scan that runs to
    /// the end becomes the last scan, in memory and in the data folder,
    /// before `on_event` hears `Finished`. One that stops early keeps
    /// nothing.
    pub fn scan(&self, on_event: impl Fn(ScanEvent) -> ControlFlow<()>) -> ControlFlow<()> {
        let generation = self.generation.load(Ordering::SeqCst);
        let started = snapshot::now();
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
        self.keep(
            Snapshot {
                taken_at: started,
                items,
                sizes: sizes.into_inner(),
            },
            generation,
        );
        on_event(ScanEvent::Finished)
    }

    /// Keeps `snapshot` as the last scan, unless a search or a cleanup
    /// started or ended after its scan read `generation`: then what it
    /// measured may be gone. Icons picked while the scan ran are kept too.
    fn keep(&self, mut snapshot: Snapshot, generation: u64) {
        let mut last_scan = self
            .last_scan
            .write()
            .expect("no one panics holding the lock");
        if self.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let discovered = self
            .discovered
            .read()
            .expect("no one panics holding the lock");
        let icons: HashMap<&ItemId, &Option<IconSource>> =
            discovered.iter().map(|now| (&now.id, &now.icon)).collect();
        for item in snapshot.items.iter_mut() {
            if let Some(&icon) = icons.get(&item.id) {
                item.icon = icon.clone();
            }
        }
        drop(icons);
        drop(discovered);
        let _ = snapshot::write(self.platform.data_dir(), &snapshot);
        *last_scan = Some(snapshot);
    }

    /// Drops the last scan, in memory and on disk, after a cleanup changed
    /// the disk, and keeps a scan that is running from becoming the last one.
    /// The next launch then scans, even if the rescan after the cleanup never
    /// finishes.
    pub(crate) fn forget_last_scan(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let mut last_scan = self
            .last_scan
            .write()
            .expect("no one panics holding the lock");
        snapshot::remove(self.platform.data_dir());
        *last_scan = None;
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
        // The command comes from the engine catalog, not from the item,
        // which may have been read back from the last scan's file.
        let command = item
            .actions
            .iter()
            .any(|action| matches!(action, ActionKind::Start { .. }))
            .then(|| self.docker.start_command(self.platform(), &item.path))
            .flatten()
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

    /// The images inside the folder of the project, repo or worktree with
    /// this id that the user can pick as its icon, as paths relative to it,
    /// likely icons first.
    pub fn icon_candidates(&self, id: &ItemId) -> Result<Vec<String>, String> {
        let item = self.with_icon(id).ok_or(GONE)?;
        let ignored = git::ignored(Git::find(self.platform()).as_ref(), &item.path);
        Ok(self.discovery.icons().candidates(&item.path, &ignored))
    }

    /// Makes `choice` the icon of the project, repo or worktree with this
    /// id: an image inside its folder, or the logo of one of its frameworks
    /// or languages. Keeps that choice in the data folder for later
    /// searches. With `None`, forgets the choice. Returns the item's icon
    /// now: the one picked, or else the one Reclaim finds.
    pub fn set_icon(
        &self,
        id: &ItemId,
        choice: Option<&IconSource>,
    ) -> Result<Option<IconSource>, String> {
        let item = self.with_icon(id).ok_or(GONE)?;
        match choice {
            Some(IconSource::Image { file }) if Image::inside(&item.path, file).is_none() => {
                return Err(format!("{file} is not an image in {}.", item.name));
            }
            Some(IconSource::Brand { name }) if !icon::brands(&item).contains(&name.as_str()) => {
                return Err(format!("{} does not use {name}.", item.name));
            }
            _ => {}
        }
        let _choosing = self
            .choosing
            .lock()
            .expect("no one panics holding the lock");
        let data = self.platform.data_dir();
        icon::choose(data, &item.path, choice)
            .map_err(|error| format!("Reclaim could not keep the icon: {error}"))?;
        let icon = self.icon(&item, &icon::choices(data));
        for listed in self
            .discovered
            .write()
            .expect("no one panics holding the lock")
            .iter_mut()
            .filter(|listed| listed.path == item.path && icon::has_icon(&listed.kind))
        {
            listed.icon = icon.clone();
        }
        let mut last_scan = self
            .last_scan
            .write()
            .expect("no one panics holding the lock");
        if let Some(snapshot) = last_scan.as_mut() {
            for listed in snapshot
                .items
                .iter_mut()
                .filter(|listed| listed.path == item.path && icon::has_icon(&listed.kind))
            {
                listed.icon = icon.clone();
            }
            let _ = snapshot::write(data, snapshot);
        }
        Ok(icon)
    }

    /// The bytes of `file`, an image inside the folder of the project, repo
    /// or worktree with this id. `None` if there is no such item now, or if
    /// Reclaim may not show that file.
    pub fn icon_file(&self, id: &ItemId, file: &str) -> Option<Icon> {
        let item = self.with_icon(id)?;
        Image::inside(&item.path, file)?.read()
    }

    /// The icon of a project, repo or worktree: the one the user picked,
    /// while it is still an image Reclaim may show or one of the item's
    /// brands, or else an image Reclaim finds, or else the logo of its main
    /// framework, or else of its main language.
    fn icon(&self, item: &Item, choices: &BTreeMap<PathBuf, Choice>) -> Option<IconSource> {
        let brands = icon::brands(item);
        let picked = choices
            .get(&item.path)
            .map(Choice::source)
            .filter(|source| match source {
                IconSource::Image { file } => Image::inside(&item.path, file).is_some(),
                IconSource::Brand { name } => brands.contains(&name.as_str()),
            });
        picked
            .or_else(|| {
                let file = self.discovery.icons().detect(item)?;
                Some(IconSource::Image { file })
            })
            .or_else(|| {
                let name = (*brands.first()?).to_owned();
                Some(IconSource::Brand { name })
            })
    }

    /// The project, repo or worktree with this id from the last search, if
    /// its folder is still what the search found there.
    fn with_icon(&self, id: &ItemId) -> Option<Item> {
        let item = self
            .discovered
            .read()
            .expect("no one panics holding the lock")
            .iter()
            .find(|item| &item.id == id && icon::has_icon(&item.kind))
            .cloned()?;
        self.discovery
            .confirm(self.platform(), &item)
            .then_some(item)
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

/// Why a command about an item fails when the item is gone.
const GONE: &str = "This item no longer exists. Rescan and try again.";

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
                    icon: None,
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

        // One search: the repo's three facts and the list of its files.
        assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 4);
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
                ScanEvent::Finished => assert!(registry.last_scan().snapshot.is_some()),
                ScanEvent::Progress { .. } => {}
            }
            ControlFlow::Continue(())
        });
        let again = discovering(next_launch);
        again.restore();

        assert_eq!(flow, ControlFlow::Continue(()));
        let last = again.last_scan();
        assert!(!last.stale);
        let kept = last.snapshot.unwrap();
        assert_eq!(kept.items, registry.items());
        assert_eq!(kept.sizes, measured.into_inner().unwrap());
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
        assert_eq!(stopped.last_scan().snapshot, None);
        assert_eq!(again.last_scan().snapshot, None);
    }

    #[test]
    fn a_scan_that_a_search_overtook_keeps_nothing() {
        let platform = FakePlatform::new();
        fs::create_dir(platform.cache.join("com.example.a")).unwrap();
        let next_launch = relaunched(&platform);
        let registry = discovering(platform);
        let searched = std::cell::Cell::new(false);

        let flow = registry.scan(|_| {
            if !searched.replace(true) {
                registry.discover();
            }
            ControlFlow::Continue(())
        });
        let again = discovering(next_launch);
        again.restore();

        assert_eq!(flow, ControlFlow::Continue(()));
        assert_eq!(registry.last_scan().snapshot, None);
        assert_eq!(again.last_scan().snapshot, None);
    }

    #[test]
    fn a_search_today_counts_as_a_scan_today_even_without_a_kept_scan() {
        let registry = discovering(FakePlatform::new());
        assert!(registry.last_scan().stale);

        registry.discover();

        let last = registry.last_scan();
        assert_eq!(last.snapshot, None);
        assert!(!last.stale);
    }

    #[test]
    fn keeps_an_icon_picked_while_the_scan_ran() {
        let platform = FakePlatform::new();
        let (_, id) = repo_with(&platform, &["logo.svg", "docs/shot.png"]);
        let registry = discovering(platform);
        registry.discover();
        let picked = std::cell::Cell::new(false);

        let _ = registry.scan(|_| {
            if !picked.replace(true) {
                registry
                    .set_icon(&id, image("docs/shot.png").as_ref())
                    .unwrap();
            }
            ControlFlow::Continue(())
        });

        let kept = registry.last_scan().snapshot.unwrap();
        let item = kept.items.iter().find(|item| item.id == id).unwrap();
        assert_eq!(item.icon, image("docs/shot.png"));
    }

    #[test]
    fn the_next_launch_shows_an_icon_picked_after_the_scan() {
        let platform = FakePlatform::new();
        let (_, id) = repo_with(&platform, &["logo.svg", "docs/shot.png"]);
        let next_launch = relaunched(&platform);
        let registry = discovering(platform);
        registry.discover();
        let _ = registry.scan(|_| ControlFlow::Continue(()));

        registry
            .set_icon(&id, image("docs/shot.png").as_ref())
            .unwrap();
        let again = discovering(next_launch);
        again.restore();

        let restored = again.last_scan().snapshot.unwrap();
        let item = restored.items.iter().find(|item| item.id == id).unwrap();
        assert_eq!(item.icon, image("docs/shot.png"));
    }

    /// A repo at `code/app` holding these files, and its id.
    fn repo_with(platform: &FakePlatform, files: &[&str]) -> (PathBuf, ItemId) {
        let repo = platform.root.join("code/app");
        fs::create_dir_all(repo.join(".git")).unwrap();
        for file in files {
            let path = repo.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "image").unwrap();
        }
        let id = ItemId::new("git-repo", &repo);
        (repo, id)
    }

    fn listed_icon(registry: &Registry, id: &ItemId) -> Option<IconSource> {
        let items = registry.items();
        let item = items.iter().find(|item| &item.id == id).unwrap();
        item.icon.clone()
    }

    fn image(file: &str) -> Option<IconSource> {
        Some(IconSource::Image {
            file: file.to_owned(),
        })
    }

    fn brand(name: &str) -> Option<IconSource> {
        Some(IconSource::Brand {
            name: name.to_owned(),
        })
    }

    #[test]
    fn the_icon_of_a_project_is_an_image_in_a_known_place_else_its_main_framework_or_language() {
        let platform = FakePlatform::new();
        let (_, node) = repo_with(
            &platform,
            &["package.json", "logo.svg", "public/favicon.svg"],
        );
        let plain = platform.root.join("code/plain");
        fs::create_dir_all(plain.join(".git")).unwrap();
        fs::write(plain.join("logo.png"), "image").unwrap();
        let web = platform.root.join("code/web");
        fs::create_dir_all(web.join(".git")).unwrap();
        fs::write(
            web.join("package.json"),
            r#"{ "dependencies": { "react": "19" } }"#,
        )
        .unwrap();
        fs::write(web.join("main.tsx"), "").unwrap();
        let infra = platform.root.join("code/infra");
        fs::create_dir_all(infra.join(".git")).unwrap();
        fs::write(infra.join("main.tf"), "").unwrap();
        let bare = platform.root.join("code/bare");
        fs::create_dir_all(bare.join(".git")).unwrap();
        let registry = discovering(platform);

        registry.discover();

        assert_eq!(listed_icon(&registry, &node), image("public/favicon.svg"));
        let id = |path: &Path| ItemId::new("git-repo", path);
        assert_eq!(listed_icon(&registry, &id(&plain)), image("logo.png"));
        assert_eq!(listed_icon(&registry, &id(&web)), brand("React"));
        assert_eq!(listed_icon(&registry, &id(&infra)), brand("Terraform"));
        assert_eq!(listed_icon(&registry, &id(&bare)), None);
    }

    #[test]
    fn a_picked_icon_wins_and_stays_after_a_new_search() {
        let platform = FakePlatform::new();
        let (_, id) = repo_with(&platform, &["logo.svg", "docs/shot.png", "deploy.tf"]);
        let registry = discovering(platform);
        registry.discover();

        let picked = registry.set_icon(&id, image("docs/shot.png").as_ref());
        let listed = listed_icon(&registry, &id);
        registry.discover();

        assert_eq!(picked, Ok(image("docs/shot.png")));
        assert_eq!(listed, image("docs/shot.png"));
        assert_eq!(listed_icon(&registry, &id), image("docs/shot.png"));
        assert_eq!(
            registry.set_icon(&id, brand("Terraform").as_ref()),
            Ok(brand("Terraform"))
        );
        registry.discover();
        assert_eq!(listed_icon(&registry, &id), brand("Terraform"));
        assert_eq!(registry.set_icon(&id, None), Ok(image("logo.svg")));
        registry.discover();
        assert_eq!(listed_icon(&registry, &id), image("logo.svg"));
    }

    #[test]
    fn a_picked_icon_whose_file_is_gone_gives_way_to_the_one_found() {
        let platform = FakePlatform::new();
        let (repo, id) = repo_with(&platform, &["logo.svg", "docs/shot.png"]);
        let registry = discovering(platform);
        registry.discover();
        registry
            .set_icon(&id, image("docs/shot.png").as_ref())
            .unwrap();

        fs::remove_file(repo.join("docs/shot.png")).unwrap();
        registry.discover();

        assert_eq!(listed_icon(&registry, &id), image("logo.svg"));
    }

    #[test]
    fn refuses_to_pick_a_file_that_is_not_an_image_in_the_folder_or_a_brand_it_does_not_use() {
        let platform = FakePlatform::new();
        let (repo, id) = repo_with(&platform, &["logo.svg", "notes.txt", "main.go"]);
        fs::write(repo.parent().unwrap().join("outside.png"), "image").unwrap();
        let registry = discovering(platform);
        registry.discover();

        assert!(
            registry
                .set_icon(&id, image("../outside.png").as_ref())
                .is_err()
        );
        assert!(registry.set_icon(&id, image("notes.txt").as_ref()).is_err());
        assert!(registry.set_icon(&id, brand("Rust").as_ref()).is_err());
        assert!(registry.set_icon(&id, brand("Go").as_ref()).is_ok());
        assert!(
            registry
                .set_icon(&ItemId::new("git-repo", Path::new("/nope")), None)
                .is_err()
        );
        assert_eq!(listed_icon(&registry, &id), brand("Go"));
    }

    #[test]
    fn serves_icon_files_only_from_the_folders_of_projects_repos_and_worktrees() {
        let platform = FakePlatform::new();
        let (_, repo) = repo_with(&platform, &["logo.svg"]);
        let cache = platform.cache.join("com.example.a");
        fs::create_dir(&cache).unwrap();
        fs::write(cache.join("logo.png"), "image").unwrap();
        let registry = discovering(platform);
        registry.discover();

        let served = registry.icon_file(&repo, "logo.svg");

        assert_eq!(
            served.map(|icon| (icon.bytes, icon.content_type)),
            Some((b"image".to_vec(), "image/svg+xml"))
        );
        assert_eq!(registry.icon_file(&repo, "../app/logo.svg"), None);
        let cache = ItemId::new("app-cache", &cache);
        assert_eq!(registry.icon_file(&cache, "logo.png"), None);
        assert_eq!(registry.icon_candidates(&cache), Err(GONE.to_owned()));
        assert_eq!(
            registry.icon_candidates(&repo),
            Ok(vec!["logo.svg".to_owned()])
        );
    }
}
