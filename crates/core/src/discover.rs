use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use rayon::prelude::*;
use serde::Deserialize;

use crate::action::Cleaning;
use crate::catalog::expand;
use crate::detect::{
    BuildJunk, Detection, Detector, DirView, Entry, EntryKind, GitRepos, JunkEntry, Marker,
    NamePattern, ProjectMarkers, Regenerated, folder_item,
};
use crate::forge::{self, Forge};
use crate::git::{self, Git};
use crate::{Fact, FactValue, Item, ItemId, Platform, Timestamp};
use crate::{icon, removal, verdict, worktree};

/// The catalog of project markers and skipped folders that ships inside the binary.
const BUILTIN: &str = include_str!("../catalog/projects.toml");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    marker: Vec<Marker>,
    #[serde(default)]
    junk: Vec<JunkEntry>,
    skip: Skip,
    #[serde(default)]
    worktrees: worktree::Catalog,
    #[serde(default)]
    icons: CommonIcons,
}

/// The `[icons]` table of `catalog/projects.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommonIcons {
    /// Files that may be the icon of any project, relative to it.
    paths: Vec<String>,
}

/// The `[skip]` table of `catalog/projects.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip {
    names: Vec<NamePattern>,
    /// Folders by platform id, such as `macos`.
    #[serde(default)]
    paths: HashMap<String, Vec<String>>,
}

/// Finds the user's repos, worktrees and projects wherever they keep them,
/// by searching the home folder once and showing each folder to every
/// detector, then asking each repo found for the worktrees it knows.
///
/// Asks forges about the pull requests of worktrees only in
/// [`Discovery::inspect`], after the search, since that waits on the network.
#[derive(Default)]
pub struct Discovery {
    detectors: Vec<Box<dyn Detector>>,
    skip: Skip,
    worktrees: worktree::Catalog,
    forges: Vec<Box<dyn Forge>>,
    /// What tools make again, such as `node_modules`, which the warning
    /// about the ignored files of a worktree leaves out.
    regenerated: Vec<Regenerated>,
    icons: icon::Catalog,
}

/// A folder in which at least one detector recognized something.
struct Found {
    path: PathBuf,
    detections: Vec<Detection>,
    /// When the newest file below it last changed, repos inside it included,
    /// leaving out the junk found in it and the folders the search skips.
    newest: Option<Timestamp>,
}

/// A project kind, such as `Node`, and the folder whose marker gave it away.
struct Kind {
    name: String,
    folder: PathBuf,
}

/// A folder in which a detector recognized something, while the search runs.
struct Pending {
    path: PathBuf,
    detections: Vec<Detection>,
    /// Seconds since 1970 of the newest file seen below it so far, or 0.
    newest: Arc<AtomicU64>,
}

/// What every folder of one search shares.
struct Search<'a> {
    detectors: &'a [Box<dyn Detector>],
    skip_names: &'a [NamePattern],
    skip_paths: HashSet<PathBuf>,
    home: &'a Path,
    device: u64,
    found: Mutex<Vec<Pending>>,
}

impl Discovery {
    /// Finds git repos and the projects in the built-in catalog.
    pub fn builtin() -> Self {
        Self::parse(BUILTIN).expect("a test checks the built-in catalog")
    }

    /// Finds nothing and never reads the disk.
    pub fn none() -> Self {
        Self::default()
    }

