use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::action::holds_shared_folder;
use crate::{
    ActionKind, Fact, FactValue, Item, ItemId, Platform, Provider, Risk, Section, ToolCommand,
};

/// The catalog that ships inside the binary.
const BUILTIN: &str = include_str!("../catalog/caches.toml");

/// The longest a tool may take to say where its cache is.
const LOCATE_TIME_LIMIT: Duration = Duration::from_secs(10);

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    cache: Vec<CacheEntry>,
}

/// One `[[cache]]` of the catalog. `catalog/caches.toml` documents each field.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CacheEntry {
    id: String,
    name: String,
    tool: String,
    regenerates: String,
    risk: Risk,
    locate: Option<Locate>,
    /// Default locations by platform id, such as `macos`.
    #[serde(default)]
    paths: HashMap<String, Vec<String>>,
    clean: Option<ToolCommand>,
}

/// How to ask a tool where its cache is: run `command` and take the folder
/// it prints, or `subfolder` inside it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(deny_unknown_fields)]
pub struct Locate {
    pub(crate) command: ToolCommand,
    pub(crate) subfolder: Option<String>,
}

/// What asking an entry's tool where its cache is found out.
enum Located {
    /// The entry has no `locate`.
    NotAsked,
    /// The tool printed this folder.
    At(PathBuf),
    /// The tool ran but printed no folder, as `go env GOCACHE` prints `off`:
    /// it keeps no cache.
    Nowhere,
    /// The tool is not in the user's `PATH`.
    Missing,
    /// The tool failed or took too long.
    Failed,
}

/// The tool caches the catalog describes that exist on this computer.
pub struct CatalogCaches {
    entries: Vec<CacheEntry>,
    /// Where each entry's tool says its cache is, asked once.
    located: OnceLock<Vec<Located>>,
}

impl CatalogCaches {
    /// The catalog built into Reclaim.
    pub fn builtin() -> Self {
        Self::parse(BUILTIN).expect("a test checks the built-in catalog")
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let file: CatalogFile = toml::from_str(text).map_err(|error| error.to_string())?;
        if let Some(entry) = file
            .cache
            .iter()
            .find(|entry| entry.clean.is_some() && entry.locate.is_none())
        {
            return Err(format!(
                "{} has a clean command but no locate, so nothing says which folder it cleans",
                entry.id
            ));
        }
        Ok(Self {
            entries: file.cache,
            located: OnceLock::new(),
        })
    }

    /// Asks every installed tool where its cache is, all at once, the first time.
    fn located(&self, platform: &dyn Platform) -> &[Located] {
        self.located.get_or_init(|| {
            thread::scope(|scope| {
                let asking: Vec<_> = self
                    .entries
                    .iter()
                    .map(|entry| {
                        scope.spawn(move || match &entry.locate {
                            Some(locate) => locate.ask(platform),
                            None => Located::NotAsked,
                        })
                    })
                    .collect();
                asking
                    .into_iter()
                    .map(|answer| answer.join().expect("locating never panics"))
                    .collect()
            })
        })
    }
}

impl Provider for CatalogCaches {
    fn id(&self) -> &'static str {
        "catalog-caches"
    }

    fn items(&self, platform: &dyn Platform) -> Vec<Item> {
        self.entries
            .iter()
            .zip(self.located(platform))
            .filter_map(|(entry, located)| {
                let path = match located {
                    Located::At(path) => real_folder(path.clone()),
                    Located::Nowhere => None,
                    Located::NotAsked | Located::Missing | Located::Failed => entry
                        .paths
                        .get(platform.id())
                        .into_iter()
                        .flatten()
                        .filter_map(|template| expand(template, platform))
                        .find_map(real_folder),
                }?;
                (!holds_shared_folder(&path, platform)).then(|| entry.item(path, located))
            })
            .collect()
    }
}

impl Locate {
    /// Asks the tool where the cache is. The last line it prints that is an
    /// absolute path is the answer, since a notice may follow it.
    fn ask(&self, platform: &dyn Platform) -> Located {
        let Some(executable) = self.command.find(platform) else {
            return Located::Missing;
        };
        let Ok(printed) = self.command.run(&executable, platform, LOCATE_TIME_LIMIT) else {
            return Located::Failed;
        };
        let Some(path) = printed
            .split(|byte| *byte == b'\n')
            .map(|line| Path::new(OsStr::from_bytes(line.trim_ascii())))
            .rfind(|path| path.is_absolute())
        else {
            return Located::Nowhere;
        };
        Located::At(match &self.subfolder {
            Some(subfolder) => path.join(subfolder),
            None => path.to_owned(),
        })
    }

