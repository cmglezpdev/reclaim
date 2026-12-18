use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::detect::NamePattern;
use crate::stack::{FRAMEWORKS, LANGUAGES, Stack};
use crate::{FactValue, Item};

/// What stands for a project, repo or worktree in the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum IconSource {
    /// An image inside its folder, as a path relative to it.
    Image { file: String },
    /// The logo of one of its frameworks or languages, by the name its
    /// facts give, such as `Next.js` or `Terraform`.
    Brand { name: String },
}

/// A choice as `icons.json` keeps it. Before brands, a choice was the
/// image's path alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Choice {
    Image(String),
    Source(IconSource),
}

impl Choice {
    pub(crate) fn source(&self) -> IconSource {
        match self {
            Self::Image(file) => IconSource::Image { file: file.clone() },
            Self::Source(source) => source.clone(),
        }
    }
}

/// The frameworks of an item, main one first, then its languages, most
/// files first: the brands that can stand for it.
pub(crate) fn brands(item: &Item) -> Vec<&str> {
    [FRAMEWORKS, LANGUAGES]
        .iter()
        .filter_map(|label| item.facts.iter().find(|fact| fact.label == *label))
        .filter_map(|fact| match &fact.value {
            FactValue::Text(names) => Some(names.split(", ")),
            FactValue::Bytes(_) => None,
        })
        .flatten()
        .collect()
}

/// The file in the platform's data folder that keeps the icon the user
/// picked for each folder.
const CHOICES_FILE: &str = "icons.json";

/// The largest file Reclaim shows as an icon.
const MAX_BYTES: u64 = 1024 * 1024;

/// How deep [`Catalog::candidates`] looks inside a folder.
const CANDIDATE_DEPTH: usize = 6;

/// How many images [`Catalog::candidates`] returns at most.
const MAX_CANDIDATES: usize = 300;

/// Whether items of this kind can have an icon: folders of projects, repos
/// and worktrees that exist.
pub(crate) fn has_icon(kind: &str) -> bool {
    matches!(
        kind,
        "git-repo" | "project" | "git-worktree" | "orphan-worktree"
    )
}

/// Where Reclaim looks for icons, from `catalog/stack.toml`.
#[derive(Debug, Default)]
pub(crate) struct Catalog {
    /// Files to try for each framework and language, such as `Next.js`.
    by_kind: HashMap<String, Vec<String>>,
    /// Files to try after those of the item's frameworks and languages.
    common: Vec<String>,
    /// Folders the user's own images are never in, such as `node_modules`.
    skip: Vec<NamePattern>,
}

impl Catalog {
    pub(crate) fn new(stack: &Stack, skip: Vec<NamePattern>) -> Self {
        let mut by_kind: HashMap<String, Vec<String>> = HashMap::new();
        for (name, icons) in stack.icons() {
            by_kind
                .entry(name.to_owned())
                .or_default()
                .extend(icons.iter().cloned());
        }
        Self {
            by_kind,
            common: stack.common_icons().to_vec(),
            skip,
        }
    }

    /// Every file the catalog names, to check them.
    #[cfg(test)]
    pub(crate) fn files(&self) -> impl Iterator<Item = &String> {
        self.by_kind.values().flatten().chain(&self.common)
    }

    /// The first file the catalog names for the item's frameworks, then its
    /// languages, then any project, that is an image Reclaim may show.
    pub(crate) fn detect(&self, item: &Item) -> Option<String> {
        brands(item)
            .into_iter()
            .filter_map(|kind| self.by_kind.get(kind))
            .flatten()
            .chain(&self.common)
            .flat_map(|pattern| self.expand(&item.path, pattern))
            .find(|file| Image::inside(&item.path, file).is_some())
    }

    /// The files inside `folder` that `pattern` names, such as
    /// `apps/*/public/favicon.svg`, where a `*` part stands for any folder
    /// there but those the catalog skips, by name.
    fn expand(&self, folder: &Path, pattern: &str) -> Vec<String> {
        let mut found = vec![String::new()];
        let mut parts = pattern.split('/').peekable();
        while let Some(part) = parts.next() {
            let last = parts.peek().is_none();
            found = found
                .into_iter()
                .flat_map(|prefix| {
                    if part != "*" || last {
                        return vec![format!("{prefix}{part}")];
                    }
                    let Ok(entries) = fs::read_dir(folder.join(&prefix)) else {
                        return Vec::new();
                    };
                    let mut names: Vec<String> = entries
                        .flatten()
                        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                        .filter(|entry| {
                            !self
                                .skip
                                .iter()
                                .any(|skip| skip.matches(&entry.file_name()))
                        })
                        .filter_map(|entry| entry.file_name().into_string().ok())
                        .collect();
                    names.sort_unstable();
                    names
                        .into_iter()
                        .map(|name| format!("{prefix}{name}"))
                        .collect()
                })
                .map(|path| if last { path } else { format!("{path}/") })
                .collect();
        }
        found
    }