    pub(crate) fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let file: CatalogFile = toml::from_str(text)?;
        let regenerated = file
            .junk
            .iter()
            .filter_map(JunkEntry::regenerated)
            .chain([Regenerated::anywhere(&file.worktrees.ignore_changes)])
            .collect();
        let icons = icon::Catalog::new(
            &file.marker,
            file.icons.paths,
            file.skip
                .names
                .iter()
                .chain(file.junk.iter().flat_map(JunkEntry::names))
                .cloned()
                .collect(),
        );
        Ok(Self {
            detectors: vec![
                Box::new(GitRepos),
                Box::new(ProjectMarkers::new(file.marker)),
                Box::new(BuildJunk::new(file.junk)),
            ],
            skip: file.skip,
            worktrees: file.worktrees,
            forges: forge::builtin(),
            regenerated,
            icons,
        })
    }

    /// Where icons are looked for.
    pub(crate) fn icons(&self) -> &icon::Catalog {
        &self.icons
    }

    /// Every repo, worktree and project under the home folder, with its
    /// facts, and the worktrees elsewhere that those repos list.
    ///
    /// Never enters the folders in `listed`, which other parts of Reclaim
    /// already list, the folders the catalog skips, links or other disks.
    pub(crate) fn discover(&self, platform: &dyn Platform, listed: &[PathBuf]) -> Vec<Item> {
        if self.detectors.is_empty() {
            return Vec::new();
        }
        let home = platform.home_dir();
        let Ok(device) = fs::metadata(home).map(|metadata| metadata.dev()) else {
            return Vec::new();
        };
        let skip_paths = self
            .skip
            .paths
            .get(platform.id())
            .into_iter()
            .flatten()
            .filter_map(|template| expand(template, platform))
            .chain(listed.iter().cloned())
            .collect();
        let search = Search {
            detectors: &self.detectors,
            skip_names: &self.skip.names,
            skip_paths,
            home,
            device,
            found: Mutex::new(Vec::new()),
        };
        // Its own threads: waiting on git there must not stall a measurement,
        // which gives up when the shared threads stay busy for a second.
        let Ok(pool) = rayon::ThreadPoolBuilder::new().build() else {
            return Vec::new();
        };
        pool.install(|| {
            // Which folders processes work in is only needed for worktrees,
            // so it is asked while the search reads the disk.
            let working = thread::scope(|threads| {
                let working = threads.spawn(|| platform.working_folders().ok());
                rayon::scope(|scope| search.visit(scope, home.to_owned(), Vec::new(), false));
                working
                    .join()
                    .expect("listing working folders never panics")
            });
            let found = search
                .found
                .into_inner()
                .expect("no folder panics")
                .into_iter()
                .map(|pending| Found {
                    path: pending.path,
                    detections: pending.detections,
                    newest: match pending.newest.load(Ordering::Relaxed) {
                        0 => None,
                        seconds => Some(Timestamp(seconds)),
                    },
                })
                .collect();

            let git = Git::find(platform);
            let worktrees = worktree::Facts::new(&self.worktrees, platform, git.as_ref(), working);
            let mut items: Vec<Item> = resolve(found)
                .into_par_iter()
                .map(|(mut item, kinds)| {
                    add_kinds(git.as_ref(), &mut item, &kinds);
                    item
                })
                .collect();
            items.par_iter_mut().for_each(|item| {
                if worktree::State::of(&item.kind).is_some() {
                    worktrees.describe_found(item);
                } else if item.kind == "git-repo" {
                    let mut facts = git::facts(git.as_ref(), &item.path);
                    facts.append(&mut item.facts);
                    item.facts = facts;
                }
            });
            let elsewhere = worktrees.listed_elsewhere(&items);
            items.extend(elsewhere);
            worktree::find_moved_repos(&mut items);
            items
        })
    }

    /// The worktrees among `items`, each with its verdict: whether deleting
    /// it is safe.
    ///
    /// Slow: asks git about each worktree, and its forge about the pull
    /// request of each branch, over the network.
    pub(crate) fn inspect(&self, platform: &dyn Platform, items: &[Item]) -> Vec<Item> {
        if !items
            .iter()
            .any(|item| worktree::State::of(&item.kind).is_some())
        {
            return Vec::new();
        }
        let git = Git::find(platform);
        let working = platform.working_folders().ok();
        let facts = worktree::Facts::new(&self.worktrees, platform, git.as_ref(), working);
        verdict::inspect(&facts, git.as_ref(), &self.forges, platform, items)
    }

    /// How to remove each worktree among `items` right now, from a verdict
    /// made again, or why Reclaim keeps it. Other items are not in the map.
    ///
    /// Slow for the same reasons as [`Discovery::inspect`].
    pub(crate) fn removals(
        &self,
        platform: &dyn Platform,
        items: &[Item],
    ) -> HashMap<ItemId, Result<Cleaning, String>> {
        if !items
            .iter()
            .any(|item| worktree::State::of(&item.kind).is_some())
        {
            return HashMap::new();
        }
        let git = Git::find(platform);
        let working = platform.working_folders().ok();
        let facts = worktree::Facts::new(&self.worktrees, platform, git.as_ref(), working);
        let judged = verdict::inspect(&facts, git.as_ref(), &self.forges, platform, items);
        removal::plan(&facts, git.as_ref(), &self.regenerated, &judged)
    }

    pub(crate) fn changes(&self, platform: &dyn Platform, path: &Path) -> Option<u64> {
        let git = Git::find(platform)?;
        worktree::Facts::new(&self.worktrees, platform, Some(&git), None).changes(path)
    }

    /// Whether the item's folder is still what the last search found there,
    /// looking at the folder and at the folder that holds it. A worktree
    /// whose folder is gone is confirmed while its repo still lists it.
    ///
    /// Its facts are as of that search.
    pub(crate) fn confirm(&self, platform: &dyn Platform, item: &Item) -> bool {
        if worktree::State::of(&item.kind) == Some(worktree::State::Prunable) {
            return Git::find(platform).is_some_and(|git| worktree::still_prunable(&git, item));
        }
        let is_folder = fs::symlink_metadata(&item.path).is_ok_and(|metadata| metadata.is_dir());
        is_folder
            && [Some(item.path.as_path()), item.path.parent()]
                .into_iter()
                .flatten()
                .filter_map(|dir| {
                    let entries = read_entries(dir)?;
                    let detections = detect(
                        &self.detectors,
                        &DirView {
                            path: dir,
                            entries: &entries,
                            in_tool_folder: in_tool_folder(platform.home_dir(), dir)
                                && !in_worktree(platform.home_dir(), dir),
                        },
                    );
                    Some(Found {
                        path: dir.to_owned(),
                        detections,
                        newest: None,
                    })
                })
                .any(|found| {
                    resolve(vec![found])
                        .iter()
                        .any(|(again, _)| again.id == item.id)
                })
    }
}