    /// Whether the tool, asked again now, still says its cache is the folder
    /// at `path`, which is a real location.
    pub(crate) fn still_reports(&self, path: &Path, platform: &dyn Platform) -> bool {
        match self.ask(platform) {
            Located::At(found) => real_folder(found).as_deref() == Some(path),
            Located::NotAsked | Located::Nowhere | Located::Missing | Located::Failed => false,
        }
    }
}

impl CacheEntry {
    /// The item for the cache at `path`. Its clean command may run only on
    /// the folder its tool reported. When the tool is not installed, what it
    /// left behind is deleted like a folder with no clean command.
    fn item(&self, path: PathBuf, located: &Located) -> Item {
        let (cleaning, action) = match (&self.clean, &self.locate, located) {
            (None, _, _) | (Some(_), _, Located::Missing) => {
                ("Deletes the folder".to_owned(), ActionKind::Delete)
            }
            (Some(command), Some(locate), Located::At(_)) => (
                format!("Runs {command}"),
                ActionKind::RunTool {
                    command: command.clone(),
                    locate: locate.clone(),
                },
            ),
            (Some(command), _, _) => (
                "Cannot be cleaned now".to_owned(),
                ActionKind::Unavailable {
                    reason: format!(
                        "{} did not say where its cache is, so Reclaim will not run \
                         {command} on a folder it only guessed.",
                        command.program()
                    ),
                },
            ),
        };
        let fact = |label: &str, value: &str| Fact {
            label: label.to_owned(),
            value: FactValue::Text(value.to_owned()),
        };
        Item {
            id: ItemId::new(&self.id, &path),
            kind: self.id.clone(),
            name: self.name.clone(),
            path,
            section: Section::Caches,
            risk: self.risk,
            facts: vec![
                fact("Regenerates", &self.regenerates),
                fact("Tool", &self.tool),
                fact("Cleaning", &cleaning),
            ],
            actions: vec![ActionKind::Reveal, action],
            parent: None,
            last_change: None,
            group: None,
            verdict: None,
            icon: None,
            size: None,
        }
    }
}

/// Turns a catalog path into an absolute path: `~` is the home folder and
/// `$VAR` an environment variable. `None` if the variable is not set.
pub(crate) fn expand(template: &str, platform: &dyn Platform) -> Option<PathBuf> {
    let (head, rest) = template.split_once('/').unwrap_or((template, ""));
    let base = if head.is_empty() {
        PathBuf::from("/")
    } else if head == "~" {
        platform.home_dir().to_owned()
    } else {
        let name = head.strip_prefix('$')?;
        PathBuf::from(platform.user_env().get(OsStr::new(name))?)
    };
    let path = if rest.is_empty() {
        base
    } else {
        base.join(rest)
    };
    path.is_absolute().then_some(path)
}

