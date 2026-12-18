//! What a project is made of: the languages its files are written in and
//! the frameworks it uses, as `catalog/stack.toml` describes them.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use crate::detect::NamePattern;
use crate::git::{Answer, Git};
use crate::{Fact, FactValue};

/// The label of the fact that lists an item's languages, most files first.
pub(crate) const LANGUAGES: &str = "Languages";

/// The label of the fact that lists an item's frameworks, main one first.
pub(crate) const FRAMEWORKS: &str = "Frameworks";

/// The catalog of languages and frameworks that ships inside the binary.
const BUILTIN: &str = include_str!("../catalog/stack.toml");

/// How many files a walk of a folder outside git looks at, at most.
const MAX_FILES: usize = 100_000;

/// How many package manifests Reclaim reads in one project, at most.
const MAX_MANIFESTS: usize = 200;

/// The largest package manifest Reclaim reads.
const MAX_MANIFEST_BYTES: u64 = 512 * 1024;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct StackFile {
    skip: Skip,
    #[serde(default)]
    language: Vec<Language>,
    #[serde(default)]
    framework: Vec<Framework>,
    #[serde(default)]
    runtime: Vec<Runtime>,
    icons: CommonIcons,
}

/// The files that are not the project's own code.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Skip {
    folders: Vec<NamePattern>,
    names: Vec<NamePattern>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Language {
    name: String,
    extensions: Vec<String>,
    #[serde(default)]
    icons: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Framework {
    name: String,
    runtime: Option<String>,
    #[serde(default)]
    packages: Vec<NamePattern>,
    #[serde(default)]
    files: Vec<NamePattern>,
    #[serde(default)]
    icons: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Runtime {
    name: String,
    files: Vec<NamePattern>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommonIcons {
    paths: Vec<String>,
}

/// The languages and frameworks Reclaim knows.
#[derive(Debug, Default)]
pub(crate) struct Stack {
    file: StackFile,
    /// The index of the language of each extension, such as `ts`.
    by_extension: HashMap<String, usize>,
}

impl Stack {
    pub(crate) fn builtin() -> Self {
        Self::parse(BUILTIN).expect("a test checks the built-in catalog")
    }

    pub(crate) fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let file: StackFile = toml::from_str(text)?;
        let by_extension = file
            .language
            .iter()
            .enumerate()
            .flat_map(|(at, language)| {
                language
                    .extensions
                    .iter()
                    .map(move |extension| (extension.clone(), at))
            })
            .collect();
        Ok(Self { file, by_extension })
    }

    /// The files that may be the icon of a project with each framework or
    /// language, by its name.
    pub(crate) fn icons(&self) -> impl Iterator<Item = (&str, &[String])> {
        let frameworks = self
            .file
            .framework
            .iter()
            .map(|framework| (framework.name.as_str(), framework.icons.as_slice()));
        let languages = self
            .file
            .language
            .iter()
            .map(|language| (language.name.as_str(), language.icons.as_slice()));
        frameworks.chain(languages)
    }

    /// The files that may be the icon of any project.
    pub(crate) fn common_icons(&self) -> &[String] {
        &self.file.icons.paths
    }

    /// The Languages and Frameworks facts of the folder at `path`, from the
    /// files committed there, or from a walk outside git that never enters
    /// a folder `skip` names or a repo inside it.
    pub(crate) fn facts(&self, git: Option<&Git>, path: &Path, skip: &[NamePattern]) -> Vec<Fact> {
        let files = tracked(git, path).unwrap_or_else(|| walk(path, skip));
        let (languages, frameworks) = self.describe(path, &files);
        [(LANGUAGES, languages), (FRAMEWORKS, frameworks)]
            .into_iter()
            .filter(|(_, names)| !names.is_empty())
            .map(|(label, names)| Fact {
                label: label.to_owned(),
                value: FactValue::Text(names.join(", ")),
            })
            .collect()
    }

    /// The languages of `files`, paths relative to `folder`, most files first,
    /// and the frameworks they use, in the catalog's order, then the
    /// runtimes none of whose frameworks they use.
    fn describe(&self, folder: &Path, files: &[String]) -> (Vec<String>, Vec<String>) {
        let mut counts = vec![0usize; self.file.language.len()];
        let mut found = vec![false; self.file.framework.len()];
        let mut runs_on = vec![false; self.file.runtime.len()];
        let mut manifests = Vec::new();
        for file in files {
            let (folders, name) = file.rsplit_once('/').unwrap_or(("", file));
            if folders.split('/').any(|part| {
                !part.is_empty()
                    && self
                        .file
                        .skip
                        .folders
                        .iter()
                        .any(|skip| skip.matches(OsStr::new(part)))
            }) {
                continue;
            }
            let name = OsStr::new(name);
            for (at, framework) in self.file.framework.iter().enumerate() {
                found[at] |= framework.files.iter().any(|pattern| pattern.matches(name));
            }
            for (at, runtime) in self.file.runtime.iter().enumerate() {
                runs_on[at] |= runtime.files.iter().any(|pattern| pattern.matches(name));
            }
            if Manifest::of(name).is_some() && manifests.len() < MAX_MANIFESTS {
                manifests.push(file);
            }
            if self.file.skip.names.iter().any(|skip| skip.matches(name)) {
                continue;
            }
            let extension = Path::new(name)
                .extension()
                .and_then(OsStr::to_str)
                .map(str::to_ascii_lowercase);
            if let Some(&at) = extension.and_then(|extension| self.by_extension.get(&extension)) {
                counts[at] += 1;
            }
        }

        let packages: HashSet<String> = manifests
            .iter()
            .flat_map(|file| packages(&folder.join(file)))
            .collect();
        for (at, framework) in self.file.framework.iter().enumerate() {
            found[at] |= framework.packages.iter().any(|pattern| {
                packages
                    .iter()
                    .any(|package| pattern.matches(OsStr::new(package)))
            });
        }

        let total: usize = counts.iter().sum();
        let mut languages: Vec<(usize, &str)> = counts
            .iter()
            .zip(&self.file.language)
            .filter(|(count, _)| **count > 0)
            .map(|(count, language)| (*count, language.name.as_str()))
            .collect();
        languages.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        let languages = languages
            .iter()
            .enumerate()
            // Languages with at least 1% of the files, and always the first.
            .filter(|(at, (count, _))| *at == 0 || count * 100 >= total)
            .map(|(_, (_, name))| (*name).to_owned())
            .collect();

        let frameworks: Vec<&Framework> = self
            .file
            .framework
            .iter()
            .zip(&found)
            .filter(|(_, found)| **found)
            .map(|(framework, _)| framework)
            .collect();
        let runtimes = self
            .file
            .runtime
            .iter()
            .zip(&runs_on)
            .filter(|(runtime, runs_on)| {
                **runs_on
                    && !frameworks
                        .iter()
                        .any(|framework| framework.runtime.as_deref() == Some(&runtime.name))
            })
            .map(|(runtime, _)| runtime.name.clone());
        let frameworks = frameworks
            .iter()
            .map(|framework| framework.name.clone())
            .chain(runtimes)
            .collect();
        (languages, frameworks)
    }
}

/// The files committed in the checkout at `path`, as paths relative to it.
/// `None` outside a checkout, without git, or before the first commit.
///
/// New files count once they are committed: listing the files git would
/// add too walks the whole folder, which takes seconds in a large repo.
fn tracked(git: Option<&Git>, path: &Path) -> Option<Vec<String>> {
    let Answer::Yes(list) = git?.ask(path, &["ls-files", "-z", "--cached"])? else {
        return None;
    };
    let files: Vec<String> = list
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_owned)
        .collect();
    (!files.is_empty()).then_some(files)
}

/// The files inside `folder`, as paths relative to it, never inside a
/// folder `skip` names or a repo inside it, and never through a link.
fn walk(folder: &Path, skip: &[NamePattern]) -> Vec<String> {
    let mut files = Vec::new();
    let mut queue = VecDeque::from([(folder.to_owned(), String::new())]);
    while let Some((dir, prefix)) = queue.pop_front() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name();
            let Some(text) = name.to_str() else {
                continue;
            };
            let relative = format!("{prefix}{text}");
            if kind.is_dir() {
                if !skip.iter().any(|skip| skip.matches(&name))
                    && fs::symlink_metadata(entry.path().join(".git")).is_err()
                {
                    queue.push_back((entry.path(), format!("{relative}/")));
                }
            } else if kind.is_file() {
                files.push(relative);
                if files.len() == MAX_FILES {
                    return files;
                }
            }
        }
    }
    files
}

