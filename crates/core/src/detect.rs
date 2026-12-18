use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use serde::Deserialize;

use crate::worktree;
use crate::{ActionKind, Fact, FactValue, Item, ItemId, Risk, Section};

/// Recognizes what a folder is from what it holds, while the search of the
/// home folder passes through it. It looks at names and reads at most a
/// `.git` file, so it is cheap.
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
    /// as `~/.vscode`, where tools keep their own files and clones, and not
    /// inside a worktree a tool keeps there.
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
    ///
    /// The search never enters an entry that is an item, such as
    /// `node_modules`: the scan measures it, and nothing in it is the user's.
    Item(Box<Item>),
    /// The folder holds a project of this kind, such as `Node`. The kind
    /// becomes a fact of the item the folder belongs to. A folder that
    /// belongs to no item becomes a project item of its own.
    ProjectKind(String),
}

/// A folder with a `.git` folder is a repo, unless a tool keeps it in its
/// own folder, and so is one whose `.git` file points to its git folder kept
/// elsewhere. One with a `.git` file that points into a repo's
/// `.git/worktrees` is a worktree, wherever it is. Any other `.git` file,
/// such as a submodule's, makes the folder part of the repo around it.
pub struct GitRepos;

impl Detector for GitRepos {
    fn id(&self) -> &'static str {
        "git-repos"
    }

    fn detect(&self, dir: &DirView) -> Vec<Detection> {
        match dir.entry(".git") {
            Some(EntryKind::Folder) if dir.in_tool_folder => Vec::new(),
            Some(EntryKind::Folder) => vec![Detection::Item(Box::new(folder_item(
                "git-repo",
                dir.path,
                Vec::new(),
            )))],
            Some(EntryKind::File) => match worktree::detect(dir.path) {
                Some(worktree) => vec![Detection::Item(Box::new(worktree))],
                None if !dir.in_tool_folder && worktree::has_separate_git_dir(dir.path) => {
                    vec![Detection::Item(Box::new(folder_item(
                        "git-repo",
                        dir.path,
                        Vec::new(),
                    )))]
                }
                None => Vec::new(),
            },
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
    pub(crate) kind: String,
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

/// Recognizes folders that builds and installs make and can make again, such
/// as `node_modules`, but only next to the file that gives their project
/// away, such as `package.json`. Each one becomes a deletable item.
pub struct BuildJunk {
    entries: Vec<JunkEntry>,
}

/// One `[[junk]]` of `catalog/projects.toml`, which documents each field.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct JunkEntry {
    kind: String,
    names: Vec<NamePattern>,
    next_to: Vec<NamePattern>,
    regenerates: String,
    risk: Risk,
    note: Option<String>,
}

impl BuildJunk {
    pub(crate) fn new(entries: Vec<JunkEntry>) -> Self {
        Self { entries }
    }
}

impl Detector for BuildJunk {
    fn id(&self) -> &'static str {
        "build-junk"
    }

    fn detect(&self, dir: &DirView) -> Vec<Detection> {
        if dir.in_tool_folder {
            return Vec::new();
        }
        let mut found: Vec<Item> = Vec::new();
        for junk in &self.entries {
            if matching(dir, &junk.next_to, EntryKind::File)
                .next()
                .is_none()
            {
                continue;
            }
            for folder in matching(dir, &junk.names, EntryKind::Folder) {
                if found
                    .iter()
                    .all(|item| item.path != dir.path.join(&folder.name))
                {
                    found.push(junk.item(dir.path, &folder.name));
                }
            }
        }
        found
            .into_iter()
            .map(|item| Detection::Item(Box::new(item)))
            .collect()
    }
}

impl JunkEntry {
    pub(crate) fn names(&self) -> &[NamePattern] {
        &self.names
    }

    /// What it names, if a tool brings it all back. Junk that may hold
    /// something made by hand, such as a Python venv, is left out.
    pub(crate) fn regenerated(&self) -> Option<Regenerated> {
        (self.risk == Risk::Low).then(|| Regenerated {
            names: self.names.clone(),
            next_to: self.next_to.clone(),
        })
    }

