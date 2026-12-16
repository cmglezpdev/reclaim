use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rayon::prelude::*;
use serde::Deserialize;

use crate::catalog::expand;
use crate::detect::{
    Detection, Detector, DirView, Entry, EntryKind, GitRepos, Marker, NamePattern, ProjectMarkers,
    folder_item,
};
use crate::git::{self, Git};
use crate::{Fact, FactValue, Item, Platform};

/// The catalog of project markers and skipped folders that ships inside the binary.
const BUILTIN: &str = include_str!("../catalog/projects.toml");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    marker: Vec<Marker>,
    skip: Skip,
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

/// Finds the user's repos and projects wherever they keep them, by searching
/// the home folder once and showing each folder to every detector.
#[derive(Default)]
pub struct Discovery {
    detectors: Vec<Box<dyn Detector>>,
    skip: Skip,
}

/// A folder in which at least one detector recognized something.
struct Found {
    path: PathBuf,
    detections: Vec<Detection>,
}

/// What every folder of one search shares.
struct Search<'a> {
    detectors: &'a [Box<dyn Detector>],
    skip_names: &'a [NamePattern],
    skip_paths: HashSet<PathBuf>,
    home: &'a Path,
    device: u64,
    found: Mutex<Vec<Found>>,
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
        Ok(Self {
            detectors: vec![
                Box::new(GitRepos),
                Box::new(ProjectMarkers::new(file.marker)),
            ],
            skip: file.skip,
        })
    }

    /// Every repo and project under the home folder, with its facts.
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
            rayon::scope(|scope| search.visit(scope, home.to_owned()));
            let found = search.found.into_inner().expect("no folder panics");

            let mut items = resolve(found);
            let git = Git::find(platform);
            items.par_iter_mut().for_each(|item| {
                if item.kind == "git-repo" {
                    let mut facts = git::facts(git.as_ref(), &item.path);
                    facts.append(&mut item.facts);
                    item.facts = facts;
                }
            });
            items
        })
    }

    /// Whether the item's folder is still what the last search found there.
    ///
    /// Its facts are as of that search.
    pub(crate) fn confirm(&self, platform: &dyn Platform, item: &Item) -> bool {
        let is_folder = fs::symlink_metadata(&item.path).is_ok_and(|metadata| metadata.is_dir());
        let Some(entries) = is_folder.then(|| read_entries(&item.path)).flatten() else {
            return false;
        };
        let detections = detect(
            &self.detectors,
            &DirView {
                path: &item.path,
                entries: &entries,
                in_tool_folder: in_tool_folder(platform.home_dir(), &item.path),
            },
        );
        let found = Found {
            path: item.path.clone(),
            detections,
        };
        resolve(vec![found]).iter().any(|again| again.id == item.id)
    }
}

impl<'a> Search<'a> {
    /// Shows `dir` to every detector and searches its subfolders in parallel.
    fn visit<'s>(&'s self, scope: &rayon::Scope<'s>, dir: PathBuf) {
        let Some(entries) = read_entries(&dir) else {
            return;
        };
        if dir != self.home {
            let detections = detect(
                self.detectors,
                &DirView {
                    path: &dir,
                    entries: &entries,
                    in_tool_folder: in_tool_folder(self.home, &dir),
                },
            );
            if !detections.is_empty() {
                self.found.lock().expect("no folder panics").push(Found {
                    path: dir.clone(),
                    detections,
                });
            }
        }
        for entry in entries {
            if entry.kind != EntryKind::Folder
                || self.skip_names.iter().any(|name| name.matches(&entry.name))
            {
                continue;
            }
            let path = dir.join(&entry.name);
            let same_disk =
                fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.dev() == self.device);
            if same_disk && !self.skip_paths.contains(&path) {
                scope.spawn(move |scope| self.visit(scope, path));
            }
        }
    }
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

/// Turns what the search found into items.
///
/// An item owns the folders below its own: the project kinds found there
/// become its facts. Project kinds that no item owns make a project item at
/// the outermost folder that has them.
fn resolve(mut found: Vec<Found>) -> Vec<Item> {
    found.sort_by(|a, b| a.path.cmp(&b.path));
    let mut items: Vec<(Item, Vec<String>)> = Vec::new();
    // The folders that own what is found below them, outermost first,
    // each with the index of its item, if it has one.
    let mut owners: Vec<(PathBuf, Option<usize>)> = Vec::new();
    for folder in found {
        while owners
            .last()
            .is_some_and(|(owner, _)| !folder.path.starts_with(owner))
        {
            owners.pop();
        }
        let mut kinds = Vec::new();
        for detection in folder.detections {
            match detection {
                Detection::Item(item) => {
                    if item.path == folder.path {
                        owners.push((folder.path.clone(), Some(items.len())));
                    }
                    items.push((item, Vec::new()));
                }
                Detection::LinkedCheckout => owners.push((folder.path.clone(), None)),
                Detection::ProjectKind(kind) => kinds.push(kind),
            }
        }
        if kinds.is_empty() {
            continue;
        }
        match owners.last() {
            Some((_, Some(owner))) => items[*owner].1.append(&mut kinds),
            Some((_, None)) => {}
            None => {
                owners.push((folder.path.clone(), Some(items.len())));
                items.push((folder_item("project", &folder.path, Vec::new()), kinds));
            }
        }
    }
    items
        .into_iter()
        .map(|(mut item, mut kinds)| {
            if !kinds.is_empty() {
                kinds.sort();
                kinds.dedup();
                item.facts.push(Fact {
                    label: "Project types".to_owned(),
                    value: FactValue::Text(kinds.join(", ")),
                });
            }
            item
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::thread;
    use std::time::Duration;

    use tempfile::TempDir;

    use super::*;
    use crate::Section;
    use crate::measure::measure_whole;
    use crate::platform::fake::FakePlatform;

    const CATALOG: &str = r#"
        [[marker]]
        kind = "Node"
        names = ["package.json"]

        [[marker]]
        kind = ".NET"
        names = ["*.csproj"]

        [skip]
        names = ["node_modules", ".git", "*.app"]
        paths.fake = ["~/Library"]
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
    fn the_builtin_catalog_is_valid() {
        let catalog: CatalogFile = toml::from_str(BUILTIN).unwrap();

        assert!(!catalog.marker.is_empty());
        assert!(catalog.skip.paths.contains_key("macos"));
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

    #[test]
    fn a_linked_checkout_is_not_listed_but_repos_inside_it_are() {
        let platform = FakePlatform::new();
        touch(&platform, "worktree/.git");
        touch(&platform, "worktree/package.json");
        let nested = mkdir(&platform, "worktree/libs/clone/.git")
            .parent()
            .unwrap()
            .to_owned();

        let items = discover(&platform, &[]);

        assert_eq!(kinds_and_paths(&items), [("git-repo", nested.as_path())]);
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
    fn confirms_an_item_only_while_its_folder_is_still_what_was_found() {
        let platform = FakePlatform::new();
        let discovery = Discovery::parse(CATALOG).unwrap();
        let git = mkdir(&platform, "app/.git");
        let marker = touch(&platform, "plain/package.json");
        let items = discovery.discover(&platform, &[]);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| discovery.confirm(&platform, item)));

        fs::remove_dir(git).unwrap();
        fs::remove_file(&marker).unwrap();
        mkdir(&platform, "plain/.git");

        assert!(items.iter().all(|item| !discovery.confirm(&platform, item)));
    }
}