/// A file that lists the packages a project depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Manifest {
    /// `package.json` and `composer.json`.
    Json,
    Cargo,
    Pyproject,
    Requirements,
    GoMod,
    Gemfile,
    /// `*.csproj`, `*.fsproj` and `*.vbproj`.
    MsBuild,
    Pom,
    Gradle,
    Pubspec,
}

impl Manifest {
    fn of(name: &OsStr) -> Option<Self> {
        let name = name.to_str()?;
        Some(match name {
            "package.json" | "composer.json" => Self::Json,
            "Cargo.toml" => Self::Cargo,
            "pyproject.toml" => Self::Pyproject,
            "go.mod" => Self::GoMod,
            "Gemfile" => Self::Gemfile,
            "pom.xml" => Self::Pom,
            "build.gradle" | "build.gradle.kts" => Self::Gradle,
            "pubspec.yaml" => Self::Pubspec,
            _ if name.starts_with("requirements") && name.ends_with(".txt") => Self::Requirements,
            _ if [".csproj", ".fsproj", ".vbproj"]
                .iter()
                .any(|extension| name.ends_with(extension)) =>
            {
                Self::MsBuild
            }
            _ => return None,
        })
    }
}

/// The names of the packages the manifest at `path` depends on, in
/// lowercase. Empty when it cannot be read or is too big.
fn packages(path: &Path) -> Vec<String> {
    let Some(manifest) = path.file_name().and_then(Manifest::of) else {
        return Vec::new();
    };
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut text = String::new();
    if file
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut text)
        .is_err()
        || text.len() as u64 > MAX_MANIFEST_BYTES
    {
        return Vec::new();
    }
    let names = match manifest {
        Manifest::Json => json_packages(&text),
        Manifest::Cargo => cargo_packages(&text),
        Manifest::Pyproject => pyproject_packages(&text),
        Manifest::Requirements => text.lines().filter_map(requirement).collect(),
        Manifest::GoMod => go_packages(&text),
        Manifest::Gemfile => text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("gem "))
            .filter_map(|rest| quoted(rest).next())
            .collect(),
        Manifest::MsBuild => after(&text, "PackageReference Include=\"")
            .chain(after(&text, "Sdk=\""))
            .collect(),
        Manifest::Pom => after(&text, "<artifactId>")
            .chain(after(&text, "<groupId>"))
            .collect(),
        Manifest::Gradle => quoted(&text)
            .flat_map(|string| string.split(':').map(str::to_owned).collect::<Vec<_>>())
            .collect(),
        Manifest::Pubspec => text
            .lines()
            .filter_map(|line| line.strip_prefix("  "))
            .filter(|line| !line.starts_with(' '))
            .filter_map(|line| line.split_once(':').map(|(name, _)| name.trim().to_owned()))
            .collect(),
    };
    names.into_iter().map(|name| name.to_lowercase()).collect()
}