/// The real location of `path` if it is a folder and not a link to one.
fn real_folder(path: PathBuf) -> Option<PathBuf> {
    if !fs::symlink_metadata(&path).ok()?.is_dir() {
        return None;
    }
    fs::canonicalize(path).ok()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::os::unix::fs::symlink;
    use std::path::{Component, Path};

    use tempfile::TempDir;

    use super::*;
    use crate::platform::fake::FakePlatform;
    use crate::{AppCaches, Discovery, Registry};

    const PLATFORMS: [&str; 3] = ["macos", "linux", "windows"];

    fn items(catalog: &str, platform: &FakePlatform) -> Vec<Item> {
        CatalogCaches::parse(catalog).unwrap().items(platform)
    }

    fn paths(items: &[Item]) -> Vec<&Path> {
        items.iter().map(|item| item.path.as_path()).collect()
    }

    #[test]
    fn the_builtin_catalog_is_valid() {
        let catalog = CatalogCaches::parse(BUILTIN).unwrap();

        let ids: HashSet<&str> = catalog.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids.len(), catalog.entries.len(), "ids are unique");
        for entry in &catalog.entries {
            let macos = entry.paths.get("macos").map_or(0, Vec::len);
            assert!(
                macos > 0 || entry.locate.is_some(),
                "{} can be found on macOS",
                entry.id
            );
            for (platform, templates) in &entry.paths {
                assert!(
                    PLATFORMS.contains(&platform.as_str()),
                    "{platform} is known"
                );
                for template in templates {
                    let starts_well = ["/", "~/", "$"].iter().any(|s| template.starts_with(s));
                    assert!(starts_well, "{template} starts with /, ~/ or $");
                }
            }
            if let Some(subfolder) = entry.locate.as_ref().and_then(|l| l.subfolder.as_ref()) {
                let plain = Path::new(subfolder)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)));
                assert!(plain, "{subfolder} stays inside the located folder");
            }
        }
    }

    #[test]
    fn rejects_a_malformed_catalog() {
        let entry = r#"id = "x"
name = "X"
tool = "x"
regenerates = "Yes"
paths.fake = ["~/x"]"#;

        for bad in [
            format!("[[cache]]\n{entry}\nrisk = \"tiny\""),
            format!("[[cache]]\n{entry}\nrisk = \"low\"\nclean = []"),
            format!("[[cache]]\n{entry}\nrisk = \"low\"\nclean = [\"/bin/rm\", \"-rf\"]"),
            format!("[[cache]]\n{entry}\nrisk = \"low\"\ncleen = [\"x\"]"),
            format!("[[cache]]\n{entry}\nrisk = \"low\"\nclean = [\"x\"]"),
            format!("[[cache]]\n{entry}"),
        ] {
            assert!(CatalogCaches::parse(&bad).is_err(), "rejects:\n{bad}");
        }
    }

    #[test]
    fn lists_a_cache_on_disk_with_its_facts_and_clean_command() {
        let platform = FakePlatform::new();
        let folder = platform.root.join(".tool/cache");
        fs::create_dir_all(&folder).unwrap();
        platform.install_tool("tool", &format!("echo {}", folder.display()));

        let items = items(
            r#"
            [[cache]]
            id = "tool"
            name = "Tool cache"
            tool = "Tool"
            regenerates = "Yes, tool downloads it again"
            risk = "medium"
            locate = { command = ["tool", "cache", "dir"] }
            clean = ["tool", "cache", "clean"]
            "#,
            &platform,
        );

        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.id, ItemId::new("tool", &folder));
        assert_eq!(
            (item.name.as_str(), item.path.as_path()),
            ("Tool cache", folder.as_path())
        );
        assert_eq!((item.section, item.risk), (Section::Caches, Risk::Medium));
        let facts: Vec<(&str, &FactValue)> = item
            .facts
            .iter()
            .map(|fact| (fact.label.as_str(), &fact.value))
            .collect();
        let text = |value: &str| FactValue::Text(value.to_owned());
        assert_eq!(
            facts,
            [
                ("Regenerates", &text("Yes, tool downloads it again")),
                ("Tool", &text("Tool")),
                ("Cleaning", &text("Runs tool cache clean")),
            ]
        );
        assert!(matches!(item.actions[1], ActionKind::RunTool { .. }));
    }

    #[test]
    fn a_cache_with_no_clean_command_is_deleted() {
        let platform = FakePlatform::new();
        fs::create_dir_all(platform.root.join("headers")).unwrap();

        let items = items(
            r#"
            [[cache]]
            id = "headers"
            name = "Headers"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            paths.fake = ["~/headers"]
            "#,
            &platform,
        );

        assert_eq!(items[0].actions, [ActionKind::Reveal, ActionKind::Delete]);
    }

    const TWO_PLACES: &str = r#"
        [[cache]]
        id = "tool"
        name = "Tool cache"
        tool = "Tool"
        regenerates = "Yes"
        risk = "low"
        locate = { command = ["tool", "where"], subfolder = "data" }
        paths.fake = ["$TOOL_HOME/cache", "~/default"]
        "#;

    #[test]
    fn leaves_out_a_cache_that_is_not_on_disk() {
        let platform = FakePlatform::new();

        assert!(items(TWO_PLACES, &platform).is_empty());
    }

    #[test]
    fn asks_the_tool_where_its_cache_is_before_trying_the_defaults() {
        let platform = FakePlatform::new();
        let moved = platform.root.join("moved");
        fs::create_dir_all(moved.join("data")).unwrap();
        fs::create_dir_all(platform.root.join("default")).unwrap();
        platform.install_tool(
            "tool",
            &format!("echo 'warming up'\necho {}", moved.display()),
        );

        assert_eq!(paths(&items(TWO_PLACES, &platform)), [moved.join("data")]);
    }

    #[test]
    fn finds_the_folder_when_a_notice_follows_it() {
        let platform = FakePlatform::new();
        let moved = platform.root.join("moved");
        fs::create_dir_all(moved.join("data")).unwrap();
        platform.install_tool(
            "tool",
            &format!(
                "echo {}\necho 'Update available: 1.0 -> 2.0'",
                moved.display()
            ),
        );

        assert_eq!(paths(&items(TWO_PLACES, &platform)), [moved.join("data")]);
    }

    #[test]
    fn trusts_only_the_tool_when_it_answers() {
        let platform = FakePlatform::new();
        fs::create_dir_all(platform.root.join("default")).unwrap();
        platform.install_tool(
            "tool",
            &format!("echo {}", platform.root.join("gone").display()),
        );

        assert!(items(TWO_PLACES, &platform).is_empty());
    }

    #[test]
    fn uses_the_default_path_when_the_tool_is_missing_or_fails() {
        let platform = FakePlatform::new();
        let default = platform.root.join("default");
        fs::create_dir_all(&default).unwrap();

        assert_eq!(paths(&items(TWO_PLACES, &platform)), [default.as_path()]);

        platform.install_tool("tool", &format!("echo {}; exit 1", default.display()));
        assert_eq!(paths(&items(TWO_PLACES, &platform)), [default.as_path()]);
    }

    #[test]
    fn lists_nothing_when_the_tool_answers_without_a_folder() {
        let platform = FakePlatform::new();
        fs::create_dir_all(platform.root.join("default")).unwrap();
        platform.install_tool("tool", "echo off");

        assert!(items(TWO_PLACES, &platform).is_empty());
    }

    #[test]
    fn uses_an_environment_variable_only_when_it_is_set() {
        let mut platform = FakePlatform::new();
        let elsewhere = platform.root.join("elsewhere");
        fs::create_dir_all(elsewhere.join("cache")).unwrap();
        fs::create_dir_all(platform.root.join("default")).unwrap();

        let unset = items(TWO_PLACES, &platform);
        platform
            .env
            .insert("TOOL_HOME".into(), elsewhere.clone().into());
        let set = items(TWO_PLACES, &platform);

        assert_eq!(paths(&unset), [platform.root.join("default")]);
        assert_eq!(paths(&set), [elsewhere.join("cache")]);
    }

    #[test]
    fn never_lists_a_shared_or_personal_folder_so_the_caches_inside_stay_listed() {
        let mut platform = FakePlatform::new();
        let app = platform.cache.join("com.example.app");
        fs::create_dir(&app).unwrap();
        fs::create_dir(platform.root.join("Downloads")).unwrap();
        fs::create_dir(platform.root.join("Documents")).unwrap();
        platform
            .env
            .insert("TOOL_HOME".into(), platform.cache.clone().into());
        platform
            .env
            .insert("PACKAGES".into(), platform.root.join("Documents").into());
        platform.install_tool("tool", r#"echo "$HOME""#);
        platform.install_tool("fetcher", r#"echo "$HOME/Downloads""#);
        let catalog = CatalogCaches::parse(
            r#"
            [[cache]]
            id = "from-env"
            name = "From env"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            paths.fake = ["$TOOL_HOME"]

            [[cache]]
            id = "from-tool"
            name = "From tool"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            locate = { command = ["tool", "where"] }

            [[cache]]
            id = "in-downloads"
            name = "In Downloads"
            tool = "Fetcher"
            regenerates = "Yes"
            risk = "low"
            locate = { command = ["fetcher", "where"] }

            [[cache]]
            id = "in-documents"
            name = "In Documents"
            tool = "Packages"
            regenerates = "Yes"
            risk = "low"
            paths.fake = ["$PACKAGES"]
            "#,
        )
        .unwrap();
        let registry = Registry::new(
            Box::new(platform),
            vec![Box::new(catalog), Box::new(AppCaches)],
            Discovery::none(),
        );

        assert_eq!(paths(&registry.items()), [app.as_path()]);
    }

    #[test]
    fn the_cleaning_fact_matches_what_cleaning_does() {
        let platform = FakePlatform::new();
        fs::create_dir(platform.root.join("default")).unwrap();
        let catalog = r#"
            [[cache]]
            id = "tool"
            name = "Tool cache"
            tool = "Tool"
            regenerates = "Yes"
            risk = "low"
            locate = { command = ["tool", "where"] }
            paths.fake = ["~/default"]
            clean = ["tool", "clean"]
            "#;
        let cleaning = |platform: &FakePlatform| {
            let item = items(catalog, platform).remove(0);
            let fact = item.facts.into_iter().find(|f| f.label == "Cleaning");
            (fact.unwrap().value, item.actions[1].clone())
        };
        let text = |value: &str| FactValue::Text(value.to_owned());

        let missing = cleaning(&platform);
        platform.install_tool("tool", "exit 1");
        let failed = cleaning(&platform);

        assert_eq!(missing, (text("Deletes the folder"), ActionKind::Delete));
        assert_eq!(failed.0, text("Cannot be cleaned now"));
        assert!(matches!(failed.1, ActionKind::Unavailable { .. }));
    }

    #[test]
    fn skips_a_cache_folder_that_is_a_link() {
        let platform = FakePlatform::new();
        let elsewhere = TempDir::new().unwrap();
        symlink(elsewhere.path(), platform.root.join("default")).unwrap();

        assert!(items(TWO_PLACES, &platform).is_empty());
    }
}
