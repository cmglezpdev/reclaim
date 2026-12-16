use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use serde::Deserialize;

use crate::{ActionKind, Item, ItemId, Risk, Section};

/// Recognizes what a folder is from what it holds, while the search of the
/// home folder passes through it. It only looks at names, so it is cheap.
pub trait Detector: Send + Sync {
    /// Short name of the detector, such as `git-repos`.
    fn id(&self) -> &'static str;
    fn detect(&self, dir: &DirView) -> Vec<Detection>;
}

/// One folder as the search sees it: its path and the names and types of
/// what it holds. Nothing in it has been opened or measured.
#[derive(Debug, Clone, Copy)]
pub struct DirView<'a> {
    pub path: &'a Path,
    pub entries: &'a [Entry],
    /// Whether the folder is inside a hidden folder of the home folder, such
    /// as `~/.vscode`, where tools keep their own files and clones.
    pub in_tool_folder: bool,
}

impl DirView<'_> {
    /// The type of the entry with this name, if the folder holds one.
    pub fn entry(&self, name: &str) -> Option<EntryKind> {
        self.entries
            .iter()
            .find(|entry| entry.name == name)
            .map(|entry| entry.kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: OsString,
    pub kind: EntryKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    /// A symlink, which the search never follows.
    Link,
}

/// What a detector recognized in a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detection {
    /// The folder, or an entry in it, is an item of its own, such as a repo.
    /// What the search finds below an item's folder belongs to that item.
    Item(Item),
    /// The folder holds a project of this kind, such as `Node`. The kind
    /// becomes a fact of the item the folder belongs to. A folder that
    /// belongs to no item becomes a project item of its own.
    ProjectKind(String),
    /// The folder is a git checkout whose history lives in another repo, such
    /// as a worktree or a submodule. Reclaim does not list it yet, and the
    /// project kinds inside it belong to it.
    LinkedCheckout,
}

/// A folder with a `.git` folder is a repo, unless a tool keeps it in its
/// own folder. One with a `.git` file is a checkout of another repo.
pub struct GitRepos;

impl Detector for GitRepos {
    fn id(&self) -> &'static str {
        "git-repos"
    }

    fn detect(&self, dir: &DirView) -> Vec<Detection> {
        match dir.entry(".git") {
            Some(EntryKind::Folder) if dir.in_tool_folder => Vec::new(),
            Some(EntryKind::Folder) => vec![Detection::Item(folder_item(
                "git-repo",
                dir.path,
                Vec::new(),
            ))],
            Some(EntryKind::File) => vec![Detection::LinkedCheckout],
            Some(EntryKind::Link) | None => Vec::new(),
        }
    }
}

/// Recognizes project kinds by their marker files, such as `package.json`,
/// outside the folders where tools keep their own files.
pub struct ProjectMarkers {
    markers: Vec<Marker>,
}

/// One `[[marker]]` of `catalog/projects.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Marker {
    kind: String,
    names: Vec<NamePattern>,
}

impl ProjectMarkers {
    pub(crate) fn new(markers: Vec<Marker>) -> Self {
        Self { markers }
    }
}

impl Detector for ProjectMarkers {
    fn id(&self) -> &'static str {
        "project-markers"
    }

    fn detect(&self, dir: &DirView) -> Vec<Detection> {
        if dir.in_tool_folder {
            return Vec::new();
        }
        self.markers
            .iter()
            .filter(|marker| {
                dir.entries.iter().any(|entry| {
                    entry.kind != EntryKind::Link
                        && marker.names.iter().any(|name| name.matches(&entry.name))
                })
            })
            .map(|marker| Detection::ProjectKind(marker.kind.clone()))
            .collect()
    }
}

/// A folder or file name from the catalog. A leading `*` matches any start,
/// so `*.csproj` matches `App.csproj`.
#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub(crate) struct NamePattern(String);

impl NamePattern {
    pub(crate) fn matches(&self, name: &OsStr) -> bool {
        match self.0.strip_prefix('*') {
            Some(end) => name.as_bytes().ends_with(end.as_bytes()),
            None => name == self.0.as_str(),
        }
    }
}