impl<'a> Search<'a> {
    /// Shows `dir` to every detector and queues its subfolders on `scope`.
    ///
    /// `owners` hold the newest change of each folder around `dir` where a
    /// detector found something. Reads the times of files only inside such a
    /// folder, since only those times become facts, and adds them to each.
    /// `in_worktree` says whether a folder around `dir` is a worktree.
    fn visit(
        &'a self,
        scope: &rayon::Scope<'a>,
        dir: PathBuf,
        mut owners: Vec<Arc<AtomicU64>>,
        in_worktree: bool,
    ) {
        let Some(entries) = read_entries(&dir) else {
            return;
        };
        let in_worktree = in_worktree
            || (entries
                .iter()
                .any(|entry| entry.name == ".git" && entry.kind == EntryKind::File)
                && worktree::link(&dir).is_some());
        let detections = if dir == self.home {
            Vec::new()
        } else {
            detect(
                self.detectors,
                &DirView {
                    path: &dir,
                    entries: &entries,
                    in_tool_folder: !in_worktree && in_tool_folder(self.home, &dir),
                },
            )
        };
        let items_inside: Vec<&Path> = detections
            .iter()
            .filter_map(|detection| match detection {
                Detection::Item(item) if item.path != dir => Some(item.path.as_path()),
                _ => None,
            })
            .collect();
        if !detections.is_empty() {
            owners.push(Arc::new(AtomicU64::new(0)));
        }
        let mut newest = 0;
        for entry in &entries {
            if entry.kind == EntryKind::Link
                || (entry.kind == EntryKind::File && owners.is_empty())
                || self.skip_names.iter().any(|name| name.matches(&entry.name))
            {
                continue;
            }
            let path = dir.join(&entry.name);
            if items_inside.contains(&path.as_path()) || self.skip_paths.contains(&path) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if entry.kind == EntryKind::File {
                newest = newest.max(seconds_since_1970(metadata.modified().ok()));
            } else if metadata.dev() == self.device {
                let owners = owners.clone();
                scope.spawn(move |scope| self.visit(scope, path, owners, in_worktree));
            }
        }
        for owner in &owners {
            owner.fetch_max(newest, Ordering::Relaxed);
        }
        if !detections.is_empty() {
            let newest = owners.pop().expect("pushed above");
            self.found.lock().expect("no folder panics").push(Pending {
                path: dir,
                detections,
                newest,
            });
        }
    }
}

/// Whether `dir` or a folder around it below `home` is a worktree. Tools such
/// as T3 Code keep worktrees in their hidden folders, but what a worktree
/// holds is the user's project all the same.
fn in_worktree(home: &Path, dir: &Path) -> bool {
    dir.ancestors()
        .take_while(|above| *above != home && above.starts_with(home))
        .any(|above| worktree::link(above).is_some())
}

/// Whether `path` is inside a hidden folder of `home`, such as `~/.vscode`.
fn in_tool_folder(home: &Path, path: &Path) -> bool {
    path.strip_prefix(home)
        .ok()
        .and_then(|inside| inside.iter().next())
        .is_some_and(|top| top.as_bytes().starts_with(b"."))
}

/// The names and types of what `dir` holds, or `None` if it cannot be read.
fn read_entries(dir: &Path) -> Option<Vec<Entry>> {
    let entries = fs::read_dir(dir).ok()?;
    Some(
        entries
            .flatten()
            .filter_map(|entry| {
                let kind = entry.file_type().ok()?;
                let kind = if kind.is_symlink() {
                    EntryKind::Link
                } else if kind.is_dir() {
                    EntryKind::Folder
                } else {
                    EntryKind::File
                };
                Some(Entry {
                    name: entry.file_name(),
                    kind,
                })
            })
            .collect(),
    )
}

fn detect(detectors: &[Box<dyn Detector>], dir: &DirView) -> Vec<Detection> {
    detectors
        .iter()
        .flat_map(|detector| detector.detect(dir))
        .collect()
}

/// Turns what the search found into items, each with the project kinds
/// found in its folder and below, for [`add_kinds`].
///
/// An item owns the folders below its own and the project kinds found
/// there. Project kinds that no item owns make a project item at
/// the outermost folder that has them. Items found inside a folder, such as
/// its `node_modules`, take their last change, section and group from the
/// nearest owner, so a worktree's `node_modules` is listed with it.
fn resolve(mut found: Vec<Found>) -> Vec<(Item, Vec<Kind>)> {
    found.sort_by(|a, b| a.path.cmp(&b.path));
    let mut items: Vec<(Item, Vec<Kind>)> = Vec::new();
    // The folders that own what is found below them, outermost first, each
    // with the index of its item and its newest change.
    let mut owners: Vec<(PathBuf, usize, Option<Timestamp>)> = Vec::new();
    for folder in found {
        while owners
            .last()
            .is_some_and(|(owner, _, _)| !folder.path.starts_with(owner))
        {
            owners.pop();
        }
        let mut kinds = Vec::new();
        let mut inside = Vec::new();
        for detection in folder.detections {
            match detection {
                Detection::Item(mut item) if item.path == folder.path => {
                    item.last_change = folder.newest;
                    owners.push((folder.path.clone(), items.len(), folder.newest));
                    items.push((*item, Vec::new()));
                }
                Detection::Item(item) => inside.push(*item),
                Detection::ProjectKind(name) => kinds.push(Kind {
                    name,
                    folder: folder.path.clone(),
                }),
            }
        }
        if !kinds.is_empty() {
            match owners.last() {
                Some((_, owner, _)) => items[*owner].1.append(&mut kinds),
                None => {
                    let mut project = folder_item("project", &folder.path, Vec::new());
                    project.last_change = folder.newest;
                    owners.push((folder.path.clone(), items.len(), folder.newest));
                    items.push((project, kinds));
                }
            }
        }
        let owner = owners.last().map(|(_, owner, newest)| {
            let owner = &items[*owner].0;
            (owner.section, owner.group.clone(), *newest)
        });
        for mut item in inside {
            item.last_change = folder.newest;
            if let Some((section, group, newest)) = &owner {
                item.last_change = *newest;
                item.section = *section;
                item.group = group.clone();
            }
            items.push((item, Vec::new()));
        }
    }
    items
}