    /// The images inside `folder` the user can pick as its icon, as paths
    /// relative to it, likely icons first: names with `icon` or `logo`,
    /// then the shallower ones, then by path.
    ///
    /// Looks [`CANDIDATE_DEPTH`] folders deep and keeps the first
    /// [`MAX_CANDIDATES`] images it sees, shallower first. Never follows a
    /// link, enters a folder the catalog skips or lists what is in
    /// `ignored`: paths relative to `folder` that its `.gitignore` files
    /// leave out, such as a build's `dist/`, which copies the real images.
    pub(crate) fn candidates(&self, folder: &Path, ignored: &HashSet<String>) -> Vec<String> {
        let mut found = Vec::new();
        let mut queue = VecDeque::from([(folder.to_owned(), String::new(), 0)]);
        while let Some((dir, prefix, depth)) = queue.pop_front() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let name = entry.file_name();
                let Some(text) = name.to_str() else {
                    continue;
                };
                let relative = format!("{prefix}{text}");
                if kind.is_dir() {
                    // A folder with its own `.git` is a nested repo or worktree,
                    // with its own icon and often a copy of the same images.
                    if depth < CANDIDATE_DEPTH
                        && !self.skip.iter().any(|skip| skip.matches(&name))
                        && !ignored.contains(&format!("{relative}/"))
                        && fs::symlink_metadata(entry.path().join(".git")).is_err()
                    {
                        queue.push_back((entry.path(), format!("{relative}/"), depth + 1));
                    }
                } else if kind.is_file()
                    && !ignored.contains(&relative)
                    && Format::of(Path::new(&relative)).is_some()
                    && Image::inside(folder, &relative).is_some()
                {
                    found.push(relative);
                    if found.len() == MAX_CANDIDATES {
                        queue.clear();
                        break;
                    }
                }
            }
        }
        found.sort_by_cached_key(|file: &String| {
            let name = file.rsplit('/').next().unwrap_or(file).to_lowercase();
            let likely = name.contains("icon") || name.contains("logo");
            (!likely, file.matches('/').count(), file.clone())
        });
        found
    }
}

/// An image file Reclaim may show as the icon of a folder.
pub(crate) struct Image {
    /// Its real path, with no link in it.
    path: PathBuf,
    format: Format,
}

impl Image {
    /// The image `file` names inside `folder`, if Reclaim may show it:
    /// `file` is a relative path that never goes up, and the real file it
    /// leads to, links followed, is inside the real `folder`, is a regular
    /// file of at most 1 MB that is not empty, and ends in the extension of
    /// an image format.
    ///
    /// `file` comes from the page or from the user's own files, so this is
    /// the one check before Reclaim reads it.
    pub(crate) fn inside(folder: &Path, file: &str) -> Option<Self> {
        let relative = Path::new(file);
        let plain = relative
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
        if file.is_empty() || !plain {
            return None;
        }
        let path = folder.join(relative).canonicalize().ok()?;
        let format = Format::of(&path)?;
        if !path.starts_with(folder.canonicalize().ok()?) {
            return None;
        }
        let metadata = fs::metadata(&path).ok()?;
        (metadata.is_file() && metadata.len() > 0 && metadata.len() <= MAX_BYTES)
            .then_some(Self { path, format })
    }

    /// Its bytes, unless it grew past the limit since it was checked.
    pub(crate) fn read(&self) -> Option<Icon> {
        let mut bytes = Vec::new();
        File::open(&self.path)
            .ok()?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 <= MAX_BYTES).then(|| Icon {
            bytes,
            content_type: self.format.content_type(),
        })
    }
}

/// An icon's file, read for the page.
#[derive(Debug, PartialEq, Eq)]
pub struct Icon {
    pub bytes: Vec<u8>,
    /// Its media type, such as `image/png`.
    pub content_type: &'static str,
}

impl Icon {
    pub fn is_svg(&self) -> bool {
        self.content_type == Format::Svg.content_type()
    }
}

/// An image format Reclaim shows, known by its file extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Svg,
    Png,
    Ico,
    Jpeg,
    Webp,
    Gif,
}