/// A folder of the user's work, listed in Projects. Reclaim only shows it.
pub(crate) fn folder_item(kind: &str, path: &Path, facts: Vec<crate::Fact>) -> Item {
    Item {
        id: ItemId::new(kind, path),
        kind: kind.to_owned(),
        name: path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
        path: path.to_owned(),
        section: Section::Projects,
        risk: Risk::High,
        facts,
        actions: vec![ActionKind::Reveal],
        parent: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn entries(names: &[(&str, EntryKind)]) -> Vec<Entry> {
        names
            .iter()
            .map(|(name, kind)| Entry {
                name: name.into(),
                kind: *kind,
            })
            .collect()
    }

    fn detect(detector: &dyn Detector, names: &[(&str, EntryKind)]) -> Vec<Detection> {
        let path = PathBuf::from("/home/me/app");
        detector.detect(&DirView {
            path: &path,
            entries: &entries(names),
            in_tool_folder: false,
        })
    }

    fn detect_in_tool_folder(
        detector: &dyn Detector,
        names: &[(&str, EntryKind)],
    ) -> Vec<Detection> {
        let path = PathBuf::from("/home/me/.tool/plugins/app");
        detector.detect(&DirView {
            path: &path,
            entries: &entries(names),
            in_tool_folder: true,
        })
    }

    fn markers() -> ProjectMarkers {
        let marker = |kind: &str, names: &[&str]| Marker {
            kind: kind.to_owned(),
            names: names.iter().map(|n| NamePattern(n.to_string())).collect(),
        };
        ProjectMarkers::new(vec![
            marker("Node", &["package.json"]),
            marker(".NET", &["*.sln", "*.csproj"]),
        ])
    }

    #[test]
    fn a_git_folder_makes_a_repo_item_named_after_its_folder() {
        let found = detect(&GitRepos, &[(".git", EntryKind::Folder)]);

        let [Detection::Item(item)] = found.as_slice() else {
            panic!("expected one item, got {found:?}");
        };
        assert_eq!(
            (item.kind.as_str(), item.name.as_str(), item.section),
            ("git-repo", "app", Section::Projects)
        );
        assert_eq!(item.actions, [ActionKind::Reveal]);
    }

    #[test]
    fn a_git_file_is_a_linked_checkout_and_a_git_link_is_nothing() {
        assert_eq!(
            detect(&GitRepos, &[(".git", EntryKind::File)]),
            [Detection::LinkedCheckout]
        );
        assert!(detect(&GitRepos, &[(".git", EntryKind::Link)]).is_empty());
        assert!(detect(&GitRepos, &[("git", EntryKind::Folder)]).is_empty());
    }

    #[test]
    fn markers_name_each_project_kind_once() {
        let found = detect(
            &markers(),
            &[
                ("package.json", EntryKind::File),
                ("App.csproj", EntryKind::File),
                ("App.sln", EntryKind::File),
            ],
        );

        assert_eq!(
            found,
            [
                Detection::ProjectKind("Node".to_owned()),
                Detection::ProjectKind(".NET".to_owned()),
            ]
        );
    }

    #[test]
    fn a_marker_must_match_the_whole_name_and_not_be_a_link() {
        let found = detect(
            &markers(),
            &[
                ("package.json.bak", EntryKind::File),
                ("csproj", EntryKind::File),
                ("package.json", EntryKind::Link),
            ],
        );

        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn repos_and_projects_that_tools_keep_in_their_folders_are_not_listed() {
        let names = [
            (".git", EntryKind::Folder),
            ("package.json", EntryKind::File),
        ];

        assert!(detect_in_tool_folder(&GitRepos, &names).is_empty());
        assert!(detect_in_tool_folder(&markers(), &names).is_empty());
        assert_eq!(
            detect_in_tool_folder(&GitRepos, &[(".git", EntryKind::File)]),
            [Detection::LinkedCheckout]
        );
    }
}