    fn item(&self, project: &Path, folder: &OsStr) -> Item {
        let fact = |label: &str, value: &str| Fact {
            label: label.to_owned(),
            value: FactValue::Text(value.to_owned()),
        };
        let mut facts: Vec<Fact> = self.note.iter().map(|note| fact("Note", note)).collect();
        facts.push(fact("Regenerates", &self.regenerates));
        let path = project.join(folder);
        Item {
            id: ItemId::new(&self.kind, &path),
            kind: self.kind.clone(),
            name: format!(
                "{}/{}",
                project.file_name().unwrap_or_default().to_string_lossy(),
                folder.to_string_lossy()
            ),
            path,
            section: Section::Projects,
            risk: self.risk,
            facts,
            actions: vec![ActionKind::Reveal, ActionKind::Delete],
            parent: None,
            last_change: None,
            group: None,
            verdict: None,
            size: None,
            icon: None,
        }
    }
}

/// The entries of `dir` of this kind whose names match one of `patterns`.
fn matching<'a>(
    dir: &'a DirView,
    patterns: &'a [NamePattern],
    kind: EntryKind,
) -> impl Iterator<Item = &'a Entry> {
    dir.entries.iter().filter(move |entry| {
        entry.kind == kind && patterns.iter().any(|name| name.matches(&entry.name))
    })
}

/// What tools make again, such as `node_modules` next to `package.json`.
#[derive(Debug, Clone)]
pub(crate) struct Regenerated {
    names: Vec<NamePattern>,
    /// Files one of which must sit next to it. Empty to match anywhere.
    next_to: Vec<NamePattern>,
}

impl Regenerated {
    /// Matches these names anywhere.
    pub(crate) fn anywhere(names: &[NamePattern]) -> Self {
        Self {
            names: names.to_vec(),
            next_to: Vec::new(),
        }
    }

    /// Whether `path` itself, and not a folder that holds it, is what tools
    /// make again.
    pub(crate) fn holds(&self, path: &Path) -> bool {
        let Some(name) = path.file_name() else {
            return false;
        };
        self.names.iter().any(|pattern| pattern.matches(name))
            && (self.next_to.is_empty()
                || path.parent().is_some_and(|dir| {
                    fs::read_dir(dir)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .any(|entry| {
                            entry.file_type().is_ok_and(|kind| kind.is_file())
                                && self
                                    .next_to
                                    .iter()
                                    .any(|pattern| pattern.matches(&entry.file_name()))
                        })
                }))
    }
}

/// A folder or file name from the catalog. Each `*` matches any run of
/// characters, so `*.csproj` matches `App.csproj` and `*.test.*` matches
/// `app.test.ts`.
#[derive(Debug, Clone, Deserialize)]
#[serde(transparent)]
pub(crate) struct NamePattern(String);

impl NamePattern {
    #[cfg(test)]
    pub(crate) fn new(name: &str) -> Self {
        Self(name.to_owned())
    }

    pub(crate) fn matches(&self, name: &OsStr) -> bool {
        glob(self.0.as_bytes(), name.as_bytes())
    }
}