/// Adds the project kinds found in an item's folder and below it as its
/// "Project types" fact, but only those from folders its checkout keeps:
/// an Expo app's `ios` folder that prebuild makes and `.gitignore` leaves
/// out holds an Xcode project, yet the app is not written in Swift.
fn add_kinds(git: Option<&Git>, item: &mut Item, kinds: &[Kind]) {
    let mut inside: Vec<&str> = kinds
        .iter()
        .filter_map(|kind| kind.folder.strip_prefix(&item.path).ok()?.to_str())
        .filter(|folder| !folder.is_empty())
        .collect();
    inside.sort_unstable();
    inside.dedup();
    // Outside a checkout git answers nothing, and every kind counts.
    let ignored = git::ignores(git, &item.path, &inside);
    let mut names: Vec<&str> = kinds
        .iter()
        .filter(|kind| {
            kind.folder
                .strip_prefix(&item.path)
                .ok()
                .and_then(Path::to_str)
                .is_none_or(|folder| !ignored.contains(folder))
        })
        .map(|kind| kind.name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    if !names.is_empty() {
        item.facts.push(Fact {
            label: icon::PROJECT_TYPES.to_owned(),
            value: FactValue::Text(names.join(", ")),
        });
    }
}

fn seconds_since_1970(time: Option<SystemTime>) -> u64 {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::thread;
    use std::time::Duration;

    use tempfile::TempDir;

    use super::*;
    use crate::measure::measure_whole;
    use crate::platform::fake::{FakePlatform, git};
    use crate::{ItemId, Section};

    const CATALOG: &str = r#"
        [[marker]]
        kind = "Node"
        names = ["package.json"]

        [[marker]]
        kind = ".NET"
        names = ["*.csproj"]

        [[junk]]
        kind = "node-modules"
        names = ["node_modules"]
        next_to = ["package.json"]
        regenerates = "Yes"
        risk = "low"

        [[junk]]
        kind = "dotnet-build"
        names = ["bin", "obj"]
        next_to = ["*.csproj"]
        regenerates = "Yes"
        risk = "low"

        [skip]
        names = ["node_modules", ".git", ".DS_Store", "*.app"]
        paths.fake = ["~/Library"]

        [[worktrees.creator]]
        name = "T3 Code"
        paths = ["~/.t3/worktrees"]

        [[worktrees.creator]]
        name = "Claude Code"
        paths = ["*/.claude/worktrees"]
        "#;

    fn mkdir(platform: &FakePlatform, path: &str) -> PathBuf {
        let path = platform.root.join(path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn touch(platform: &FakePlatform, path: &str) -> PathBuf {
        let path = platform.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "").unwrap();
        path
    }

    fn discover(platform: &FakePlatform, listed: &[PathBuf]) -> Vec<Item> {
        let mut items = Discovery::parse(CATALOG)
            .unwrap()
            .discover(platform, listed);
        items.sort_by(|a, b| a.path.cmp(&b.path));
        items
    }

    fn kinds_and_paths(items: &[Item]) -> Vec<(&str, &Path)> {
        items
            .iter()
            .map(|item| (item.kind.as_str(), item.path.as_path()))
            .collect()
    }

    fn fact<'a>(item: &'a Item, label: &str) -> Option<&'a str> {
        item.facts
            .iter()
            .find(|fact| fact.label == label)
            .map(|fact| match &fact.value {
                FactValue::Text(text) => text.as_str(),
                FactValue::Bytes(_) => panic!("{label} is text"),
            })
    }

    #[test]
    fn searches_the_deepest_folder_a_path_can_reach() {
        let platform = FakePlatform::new();
        touch(&platform, "deep/package.json");
        let mut path = platform.root.join("deep");
        while path.as_os_str().len() < 1020 {
            path.push("a");
        }
        fs::create_dir_all(&path).unwrap();

        let items = discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [("project", &*platform.root.join("deep"))]
        );
    }

    #[test]
    fn the_builtin_catalog_is_valid() {
        let catalog: CatalogFile = toml::from_str(BUILTIN).unwrap();

        assert!(!catalog.marker.is_empty());
        assert!(!catalog.junk.is_empty());
        assert!(catalog.skip.paths.contains_key("macos"));
    }

    #[test]
    fn finds_build_junk_next_to_its_project_and_never_looks_inside() {
        let platform = FakePlatform::new();
        mkdir(&platform, "app/.git");
        touch(&platform, "app/package.json");
        touch(&platform, "app/node_modules/dep/package.json");
        mkdir(&platform, "app/node_modules/dep/node_modules");
        touch(&platform, "app/api/Api.csproj");
        mkdir(&platform, "app/api/bin/Debug/vendored/.git");
        mkdir(&platform, "app/api/obj");
        mkdir(&platform, "app/docs/bin");
        mkdir(&platform, "loose/node_modules");

        let items = discover(&platform, &[]);

        let root = &platform.root;
        assert_eq!(
            kinds_and_paths(&items),
            [
                ("git-repo", root.join("app").as_path()),
                ("dotnet-build", root.join("app/api/bin").as_path()),
                ("dotnet-build", root.join("app/api/obj").as_path()),
                ("node-modules", root.join("app/node_modules").as_path()),
            ]
        );
        assert_eq!(items[3].name, "app/node_modules");
    }

    /// Sets when `path` last changed to `seconds` after 1970.
    fn changed_at(path: &Path, seconds: u64) {
        fs::File::open(path)
            .unwrap()
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(seconds))
            .unwrap();
    }

    #[test]
    fn the_last_change_of_a_project_and_its_junk_is_its_newest_own_file() {
        let platform = FakePlatform::new();
        let app = mkdir(&platform, "app/.git").parent().unwrap().to_owned();
        let source = touch(&platform, "app/src/main.ts");
        touch(&platform, "app/package.json");
        touch(&platform, "app/node_modules/dep/index.js");
        touch(&platform, "app/.DS_Store");
        touch(&platform, "app/.git/HEAD");
        for path in [
            "app/package.json",
            "app/src",
            "app/node_modules/dep/index.js",
            "app/node_modules/dep",
            "app/node_modules",
            "app/.DS_Store",
            "app/.git/HEAD",
            "app/.git",
            "app",
        ] {
            changed_at(&platform.root.join(path), 1_000_000_000);
        }
        changed_at(&source, 1_500_000_000);
        // A folder's own time moves when Finder or a build adds something to it.
        for newer in [
            "app/node_modules/dep/index.js",
            "app/node_modules",
            "app/.DS_Store",
            "app/.git/HEAD",
            "app/src",
        ] {
            changed_at(&platform.root.join(newer), 1_700_000_000);
        }

        let items = discover(&platform, &[]);

        assert_eq!(items[0].path, app);
        let changes: Vec<Option<Timestamp>> = items.iter().map(|item| item.last_change).collect();
        assert_eq!(changes, [Some(Timestamp(1_500_000_000)); 2]);
    }

    #[test]
    fn finds_repos_and_projects_at_any_depth() {
        let platform = FakePlatform::new();
        let repo = mkdir(&platform, "code/app/.git")
            .parent()
            .unwrap()
            .to_owned();
        let project = touch(&platform, "a/b/c/d/service/Api.csproj")
            .parent()
            .unwrap()
            .to_owned();

        let items = discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [("project", project.as_path()), ("git-repo", repo.as_path())]
        );
        assert!(items.iter().all(|item| item.section == Section::Projects));
    }

    #[test]
    fn project_kinds_inside_a_repo_are_facts_of_the_repo() {
        let platform = FakePlatform::new();
        mkdir(&platform, "app/.git");
        touch(&platform, "app/package.json");
        touch(&platform, "app/server/Api.csproj");
        touch(&platform, "app/web/package.json");

        let items = discover(&platform, &[]);

        assert_eq!(items.len(), 1);
        assert_eq!(fact(&items[0], "Project types"), Some(".NET, Node"));
    }

    #[test]
    fn project_kinds_in_folders_a_repo_ignores_are_left_out() {
        let platform = FakePlatform::with_git();
        let app = repo(&platform, "app");
        fs::write(app.join(".gitignore"), "/generated\n").unwrap();
        touch(&platform, "app/package.json");
        touch(&platform, "app/generated/Api.csproj");
        touch(&platform, "app/generated/deep/Web.csproj");
        let shop = repo(&platform, "shop");
        fs::write(shop.join(".gitignore"), "/generated\n").unwrap();
        touch(&platform, "shop/generated/Api.csproj");
        touch(&platform, "shop/server/Api.csproj");

        let items = discover(&platform, &[]);

        assert_eq!(fact(&items[0], "Project types"), Some("Node"));
        assert_eq!(fact(&items[1], "Project types"), Some(".NET"));
    }

    #[test]
    fn a_project_without_a_repo_is_listed_once_at_its_outermost_folder() {
        let platform = FakePlatform::new();
        let outer = touch(&platform, "site/package.json")
            .parent()
            .unwrap()
            .to_owned();
        touch(&platform, "site/packages/ui/package.json");
        touch(&platform, "site/api/Api.csproj");

        let items = discover(&platform, &[]);

        assert_eq!(kinds_and_paths(&items), [("project", outer.as_path())]);
        assert_eq!(fact(&items[0], "Project types"), Some(".NET, Node"));
    }

    #[test]
    fn a_repo_inside_a_repo_is_an_item_with_its_own_kinds() {
        let platform = FakePlatform::new();
        let outer = mkdir(&platform, "outer/.git").parent().unwrap().to_owned();
        let inner = mkdir(&platform, "outer/vendor/inner/.git")
            .parent()
            .unwrap()
            .to_owned();
        touch(&platform, "outer/vendor/inner/package.json");

        let items = discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [("git-repo", outer.as_path()), ("git-repo", inner.as_path())]
        );
        assert_eq!(fact(&items[0], "Project types"), None);
        assert_eq!(fact(&items[1], "Project types"), Some("Node"));
    }

    /// A repo at `path` with one commit.
    fn repo(platform: &FakePlatform, path: &str) -> PathBuf {
        let repo = mkdir(platform, path);
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        git(
            &repo,
            &["commit", "--quiet", "--allow-empty", "-m", "first"],
        );
        repo
    }

    fn add_worktree(repo: &Path, path: &Path, branch: &str) {
        let path = path.to_str().unwrap();
        git(repo, &["worktree", "add", "--quiet", "-b", branch, path]);
    }

    #[test]
    fn lists_each_worktree_of_a_repo_wherever_it_is_under_its_repo() {
        let platform = FakePlatform::with_git();
        let app = repo(&platform, "code/app");
        let nested = app.join(".claude/worktrees/agent-1");
        let t3 = platform.root.join(".t3/worktrees/app/t3-1");
        let elsewhere = TempDir::new().unwrap();
        let outside = fs::canonicalize(elsewhere.path()).unwrap().join("review");
        let vanished = platform.root.join("code/app-vanished");
        for (path, branch) in [
            (&nested, "a"),
            (&t3, "b"),
            (&outside, "c"),
            (&vanished, "d"),
        ] {
            add_worktree(&app, path, branch);
        }
        fs::remove_dir_all(&vanished).unwrap();
        for worktree in [&nested, &t3] {
            fs::write(worktree.join("package.json"), "{}").unwrap();
            fs::create_dir(worktree.join("node_modules")).unwrap();
        }

        let items = discover(&platform, &[]);

        let mut worktrees: Vec<(&Path, &str, Option<&str>, Option<&str>)> = items
            .iter()
            .filter(|item| item.section == Section::Worktrees)
            .map(|item| {
                let group = item.group.as_deref();
                (
                    item.path.as_path(),
                    item.kind.as_str(),
                    group,
                    fact(item, "Created by"),
                )
            })
            .collect();
        worktrees.sort();
        let group = Some(app.to_str().unwrap());
        let node_modules = nested.join("node_modules");
        let t3_node_modules = t3.join("node_modules");
        let mut expected = [
            (t3.as_path(), "git-worktree", group, Some("T3 Code")),
            (t3_node_modules.as_path(), "node-modules", group, None),
            (nested.as_path(), "git-worktree", group, Some("Claude Code")),
            (node_modules.as_path(), "node-modules", group, None),
            (
                vanished.as_path(),
                "prunable-worktree",
                group,
                Some("By hand"),
            ),
            (outside.as_path(), "git-worktree", group, Some("By hand")),
        ];
        expected.sort();
        assert_eq!(worktrees, expected);
        for worktree in [&nested, &t3] {
            let item = items.iter().find(|item| item.path == *worktree).unwrap();
            assert_eq!(fact(item, "Project types"), Some("Node"));
        }
        let discovery = Discovery::parse(CATALOG).unwrap();
        let junk = items
            .iter()
            .find(|item| item.path == t3_node_modules)
            .unwrap();
        assert!(discovery.confirm(&platform, junk));
        let nested_item = items.iter().find(|item| item.path == nested).unwrap();
        assert_eq!(fact(nested_item, "Branch"), Some("a"));
    }

    #[test]
    fn a_prunable_worktree_whose_folder_is_still_there_or_on_a_missing_disk_is_high_risk() {
        let platform = FakePlatform::with_git();
        let app = repo(&platform, "code/app");
        let (gone, kept, external) = ["gone", "kept", "external"]
            .map(|name| platform.root.join("code").join(name))
            .into();
        for (path, branch) in [(&gone, "gone"), (&kept, "kept"), (&external, "external")] {
            add_worktree(&app, path, branch);
        }
        fs::remove_dir_all(&gone).unwrap();
        fs::remove_file(kept.join(".git")).unwrap();
        fs::remove_dir_all(&external).unwrap();
        let on_disk = Path::new("/Volumes/reclaim-test-missing-disk/external");
        fs::write(
            app.join(".git/worktrees/external/gitdir"),
            format!("{}\n", on_disk.join(".git").display()),
        )
        .unwrap();
        let sealed = platform.root.join("code/sealed");
        let unread = sealed.join("unread");
        add_worktree(&app, &unread, "unread");
        let replaced = platform.root.join("code/replaced");
        let under_file = replaced.join("wt");
        add_worktree(&app, &under_file, "under-file");
        fs::remove_dir_all(&replaced).unwrap();
        fs::write(&replaced, "").unwrap();
        let looped = platform.root.join("code/looped");
        let in_loop = looped.join("wt");
        add_worktree(&app, &in_loop, "in-loop");
        fs::remove_dir_all(&looped).unwrap();
        symlink(&looped, &looped).unwrap();
        fs::set_permissions(&sealed, fs::Permissions::from_mode(0o000)).unwrap();

        let items = discover(&platform, &[]);
        fs::set_permissions(&sealed, fs::Permissions::from_mode(0o755)).unwrap();

        let prunable = |path: &Path| {
            let item = items.iter().find(|item| item.path == path).unwrap();
            assert_eq!(item.kind, "prunable-worktree");
            (item.risk, fact(item, "Folder").unwrap().to_owned())
        };
        assert_eq!(
            prunable(&gone),
            (
                crate::Risk::Low,
                "Gone, only the repo's record of it is left".to_owned()
            )
        );
        assert_eq!(
            prunable(&kept),
            (
                crate::Risk::High,
                "Still there, but without the .git file that links it to the repo".to_owned()
            )
        );
        assert_eq!(
            prunable(on_disk),
            (
                crate::Risk::High,
                "On a disk that is not connected".to_owned()
            )
        );
        assert_eq!(
            prunable(&unread),
            (
                crate::Risk::High,
                "Blocked by its permissions or by macOS privacy settings".to_owned()
            )
        );
        assert_eq!(prunable(&under_file), prunable(&gone));
        assert_eq!(
            prunable(&in_loop),
            (crate::Risk::High, "Cannot be reached".to_owned())
        );
    }

    #[test]
    fn lists_a_worktree_moved_by_hand_once_where_it_is_now() {
        let platform = FakePlatform::with_git();
        let app = repo(&platform, "code/app");
        let before = platform.root.join("code/feature");
        let after = platform.root.join("code/moved");
        add_worktree(&app, &before, "feature");
        fs::rename(&before, &after).unwrap();
        let relative_before = platform.root.join("code/relative");
        let relative_after = platform.root.join("code/relative-moved");
        git(
            &app,
            &[
                "-c",
                "worktree.useRelativePaths=true",
                "worktree",
                "add",
                "--quiet",
                "-b",
                "relative",
                relative_before.to_str().unwrap(),
            ],
        );
        fs::rename(&relative_before, &relative_after).unwrap();

        let items = discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [
                ("git-repo", app.as_path()),
                ("git-worktree", after.as_path()),
                ("git-worktree", relative_after.as_path())
            ]
        );
    }

    #[test]
    fn a_worktree_whose_repo_is_gone_is_an_orphan_and_a_submodule_is_part_of_its_repo() {
        let platform = FakePlatform::with_git();
        let gone = repo(&platform, "code/gone");
        let orphan = platform.root.join("code/orphan");
        add_worktree(&gone, &orphan, "work");
        fs::remove_dir_all(&gone).unwrap();
        let app = mkdir(&platform, "code/app/.git")
            .parent()
            .unwrap()
            .to_owned();
        mkdir(&platform, "code/app/.git/modules/lib");
        fs::create_dir(app.join("lib")).unwrap();
        fs::write(app.join("lib/.git"), "gitdir: ../.git/modules/lib\n").unwrap();
        fs::write(app.join("lib/package.json"), "{}").unwrap();

        let items = discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [
                ("git-repo", app.as_path()),
                ("orphan-worktree", orphan.as_path())
            ]
        );
        assert_eq!(fact(&items[0], "Project types"), Some("Node"));
        assert_eq!(items[1].risk, crate::Risk::High);
        assert_eq!(
            fact(&items[1], "Repo"),
            Some(format!("{}, which is gone", gone.display()).as_str())
        );
    }

    #[test]
    fn a_folder_whose_git_folder_is_kept_elsewhere_is_a_repo() {
        let platform = FakePlatform::with_git();
        let app = mkdir(&platform, "code/app");
        let git_dir = mkdir(&platform, "modules").join("app.git");
        git(
            &app,
            &[
                "init",
                "--quiet",
                "--initial-branch=main",
                "--separate-git-dir",
                git_dir.to_str().unwrap(),
            ],
        );
        fs::write(app.join("package.json"), "{}").unwrap();

        let items = discover(&platform, &[]);

        assert_eq!(kinds_and_paths(&items), [("git-repo", app.as_path())]);
        assert_eq!(fact(&items[0], "Branch"), Some("main"));
        assert_eq!(fact(&items[0], "Project types"), Some("Node"));
    }

    #[test]
    fn repos_get_git_facts_that_are_unknown_without_git() {
        let platform = FakePlatform::new();
        mkdir(&platform, "app/.git");
        touch(&platform, "app/package.json");
        touch(&platform, "plain/package.json");

        let items = discover(&platform, &[]);

        let labels = |item: &Item| -> Vec<String> {
            item.facts.iter().map(|fact| fact.label.clone()).collect()
        };
        assert_eq!(
            labels(&items[0]),
            ["Last commit", "Remote", "Branch", "Project types"]
        );
        assert_eq!(fact(&items[0], "Remote"), Some("Unknown"));
        assert_eq!(labels(&items[1]), ["Project types"]);
    }

    #[test]
    fn lists_nothing_from_skipped_listed_linked_or_tool_folders() {
        let platform = FakePlatform::new();
        for skipped in [
            "app/node_modules/dep",
            "Library/Developer/tool",
            "Tool.app/Contents/Resources",
            "caches/listed/project",
            ".vscode/extensions/plugin",
        ] {
            mkdir(&platform, &format!("{skipped}/.git"));
            touch(&platform, &format!("{skipped}/package.json"));
        }
        touch(&platform, "app/.git/modules/sub/package.json");
        let elsewhere = TempDir::new().unwrap();
        fs::create_dir(elsewhere.path().join(".git")).unwrap();
        symlink(elsewhere.path(), platform.root.join("linked")).unwrap();
        mkdir(&platform, "app/.git");

        let items = discover(&platform, &[platform.cache.join("listed")]);

        assert_eq!(
            kinds_and_paths(&items),
            [("git-repo", platform.root.join("app").as_path())]
        );
        assert_eq!(fact(&items[0], "Project types"), None);
    }

    #[test]
    fn the_builtin_catalog_skips_the_clones_inside_dependency_folders() {
        let platform = FakePlatform::new();
        for dependency in [
            "node_modules/dep",
            ".venv/src/dep",
            "venv/src/dep",
            "bower_components/dep",
            "vendor/dep",
            "Pods/Dep",
            ".build/checkouts/dep",
            ".terraform/modules/vpc",
            "target/package/dep",
        ] {
            mkdir(&platform, &format!("app/{dependency}/.git"));
        }
        mkdir(&platform, "app/.git");

        let items = Discovery::builtin().discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [("git-repo", platform.root.join("app").as_path())]
        );
    }

    #[test]
    fn a_search_waiting_on_git_leaves_measuring_its_threads() {
        let platform = FakePlatform::new();
        platform.install_tool("git", "/bin/sleep 1");
        for repo in 0..rayon::current_num_threads() {
            mkdir(&platform, &format!("repo-{repo}/.git"));
        }
        let folder = TempDir::new().unwrap();
        fs::write(folder.path().join("file"), "data").unwrap();

        let measurement = thread::scope(|scope| {
            scope.spawn(|| discover(&platform, &[]));
            thread::sleep(Duration::from_millis(300));
            measure_whole(folder.path())
        });

        assert_eq!((measurement.files, measurement.unreadable), (1, 0));
    }

    #[test]
    fn a_project_whose_git_folder_is_a_link_gets_no_git_facts() {
        let platform = FakePlatform::new();
        let elsewhere = TempDir::new().unwrap();
        fs::create_dir(elsewhere.path().join("app.git")).unwrap();
        touch(&platform, "app/package.json");
        symlink(
            elsewhere.path().join("app.git"),
            platform.root.join("app/.git"),
        )
        .unwrap();

        let items = discover(&platform, &[]);

        assert_eq!(
            kinds_and_paths(&items),
            [("project", platform.root.join("app").as_path())]
        );
        assert_eq!(fact(&items[0], "Last commit"), None);
    }

    #[test]
    fn the_home_folder_itself_is_never_an_item() {
        let platform = FakePlatform::new();
        mkdir(&platform, ".git");
        touch(&platform, "package.json");

        assert!(discover(&platform, &[]).is_empty());
    }

    #[test]
    fn confirms_a_worktree_while_it_stays_one_and_a_gone_one_while_its_repo_lists_it() {
        let platform = FakePlatform::with_git();
        let discovery = Discovery::parse(CATALOG).unwrap();
        let app = repo(&platform, "code/app");
        let worktree = platform.root.join("code/feature");
        let vanished = platform.root.join("code/vanished");
        add_worktree(&app, &worktree, "feature");
        add_worktree(&app, &vanished, "vanished");
        fs::remove_dir_all(&vanished).unwrap();
        let items = discovery.discover(&platform, &[]);
        let find = |kind: &str, path: &Path| {
            let id = ItemId::new(kind, path);
            items.iter().find(|item| item.id == id).unwrap()
        };

        assert!(discovery.confirm(&platform, find("git-worktree", &worktree)));
        assert!(discovery.confirm(&platform, find("prunable-worktree", &vanished)));

        fs::remove_dir_all(app.join(".git/worktrees/feature")).unwrap();
        git(&app, &["worktree", "prune"]);
        assert!(!discovery.confirm(&platform, find("git-worktree", &worktree)));
        assert!(!discovery.confirm(&platform, find("prunable-worktree", &vanished)));
    }

    #[test]
    fn confirms_an_item_only_while_its_folder_is_still_what_was_found() {
        let platform = FakePlatform::new();
        let discovery = Discovery::parse(CATALOG).unwrap();
        let git = mkdir(&platform, "app/.git");
        let marker = touch(&platform, "plain/package.json");
        mkdir(&platform, "plain/node_modules");
        let items = discovery.discover(&platform, &[]);
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|item| discovery.confirm(&platform, item)));

        fs::remove_dir(git).unwrap();
        fs::remove_file(&marker).unwrap();
        mkdir(&platform, "plain/.git");

        assert!(items.iter().all(|item| !discovery.confirm(&platform, item)));
    }
}