/// The keys of the dependency tables of a `package.json` or `composer.json`.
fn json_packages(text: &str) -> Vec<String> {
    let Ok(serde_json::Value::Object(root)) = serde_json::from_str(text) else {
        return Vec::new();
    };
    [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
        "require",
        "require-dev",
    ]
    .iter()
    .filter_map(|table| root.get(*table)?.as_object())
    .flat_map(|table| table.keys().cloned())
    .collect()
}

/// The keys of the dependency tables of a `Cargo.toml`, the workspace's too.
fn cargo_packages(text: &str) -> Vec<String> {
    let Ok(root) = toml::from_str::<toml::Table>(text) else {
        return Vec::new();
    };
    let tables = ["dependencies", "dev-dependencies", "build-dependencies"];
    let workspace = root.get("workspace").and_then(toml::Value::as_table);
    tables
        .iter()
        .filter_map(|table| root.get(*table))
        .chain(workspace.and_then(|workspace| workspace.get("dependencies")))
        .filter_map(toml::Value::as_table)
        .flat_map(|table| table.keys().cloned())
        .collect()
}

/// The packages of a `pyproject.toml`: PEP 621's lists and dependency
/// groups, and Poetry's tables.
fn pyproject_packages(text: &str) -> Vec<String> {
    let Ok(root) = toml::from_str::<toml::Table>(text) else {
        return Vec::new();
    };
    let at = |path: &[&str]| {
        path.iter()
            .try_fold(&toml::Value::Table(root.clone()), |value, key| {
                value.get(*key)
            })
            .cloned()
    };
    let mut names: Vec<String> = Vec::new();
    let mut add_list = |value: Option<toml::Value>| {
        if let Some(toml::Value::Array(list)) = value {
            names.extend(
                list.iter()
                    .filter_map(toml::Value::as_str)
                    .filter_map(requirement),
            );
        }
    };
    add_list(at(&["project", "dependencies"]));
    for table in [
        at(&["project", "optional-dependencies"]),
        at(&["dependency-groups"]),
    ]
    .into_iter()
    .flatten()
    {
        if let toml::Value::Table(groups) = table {
            for (_, list) in groups {
                add_list(Some(list));
            }
        }
    }
    let poetry = at(&["tool", "poetry"]);
    let poetry_tables = poetry
        .iter()
        .filter_map(|poetry| poetry.get("dependencies").cloned())
        .chain(
            poetry
                .iter()
                .filter_map(|poetry| poetry.get("group")?.as_table().cloned())
                .flat_map(|groups| groups.into_iter().map(|(_, group)| group))
                .filter_map(|group| group.get("dependencies").cloned()),
        );
    for table in poetry_tables {
        if let toml::Value::Table(table) = table {
            names.extend(table.keys().cloned());
        }
    }
    names
}