impl Format {
    fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "svg" => Self::Svg,
            "png" => Self::Png,
            "ico" => Self::Ico,
            "jpg" | "jpeg" => Self::Jpeg,
            "webp" => Self::Webp,
            "gif" => Self::Gif,
            _ => return None,
        })
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Svg => "image/svg+xml",
            Self::Png => "image/png",
            Self::Ico => "image/x-icon",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
        }
    }
}

/// The icon the user picked for each folder, kept in `data`. Empty when
/// there is none, or when the file cannot be read.
pub(crate) fn choices(data: &Path) -> BTreeMap<PathBuf, Choice> {
    fs::read(data.join(CHOICES_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Keeps `choice` as the icon the user picked for `folder`, or forgets the
/// choice with `None`. Replaces the file in one step, so a reader never sees
/// half of it.
pub(crate) fn choose(data: &Path, folder: &Path, choice: Option<&IconSource>) -> io::Result<()> {
    let mut choices = choices(data);
    match choice {
        Some(choice) => choices.insert(folder.to_owned(), Choice::Source(choice.clone())),
        None => choices.remove(folder),
    };
    fs::create_dir_all(data)?;
    let temporary = data.join(format!("{CHOICES_FILE}.tmp"));
    fs::write(&temporary, serde_json::to_vec_pretty(&choices)?)?;
    fs::rename(temporary, data.join(CHOICES_FILE))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use tempfile::TempDir;

    use super::*;

    fn folder() -> (TempDir, PathBuf) {
        let temp = TempDir::new().unwrap();
        let folder = temp.path().join("app");
        fs::create_dir(&folder).unwrap();
        (temp, folder)
    }

    fn write(folder: &Path, file: &str, bytes: &[u8]) {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn shows(folder: &Path, file: &str) -> bool {
        Image::inside(folder, file).is_some()
    }

    #[test]
    fn shows_an_image_inside_the_folder_with_its_media_type() {
        let (_temp, folder) = folder();
        write(&folder, "public/favicon.svg", b"<svg/>");

        let icon = Image::inside(&folder, "public/favicon.svg")
            .unwrap()
            .read()
            .unwrap();

        assert_eq!(
            icon,
            Icon {
                bytes: b"<svg/>".to_vec(),
                content_type: "image/svg+xml"
            }
        );
        assert!(icon.is_svg());
    }

    #[test]
    fn never_shows_a_file_outside_the_folder() {
        let (temp, folder) = folder();
        write(temp.path(), "secret.png", b"png");
        write(&folder, "logo.png", b"png");
        symlink(temp.path().join("secret.png"), folder.join("linked.png")).unwrap();
        symlink(temp.path(), folder.join("up")).unwrap();

        assert!(shows(&folder, "logo.png"));
        assert!(!shows(&folder, "../secret.png"));
        assert!(!shows(&folder, "public/../../secret.png"));
        assert!(!shows(
            &folder,
            &temp.path().join("secret.png").to_string_lossy()
        ));
        assert!(!shows(&folder, "linked.png"));
        assert!(!shows(&folder, "up/secret.png"));
        assert!(!shows(&folder, ""));
    }

    #[test]
    fn shows_only_images_up_to_one_megabyte_that_are_not_empty() {
        let (_temp, folder) = folder();
        write(&folder, "notes.txt", b"text");
        write(&folder, "fake.png.txt", b"text");
        write(&folder, "big.png", &vec![0; MAX_BYTES as usize + 1]);
        write(&folder, "largest.png", &vec![0; MAX_BYTES as usize]);
        write(&folder, "empty.ico", b"");
        fs::create_dir(folder.join("folder.png")).unwrap();
        symlink(folder.join("notes.txt"), folder.join("disguised.svg")).unwrap();

        assert!(!shows(&folder, "notes.txt"));
        assert!(!shows(&folder, "fake.png.txt"));
        assert!(!shows(&folder, "big.png"));
        assert!(shows(&folder, "largest.png"));
        assert!(!shows(&folder, "empty.ico"));
        assert!(!shows(&folder, "folder.png"));
        assert!(!shows(&folder, "disguised.svg"));
        assert!(!shows(&folder, "missing.png"));
    }

    #[test]
    fn candidates_skip_dependency_folders_nested_repos_and_ignored_files_and_list_likely_icons_first()
     {
        let (_temp, folder) = folder();
        for file in [
            "screenshot.png",
            "docs/diagram.svg",
            "public/favicon.ico",
            "src/assets/brand/logo.svg",
            "node_modules/dep/icon.png",
            ".git/logo.png",
            "a/b/c/d/e/f/deep.png",
            "a/b/c/d/e/f/g/too-deep.png",
            "README.md",
            ".claude/worktrees/fix/.git",
            ".claude/worktrees/fix/public/favicon.ico",
            "vendor-repo/.git/HEAD",
            "vendor-repo/logo.svg",
            "dist/favicon.ico",
            "site/dist/icon.svg",
            "cover.png",
        ] {
            write(&folder, file, b"bytes");
        }
        symlink(folder.join("public"), folder.join("linked")).unwrap();
        let catalog = Catalog {
            skip: ["node_modules", ".git"].map(NamePattern::new).to_vec(),
            ..Catalog::default()
        };

        let ignored = ["dist/", "site/dist/", "cover.png"]
            .map(str::to_owned)
            .into();

        assert_eq!(
            catalog.candidates(&folder, &ignored),
            [
                "public/favicon.ico",
                "src/assets/brand/logo.svg",
                "screenshot.png",
                "docs/diagram.svg",
                "a/b/c/d/e/f/deep.png",
            ]
        );
    }

    #[test]
    fn a_star_in_a_catalog_path_stands_for_any_folder_but_skipped_ones() {
        let (_temp, folder) = folder();
        for file in [
            "node_modules/public/favicon.svg",
            "site/public/favicon.svg",
            "web/public/favicon.svg",
            "crates/desktop/icons/icon.png",
        ] {
            write(&folder, file, b"bytes");
        }
        let catalog = Catalog {
            skip: ["node_modules"].map(NamePattern::new).to_vec(),
            common: ["*/*/icons/icon.png", "*/public/favicon.svg"]
                .map(str::to_owned)
                .to_vec(),
            ..Catalog::default()
        };
        let mut item = crate::detect::folder_item("project", &folder, Vec::new());

        assert_eq!(
            catalog.detect(&item).as_deref(),
            Some("crates/desktop/icons/icon.png")
        );
        fs::remove_dir_all(folder.join("crates")).unwrap();
        assert_eq!(
            catalog.detect(&item).as_deref(),
            Some("site/public/favicon.svg")
        );
        fs::remove_dir_all(folder.join("site")).unwrap();
        fs::remove_dir_all(folder.join("web")).unwrap();
        assert_eq!(catalog.detect(&item), None);
        item.path = folder.join("missing");
        assert_eq!(catalog.detect(&item), None);
    }

    #[test]
    fn the_builtin_catalog_names_only_relative_images() {
        let discovery = crate::Discovery::builtin();
        let files: Vec<&String> = discovery.icons().files().collect();

        assert!(!files.is_empty());
        for file in files {
            let plain = Path::new(file)
                .components()
                .all(|component| matches!(component, Component::Normal(_)));
            // A `*` stands for a whole folder, never for part of a name.
            let stars = file
                .split('/')
                .all(|part| part == "*" || !part.contains('*'));
            assert!(
                plain && stars && Format::of(Path::new(file)).is_some(),
                "{file}"
            );
        }
    }

    #[test]
    fn remembers_a_choice_per_folder_until_it_is_forgotten() {
        let data = TempDir::new().unwrap();
        let data = data.path().join("data");
        let (app, web, api) = (
            Path::new("/code/app"),
            Path::new("/code/web"),
            Path::new("/code/api"),
        );
        let image = |file: &str| IconSource::Image {
            file: file.to_owned(),
        };
        let brand = IconSource::Brand {
            name: "Terraform".to_owned(),
        };

        choose(&data, app, Some(&image("logo.svg"))).unwrap();
        choose(&data, web, Some(&image("public/icon.png"))).unwrap();
        choose(&data, api, Some(&brand)).unwrap();
        choose(&data, app, None).unwrap();

        let sources: BTreeMap<PathBuf, IconSource> = choices(&data)
            .into_iter()
            .map(|(folder, choice)| (folder, choice.source()))
            .collect();
        assert_eq!(
            sources,
            BTreeMap::from([
                (web.to_owned(), image("public/icon.png")),
                (api.to_owned(), brand)
            ])
        );
    }

    #[test]
    fn reads_a_choice_kept_as_a_bare_path_before_brands() {
        let data = TempDir::new().unwrap();
        fs::write(
            data.path().join(CHOICES_FILE),
            r#"{ "/code/app": "logo.svg", "/code/api": { "type": "brand", "name": "Go" } }"#,
        )
        .unwrap();

        let choices = choices(data.path());

        assert_eq!(
            choices[Path::new("/code/app")].source(),
            IconSource::Image {
                file: "logo.svg".to_owned()
            }
        );
        assert_eq!(
            choices[Path::new("/code/api")].source(),
            IconSource::Brand {
                name: "Go".to_owned()
            }
        );
    }
}