/// Whether `name` matches `pattern`, where each `*` stands for any run of
/// bytes, so `*.test.*` matches `app.test.ts`.
fn glob(pattern: &[u8], name: &[u8]) -> bool {
    let mut parts = pattern.split(|&byte| byte == b'*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let middle: Vec<&[u8]> = parts.collect();
    let Some((last, middle)) = middle.split_last() else {
        // No `*`: the whole name.
        return rest.is_empty();
    };
    for part in middle.iter().filter(|part| !part.is_empty()) {
        match rest.windows(part.len()).position(|window| window == *part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// A folder of the user's work, listed in Projects. Reclaim shows it, and
/// deletes it whole only when the user asks for that one folder.
pub(crate) fn folder_item(kind: &str, path: &Path, facts: Vec<Fact>) -> Item {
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
        actions: vec![ActionKind::Reveal, ActionKind::DeleteProject],
        parent: None,
        last_change: None,
        group: None,
        verdict: None,
        size: None,
        icon: None,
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

    fn junk() -> BuildJunk {
        let entry = |kind: &str, names: &[&str], next_to: &[&str], note: Option<&str>| JunkEntry {
            kind: kind.to_owned(),
            names: names.iter().map(|n| NamePattern(n.to_string())).collect(),
            next_to: next_to.iter().map(|n| NamePattern(n.to_string())).collect(),
            regenerates: "Yes".to_owned(),
            risk: Risk::Low,
            note: note.map(str::to_owned),
        };
        BuildJunk::new(vec![
            entry("node-modules", &["node_modules"], &["package.json"], None),
            entry(
                "dotnet-build",
                &["bin", "obj"],
                &["*.csproj"],
                Some("Clones"),
            ),
            entry("cargo-target", &["target"], &["Cargo.toml"], None),
            entry("maven-target", &["target"], &["pom.xml"], None),
        ])
    }

    fn names_and_kinds(found: &[Detection]) -> Vec<(String, &str)> {
        found
            .iter()
            .map(|detection| match detection {
                Detection::Item(item) => (item.name.clone(), item.kind.as_str()),
                other => panic!("expected items, got {other:?}"),
            })
            .collect()
    }

    #[test]
    fn junk_folders_are_deletable_items_only_next_to_their_project_file() {
        let found = detect(
            &junk(),
            &[
                ("package.json", EntryKind::File),
                ("node_modules", EntryKind::Folder),
                ("App.csproj", EntryKind::File),
                ("bin", EntryKind::Folder),
                ("obj", EntryKind::Folder),
                ("target", EntryKind::Folder),
            ],
        );

        assert_eq!(
            names_and_kinds(&found),
            [
                ("app/node_modules".to_owned(), "node-modules"),
                ("app/bin".to_owned(), "dotnet-build"),
                ("app/obj".to_owned(), "dotnet-build"),
            ]
        );
        let Detection::Item(bin) = &found[1] else {
            unreachable!()
        };
        assert_eq!(bin.path, PathBuf::from("/home/me/app/bin"));
        assert_eq!(bin.actions, [ActionKind::Reveal, ActionKind::Delete]);
        assert_eq!(
            bin.facts
                .iter()
                .map(|f| f.label.as_str())
                .collect::<Vec<_>>(),
            ["Note", "Regenerates"]
        );
    }

    #[test]
    fn junk_needs_a_real_folder_beside_a_real_file() {
        assert!(
            detect(
                &junk(),
                &[
                    ("package.json", EntryKind::Folder),
                    ("node_modules", EntryKind::Folder),
                    ("Cargo.toml", EntryKind::File),
                    ("target", EntryKind::Link),
                    ("build", EntryKind::Folder),
                ],
            )
            .is_empty()
        );
        let names = [
            ("package.json", EntryKind::File),
            ("node_modules", EntryKind::Folder),
        ];
        assert!(detect_in_tool_folder(&junk(), &names).is_empty());
    }

    #[test]
    fn a_folder_two_entries_name_is_one_item_of_the_first() {
        let found = detect(
            &junk(),
            &[
                ("Cargo.toml", EntryKind::File),
                ("pom.xml", EntryKind::File),
                ("target", EntryKind::Folder),
            ],
        );

        assert_eq!(
            names_and_kinds(&found),
            [("app/target".to_owned(), "cargo-target")]
        );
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
        assert_eq!(
            item.actions,
            [ActionKind::Reveal, ActionKind::DeleteProject]
        );
    }

    #[test]
    fn a_git_link_or_a_git_file_that_cannot_be_read_is_nothing() {
        assert!(detect(&GitRepos, &[(".git", EntryKind::Link)]).is_empty());
        assert!(detect(&GitRepos, &[(".git", EntryKind::File)]).is_empty());
        assert!(detect(&GitRepos, &[("git", EntryKind::Folder)]).is_empty());
    }

    #[test]
    fn a_pattern_with_a_trailing_star_matches_any_end() {
        let pattern = NamePattern(".watchman-cookie-*".to_owned());

        assert!(pattern.matches(OsStr::new(".watchman-cookie-mac-123")));
        assert!(!pattern.matches(OsStr::new("watchman-cookie-mac")));
    }

    #[test]
    fn a_star_anywhere_in_a_pattern_matches_any_run_of_characters() {
        let matches =
            |pattern: &str, name: &str| NamePattern::new(pattern).matches(OsStr::new(name));

        assert!(matches("*.csproj", "App.csproj"));
        assert!(!matches("*.csproj", "App.csproj.user"));
        assert!(matches("*.test.*", "app.test.ts"));
        assert!(!matches("*.test.*", "app.ts"));
        assert!(matches("test_*.py", "test_app.py"));
        assert!(!matches("test_*.py", "app_test.py"));
        assert!(matches("a*b*a", "aba"));
        assert!(!matches("a*a", "a"));
        assert!(matches("**", ""));
        assert!(matches("package.json", "package.json"));
        assert!(!matches("package.json", "package.json5"));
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
    }
}