/// The module paths a `go.mod` requires.
fn go_packages(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_block = false;
    for line in text.lines().map(str::trim) {
        if in_block {
            if line.starts_with(')') {
                in_block = false;
            } else if let Some(name) = line.split_whitespace().next() {
                names.push(name.to_owned());
            }
        } else if line.starts_with("require (") || line == "require(" {
            in_block = true;
        } else if let Some(rest) = line.strip_prefix("require ") {
            names.extend(rest.split_whitespace().next().map(str::to_owned));
        }
    }
    names
}

/// The package a requirement names, such as `django` in `Django>=5; python_version>"3"`.
fn requirement(line: &str) -> Option<String> {
    let line = line.trim();
    if line.starts_with('#') || line.starts_with('-') {
        return None;
    }
    let end = line
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(line.len());
    (end > 0).then(|| line[..end].replace('_', "-"))
}

/// The text between `"` or `'` quotes, in order.
fn quoted(text: &str) -> impl Iterator<Item = String> + '_ {
    let mut rest = text;
    std::iter::from_fn(move || {
        let start = rest.find(['"', '\''])?;
        let quote = rest[start..].chars().next()?;
        let after = &rest[start + 1..];
        let end = after.find(quote)?;
        rest = &after[end + 1..];
        Some(after[..end].to_owned())
    })
}

/// The text after each `start`, up to the next `"` or `<`.
fn after<'t>(text: &'t str, start: &'t str) -> impl Iterator<Item = String> + 't {
    text.match_indices(start).filter_map(move |(at, _)| {
        let rest = &text[at + start.len()..];
        let end = rest.find(['"', '<'])?;
        Some(rest[..end].trim().to_owned())
    })
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    fn write(folder: &Path, file: &str, text: &str) {
        let path = folder.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn describe(files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
        let temp = TempDir::new().unwrap();
        for (file, text) in files {
            write(temp.path(), file, text);
        }
        let paths: Vec<String> = files.iter().map(|(file, _)| (*file).to_owned()).collect();
        Stack::builtin().describe(temp.path(), &paths)
    }

    #[test]
    fn the_builtin_catalog_is_valid_and_names_each_extension_once() {
        let stack = Stack::builtin();
        let extensions: usize = stack.file.language.iter().map(|l| l.extensions.len()).sum();

        assert_eq!(stack.by_extension.len(), extensions);
        for extension in stack.file.language.iter().flat_map(|l| &l.extensions) {
            assert!(
                !extension.starts_with('.') && *extension == extension.to_lowercase(),
                "{extension} never matches: file extensions are read lowercase and without the dot"
            );
        }
        for framework in &stack.file.framework {
            assert!(
                !framework.packages.is_empty() || !framework.files.is_empty(),
                "{}",
                framework.name
            );
            if let Some(runtime) = &framework.runtime {
                assert!(
                    stack
                        .file
                        .runtime
                        .iter()
                        .any(|known| &known.name == runtime)
                );
            }
        }
    }

    #[test]
    fn languages_count_the_project_s_own_files_most_first() {
        let (languages, _) = describe(&[
            ("src/app.ts", ""),
            ("src/view.tsx", ""),
            ("src/lib.ts", ""),
            ("infra/main.tf", ""),
            ("infra/vars.tf", ""),
            ("src/app.test.ts", ""),
            ("src/types.d.ts", ""),
            ("tests/one.ts", ""),
            ("tests/two.ts", ""),
            ("examples/demo.py", ""),
            ("docs/conf.py", ""),
            (".agents/skill.py", ""),
            ("README.md", ""),
            ("package.json", "{}"),
        ]);

        assert_eq!(languages, ["TypeScript", "Terraform"]);
    }

    #[test]
    fn a_language_with_under_one_percent_of_the_files_is_left_out() {
        let mut files: Vec<(String, &str)> =
            (0..150).map(|at| (format!("src/{at}.rs"), "")).collect();
        files.push(("scripts/release.sh".to_owned(), ""));
        let files: Vec<(&str, &str)> = files
            .iter()
            .map(|(file, text)| (file.as_str(), *text))
            .collect();

        assert_eq!(describe(&files).0, ["Rust"]);
    }

    #[test]
    fn frameworks_come_from_packages_and_files_main_first_then_runtimes_without_one() {
        let (_, frameworks) = describe(&[
            (
                "apps/web/package.json",
                r#"{ "dependencies": { "react": "19", "next": "16" }, "devDependencies": { "vite": "7" } }"#,
            ),
            (
                "apps/desktop/src-tauri/Cargo.toml",
                "[dependencies]\ntauri = { version = \"2\" }\nserde = \"1\"\n",
            ),
            (
                "examples/blog/package.json",
                r#"{ "dependencies": { "nuxt": "4" } }"#,
            ),
            (
                "api/Api.csproj",
                r#"<Project Sdk="Microsoft.NET.Sdk"><ItemGroup><PackageReference Include="Serilog" /></ItemGroup></Project>"#,
            ),
            ("site/astro.config.mjs", ""),
        ]);

        assert_eq!(
            frameworks,
            ["Tauri", "Next.js", "Astro", "React", "Vite", ".NET"]
        );
    }

    #[test]
    fn a_node_project_without_a_framework_shows_node() {
        let (languages, frameworks) = describe(&[
            ("package.json", r#"{ "dependencies": { "zod": "4" } }"#),
            ("server.ts", ""),
        ]);

        assert_eq!(languages, ["TypeScript"]);
        assert_eq!(frameworks, ["Node"]);
    }

    #[test]
    fn reads_the_packages_of_each_kind_of_manifest() {
        let temp = TempDir::new().unwrap();
        let read = |file: &str, text: &str| {
            write(temp.path(), file, text);
            packages(&temp.path().join(file))
        };

        assert_eq!(
            read(
                "pyproject.toml",
                "[project]\ndependencies = [\"Django>=5\", \"psycopg[binary]\"]\n[project.optional-dependencies]\ndev = [\"pytest\"]\n[tool.poetry.dependencies]\nfastapi = \"*\"\n"
            ),
            ["django", "psycopg", "pytest", "fastapi"]
        );
        assert_eq!(
            read(
                "requirements-dev.txt",
                "# tools\nFlask==3\n-r base.txt\nstreamlit_app>=1\n"
            ),
            ["flask", "streamlit-app"]
        );
        assert_eq!(
            read(
                "go.mod",
                "module x\n\nrequire github.com/spf13/cobra v1\nrequire (\n\tgithub.com/gin-gonic/gin v1.9 // indirect\n)\n"
            ),
            ["github.com/spf13/cobra", "github.com/gin-gonic/gin"]
        );
        assert_eq!(
            read(
                "Gemfile",
                "source 'https://rubygems.org'\ngem \"rails\", \"~> 8\"\n  gem 'puma'\n"
            ),
            ["rails", "puma"]
        );
        assert_eq!(
            read(
                "App.csproj",
                "<Project Sdk=\"Microsoft.NET.Sdk.Web\">\n<PackageReference Include=\"Serilog\" Version=\"4\" />\n</Project>"
            ),
            ["serilog", "microsoft.net.sdk.web"]
        );
        assert_eq!(
            read(
                "pom.xml",
                "<dependency><groupId>org.springframework.boot</groupId><artifactId>spring-boot-starter-web</artifactId></dependency>"
            ),
            ["spring-boot-starter-web", "org.springframework.boot"]
        );
        assert_eq!(
            read(
                "build.gradle.kts",
                "plugins { id(\"com.android.application\") }\ndependencies { implementation(\"io.ktor:ktor-server-core:3\") }\n"
            ),
            [
                "com.android.application",
                "io.ktor",
                "ktor-server-core",
                "3"
            ]
        );
        assert_eq!(
            read(
                "pubspec.yaml",
                "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n  http: ^1.0\n"
            ),
            ["flutter", "http"]
        );
        assert_eq!(
            read(
                "composer.json",
                r#"{ "require": { "laravel/framework": "^11" } }"#
            ),
            ["laravel/framework"]
        );
        assert_eq!(read("package.json", "not json"), Vec::<String>::new());
    }

    #[test]
    fn a_walk_skips_named_folders_repos_inside_and_links() {
        let temp = TempDir::new().unwrap();
        for file in [
            "src/main.rs",
            "node_modules/dep/index.js",
            "inner/.git/HEAD",
            "inner/lib.go",
        ] {
            write(temp.path(), file, "");
        }
        std::os::unix::fs::symlink(temp.path().join("src"), temp.path().join("linked")).unwrap();

        let mut files = walk(temp.path(), &[NamePattern::new("node_modules")]);
        files.sort();

        assert_eq!(files, ["src/main.rs"]);
    }
}
