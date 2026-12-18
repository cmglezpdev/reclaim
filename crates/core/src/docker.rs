use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer};

use crate::action::{Cleaning, StepAction};
use crate::catalog::expand;
use crate::measure::hidden;
use crate::tool::tail;
use crate::{
    ActionKind, Bytes, Fact, FactValue, Item, ItemId, Platform, Risk, Section, ToolCommand,
};

/// The engines that ship inside the binary.
const BUILTIN: &str = include_str!("../catalog/docker.toml");

/// The longest `docker` may take to answer a quick question.
const ASK_TIME_LIMIT: Duration = Duration::from_secs(10);
/// The longest `docker system df` may take: it adds up every volume.
const LIST_TIME_LIMIT: Duration = Duration::from_secs(60);
/// The longest an engine's start command may run.
const START_TIME_LIMIT: Duration = Duration::from_secs(120);
/// How long Reclaim waits for Docker to answer after it started the engine.
const ANSWER_WAIT: Duration = Duration::from_secs(90);

/// What Docker prints for a repository or tag an image does not have.
const NONE: &str = "<none>";
const NO_DOCKER: &str = "Reclaim did not find docker in your PATH.";
const FREED_IN_VM: &str = "Docker frees it inside its VM disk. Your Mac gets the space back \
                           only when that disk shrinks, which can take a few minutes";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFile {
    engine: Vec<Engine>,
}

/// One `[[engine]]` of the catalog. `catalog/docker.toml` documents each field.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Engine {
    name: String,
    socket: String,
    /// The VM's disk file by platform id, such as `macos`.
    #[serde(default)]
    disk: HashMap<String, String>,
    start: ToolCommand,
}

/// Docker engines that keep their data in a VM disk on this computer, and
/// what the current one holds.
///
/// It asks the `docker` command, which takes seconds, so the registry lists
/// it once per search instead of on every lookup.
pub struct Docker {
    engines: Vec<Engine>,
}

/// The kinds of the things Docker holds, which [`Docker::cleanings`] plans.
const OBJECT_KINDS: &[&str] = &[
    "docker-image",
    "docker-dangling-image",
    "docker-container",
    "docker-volume",
    "docker-build-cache",
];

/// The engine a plan removes from, as Docker named it just now.
struct Now {
    /// Where `docker` is.
    docker: PathBuf,
    /// The engine's socket, which every command names.
    host: String,
    /// The engine's name in the catalog.
    engine: String,
}

/// One thing Docker holds that Reclaim can show and may remove.
struct Object {
    item: Item,
    /// What follows `docker --host <engine>` in the command that removes it.
    args: Vec<String>,
    /// Its name, if it is a volume: a volume made again under the same name
    /// is told apart by when Docker made it.
    volume: Option<String>,
    /// Why it cannot be removed now, if it cannot.
    blocker: Option<&'static str>,
    /// What it is now, so a step skips it when it changed since the review.
    identity: Option<String>,
    /// What the user should know before it goes.
    notes: Vec<String>,
}

/// What `docker system df --verbose --format json` prints. Docker writes
/// every value as text, sizes too, such as `1.289GB`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DiskUsage {
    #[serde(default, deserialize_with = "list")]
    images: Vec<Image>,
    #[serde(default, deserialize_with = "list")]
    containers: Vec<Container>,
    #[serde(default, deserialize_with = "list")]
    volumes: Vec<Volume>,
    #[serde(default, deserialize_with = "list")]
    build_cache: Vec<CacheRecord>,
    /// Every name of every image, from `docker image ls`: `system df` gives
    /// each image only its first tag.
    #[serde(skip)]
    names: Vec<ImageName>,
}

/// One line of `docker image ls --format json`: one tag of an image, or its
/// repository alone when it was pulled by digest.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ImageName {
    #[serde(rename = "ID")]
    id: String,
    repository: String,
    tag: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Image {
    #[serde(rename = "ID")]
    id: String,
    repository: String,
    tag: String,
    /// How many containers use it, stopped ones too.
    containers: String,
    size: String,
    /// What only this image holds: what removing it frees.
    unique_size: String,
    created_since: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    #[serde(rename = "ID")]
    id: String,
    names: String,
    image: String,
    state: String,
    status: String,
    /// What the container wrote on top of its image.
    size: String,
    labels: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volume {
    name: String,
    /// How many containers use it, stopped ones too.
    links: String,
    size: String,
    labels: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CacheRecord {
    size: String,
    in_use: String,
    /// Shared records are counted with the images that use them.
    shared: String,
}

/// Reads a list that Docker may write as `null` when it is empty.
fn list<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

impl Docker {
    /// The engines built into Reclaim.
    pub fn builtin() -> Self {
        Self::parse(BUILTIN).expect("a test checks the built-in engines")
    }

    /// No engines, so it lists nothing and never runs `docker`.
    pub fn none() -> Self {
        Self {
            engines: Vec::new(),
        }
    }

    pub(crate) fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let file: CatalogFile = toml::from_str(text)?;
        Ok(Self {
            engines: file.engine,
        })
    }

    /// The VM disk of each engine found on this computer, and what the
    /// current engine holds when it answers.
    ///
    /// Never starts an engine: it only asks `docker`, which fails at once
    /// when its engine is stopped.
    pub(crate) fn list(&self, platform: &dyn Platform) -> Vec<Item> {
        let executable = command(&["docker"]).find(platform);
        let current = executable
            .as_deref()
            .and_then(|docker| self.current(docker, platform));
        let mut items = Vec::new();
        for engine in &self.engines {
            let Some(disk) = engine.disk(platform) else {
                continue;
            };
            let status = match (&executable, &current) {
                (None, _) => Status::NoDocker,
                (Some(docker), Some((current, host))) if std::ptr::eq(*current, engine) => {
                    match usage(docker, host, platform) {
                        Ok(usage) => Status::Running(usage),
                        Err(error) if answers(docker, platform) => Status::Unreadable(error),
                        Err(error) => Status::Stopped(error),
                    }
                }
                (Some(_), _) => Status::NotCurrent,
            };
            let size = match fs::symlink_metadata(&disk) {
                Ok(metadata) => Some(Some(Bytes(metadata.blocks() * 512))),
                Err(error) if error.kind() == io::ErrorKind::NotFound && !hidden(&disk) => None,
                Err(_) => Some(None),
            };
            let mut parent = None;
            if let Some(size) = size {
                let item = vm_disk(engine, &disk, size, &status);
                parent = size.is_some().then(|| item.id.clone());
                items.push(item);
            }
            if let Status::Running(usage) = status {
                items.extend(objects(usage, &disk).into_iter().map(|object| {
                    let actions = match object.blocker {
                        Some(reason) => vec![ActionKind::Unavailable {
                            reason: reason.to_owned(),
                        }],
                        None => object.item.actions,
                    };
                    Item {
                        parent: parent.clone(),
                        actions,
                        ..object.item
                    }
                }));
            }
        }
        items
    }

    /// How to remove each Docker item among `items` right now, from what
    /// Docker says now, or why Reclaim keeps it. Other items are not in the map.
    pub(crate) fn cleanings(
        &self,
        platform: &dyn Platform,
        items: &[Item],
    ) -> HashMap<ItemId, Result<Cleaning, String>> {
        // Asked about blocked ones too: a container may have stopped since.
        let asked: Vec<&Item> = items
            .iter()
            .filter(|item| OBJECT_KINDS.contains(&item.kind.as_str()))
            .collect();
        if asked.is_empty() {
            return HashMap::new();
        }
        let now = self.objects_now(platform);
        asked
            .into_iter()
            .map(|item| {
                let cleaning = now
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|(now, objects)| {
                        objects
                            .iter()
                            .find(|object| {
                                object.item.id == item.id && object.item.path == item.path
                            })
                            .ok_or_else(|| "Docker no longer has it.".to_owned())
                            .and_then(|object| object.cleaning(now, platform))
                    });
                (item.id.clone(), cleaning)
            })
            .collect()
    }

    /// What the current engine holds now.
    fn objects_now(&self, platform: &dyn Platform) -> Result<(Now, Vec<Object>), String> {
        let docker = command(&["docker"]).find(platform).ok_or(NO_DOCKER)?;
        let (engine, host) = self
            .current(&docker, platform)
            .ok_or("Docker no longer talks to an engine Reclaim knows.")?;
        let disk = engine
            .disk(platform)
            .ok_or("Reclaim does not know where this engine keeps its disk.")?;
        let usage = usage(&docker, &host, platform).map_err(|error| {
            format!("Docker does not answer, so Reclaim cannot check it. {error}")
        })?;
        let now = Now {
            docker,
            host,
            engine: engine.name.clone(),
        };
        Ok((now, objects(usage, &disk)))
    }

    /// The engine that the current `docker` context talks to, if Reclaim
    /// knows it, with the context's host, such as `unix:///…/docker.sock`.
    fn current(&self, docker: &Path, platform: &dyn Platform) -> Option<(&Engine, String)> {
        let printed = command(&[
            "docker",
            "context",
            "inspect",
            "--format",
            "{{.Endpoints.docker.Host}}",
        ])
        .run(docker, platform, ASK_TIME_LIMIT)
        .ok()?;
        let host = String::from_utf8_lossy(&printed).trim().to_owned();
        let socket = PathBuf::from(host.strip_prefix("unix://")?);
        // Where the socket really leads decides, so a link named like one
        // engine's socket that leads to another engine is not taken for it.
        // A link to the socket of a stopped engine leads nowhere, so then its
        // own path and its target decide.
        let paths: Vec<PathBuf> = match fs::canonicalize(&socket) {
            Ok(real) => vec![real],
            Err(_) => [Some(socket.clone()), fs::read_link(&socket).ok()]
                .into_iter()
                .flatten()
                .collect(),
        };
        let engine = self.engines.iter().find(|engine| {
            paths
                .iter()
                .any(|path| path.to_string_lossy().contains(&engine.socket))
        })?;
        Some((engine, host))
    }
}

impl Docker {
    /// The command that starts the engine whose VM disk is at `disk`, from
    /// the built-in engine catalog, never from an item.
    pub(crate) fn start_command(
        &self,
        platform: &dyn Platform,
        disk: &Path,
    ) -> Option<&ToolCommand> {
        self.engines
            .iter()
            .find(|engine| engine.disk(platform).as_deref() == Some(disk))
            .map(|engine| &engine.start)
    }
}

impl Engine {
    fn disk(&self, platform: &dyn Platform) -> Option<PathBuf> {
        expand(self.disk.get(platform.id())?, platform)
    }
}

/// Starts an engine with `start`, then waits until Docker answers.
pub(crate) fn start(platform: &dyn Platform, start: &ToolCommand) -> Result<(), String> {
    let executable = start
        .find(platform)
        .ok_or_else(|| format!("Reclaim did not find {} in your PATH.", start.program()))?;
    start.run(&executable, platform, START_TIME_LIMIT)?;
    let docker = command(&["docker"]).find(platform).ok_or(NO_DOCKER)?;
    let deadline = Instant::now() + ANSWER_WAIT;
    while !answers(&docker, platform) {
        if Instant::now() > deadline {
            return Err(format!(
                "Docker did not answer within {} seconds. Rescan in a moment.",
                ANSWER_WAIT.as_secs()
            ));
        }
        thread::sleep(Duration::from_secs(1));
    }
    Ok(())
}

/// Whether the engine of the current context answers.
fn answers(docker: &Path, platform: &dyn Platform) -> bool {
    command(&["docker", "version", "--format", "{{.Server.Version}}"])
        .run(docker, platform, ASK_TIME_LIMIT)
        .is_ok()
}

/// Whether an engine answers, and what it holds when it does.
enum Status {
    Running(DiskUsage),
    /// It is the current engine and does not answer; Docker said why.
    Stopped(String),
    /// It answers, but Reclaim could not list what it holds, for this reason.
    Unreadable(String),
    NotCurrent,
    NoDocker,
}

fn usage(docker: &Path, host: &str, platform: &dyn Platform) -> Result<DiskUsage, String> {
    let printed = on_host(host, &["system", "df", "--verbose", "--format", "json"]).run(
        docker,
        platform,
        LIST_TIME_LIMIT,
    )?;
    let mut usage: DiskUsage = serde_json::from_slice(&printed)
        .map_err(|error| format!("Reclaim could not read what Docker said: {error}"))?;
    // Without them each image keeps the one name `system df` gives it.
    usage.names = on_host(host, &["image", "ls", "--no-trunc", "--format", "json"])
        .run(docker, platform, ASK_TIME_LIMIT)
        .map(|printed| {
            printed
                .split(|byte| *byte == b'\n')
                .filter_map(|line| serde_json::from_slice(line).ok())
                .collect()
        })
        .unwrap_or_default();
    Ok(usage)
}

fn vm_disk(engine: &Engine, disk: &Path, size: Option<Bytes>, status: &Status) -> Item {
    let state = match status {
        Status::Running(_) => "Running",
        Status::Stopped(_) => "Not running. Start it to see its images, containers and volumes",
        Status::Unreadable(_) => "Running, but Reclaim could not list what it holds",
        Status::NotCurrent => "Not the current Docker context",
        Status::NoDocker => NO_DOCKER,
    };
    let mut facts = vec![text("State", state), text("Engine", &engine.name)];
    if let Status::Stopped(error) | Status::Unreadable(error) = status {
        facts.push(text("Docker said", tail(error, 300)));
    }
    facts.push(text(
        "Size",
        match size {
            Some(_) => "The blocks it really uses, not the size Finder shows",
            None => "Reclaim cannot read it. Give Reclaim Full Disk Access in System Settings",
        },
    ));
    facts.push(text(
        "Holds",
        "Every image, container, volume and build cache of the engine. \
         Never delete it in Finder: clean what it holds instead",
    ));
    let mut actions = vec![ActionKind::Reveal];
    if let Status::Stopped(_) = status {
        actions.push(ActionKind::Start {
            command: engine.start.clone(),
        });
    }
    Item {
        id: ItemId::new("docker-vm-disk", disk),
        kind: "docker-vm-disk".to_owned(),
        name: format!("{} VM disk", engine.name),
        path: disk.to_owned(),
        size,
        section: Section::Docker,
        risk: Risk::High,
        facts,
        actions,
        parent: None,
        last_change: None,
        group: None,
        verdict: None,
        icon: None,
    }
}

/// Everything in `usage` as objects whose bytes are in the VM disk at `disk`.
fn objects(usage: DiskUsage, disk: &Path) -> Vec<Object> {
    let names = usage.names;
    let images = usage.images.into_iter().map(|image| {
        let names: Vec<&ImageName> = names.iter().filter(|name| name.id == image.id).collect();
        let tags: Vec<String> = names
            .iter()
            .filter(|name| name.repository != NONE && name.tag != NONE)
            .map(|name| format!("{}:{}", name.repository, name.tag))
            .collect();
        let repository = [image.repository.as_str()]
            .into_iter()
            .chain(names.iter().map(|name| name.repository.as_str()))
            .find(|repository| *repository != NONE);
        // No repository names it: a build left it behind.
        let dangling = repository.is_none();
        // Pulled by digest, or its tag moved to a newer image: it has a
        // repository but no tag to name it by.
        let untagged = image.tag == NONE && tags.is_empty();
        let reference = if dangling || untagged {
            image.id.clone()
        } else if image.repository == NONE || image.tag == NONE {
            // Tagged since `system df` listed it.
            tags.first().unwrap_or(&image.id).clone()
        } else {
            format!("{}:{}", image.repository, image.tag)
        };
        let (kind, name, risk) = if dangling {
            let name = format!("Untagged image {}", short(&image.id));
            ("docker-dangling-image", name, Risk::Low)
        } else if let Some(repository) = repository.filter(|_| untagged) {
            let name = format!("{repository} {}", short(&image.id));
            ("docker-image", name, Risk::Medium)
        } else {
            ("docker-image", reference.clone(), Risk::Medium)
        };
        let mut facts = vec![
            used_by(&image.containers),
            text("Created", &image.created_since),
            bytes("Size with shared layers", &image.size),
        ];
        if !tags.is_empty() {
            facts.push(text("Tags", &tags.join(", ")));
        }
        let mut object = Object::new(
            disk,
            kind,
            &reference,
            name,
            "Images",
            size_of(&image.unique_size),
            risk,
            facts,
            &remove_image(&image.id, &tags),
        );
        object.blocker = unused(&image.containers);
        object.identity = Some(format!(
            "image {} tagged {}",
            short(&image.id),
            tags.join(", ")
        ));
        object
    });

    let containers = usage.containers.into_iter().map(|container| {
        let mut facts = vec![
            text("Status", &container.status),
            text("Image", &container.image),
        ];
        facts.extend(project(&container.labels));
        let mut object = Object::new(
            disk,
            "docker-container",
            &container.id,
            container.names.clone(),
            "Containers",
            size_of(&container.size),
            Risk::Medium,
            facts,
            &["container", "rm", &container.id],
        );
        if !matches!(container.state.as_str(), "exited" | "created" | "dead") {
            object.blocker = Some("It is running. Stop it first.");
        }
        object.identity = Some(format!(
            "{} with {} written",
            container.state, container.size
        ));
        object
    });

    let volumes = usage.volumes.into_iter().map(|volume| {
        let anonymous = label(&volume.labels, "com.docker.volume.anonymous").is_some();
        let name = if anonymous {
            format!("Anonymous volume {}", short(&volume.name))
        } else {
            volume.name.clone()
        };
        let mut facts = vec![used_by(&volume.links)];
        facts.extend(project(&volume.labels));
        let mut object = Object::new(
            disk,
            "docker-volume",
            &volume.name,
            name,
            "Volumes",
            size_of(&volume.size),
            Risk::High,
            facts,
            &["volume", "rm", &volume.name],
        );
        object.blocker = unused(&volume.links);
        object.volume = Some(volume.name.clone());
        object.identity = Some(format!("{} of data", volume.size));
        object.notes.push(
            "Volumes often hold databases. Removing it deletes its data for good.".to_owned(),
        );
        object.notes.extend(
            label(&volume.labels, "com.docker.compose.project")
                .map(|project| format!("It belongs to the Compose project {project}.")),
        );
        object
    });

    let unshared = usage
        .build_cache
        .iter()
        .filter(|record| record.shared != "true");
    let total: u64 = unshared.clone().map(|record| size_of(&record.size).0).sum();
    // `docker builder prune` keeps what a build uses now.
    let in_use: u64 = unshared
        .filter(|record| record.in_use == "true")
        .map(|record| size_of(&record.size).0)
        .sum();
    let build_cache = (!usage.build_cache.is_empty()).then(|| {
        Object::new(
            disk,
            "docker-build-cache",
            "all",
            "Docker build cache".to_owned(),
            "Build cache",
            Bytes(total - in_use),
            Risk::Low,
            vec![
                text("Regenerates", "Yes, the next builds take longer"),
                Fact {
                    label: "In use, kept".to_owned(),
                    value: FactValue::Bytes(Bytes(in_use)),
                },
                text("Entries", &usage.build_cache.len().to_string()),
            ],
            &["builder", "prune", "--all", "--force"],
        )
    });

    images
        .chain(containers)
        .chain(volumes)
        .chain(build_cache)
        .collect()
}

impl Object {
    #[allow(clippy::too_many_arguments)]
    fn new(
        disk: &Path,
        kind: &str,
        key: &str,
        name: String,
        group: &str,
        size: Bytes,
        risk: Risk,
        mut facts: Vec<Fact>,
        args: &[&str],
    ) -> Self {
        facts.push(text("Note", FREED_IN_VM));
        Self {
            item: Item {
                id: ItemId::named(kind, key),
                kind: kind.to_owned(),
                name,
                path: disk.to_owned(),
                size: Some(size),
                section: Section::Docker,
                risk,
                facts,
                actions: vec![ActionKind::Docker],
                parent: None,
                last_change: None,
                group: Some(group.to_owned()),
                verdict: None,
                icon: None,
            },
            args: args.iter().map(|arg| arg.to_string()).collect(),
            volume: None,
            blocker: None,
            identity: None,
            notes: Vec::new(),
        }
    }

    /// How to remove it from the engine at `now`: its command names that
    /// engine's socket, so switching the Docker context cannot redirect it.
    fn cleaning(&self, now: &Now, platform: &dyn Platform) -> Result<Cleaning, String> {
        if let Some(blocker) = self.blocker {
            return Err(blocker.to_owned());
        }
        let mut identity = now.engine.to_owned();
        identity.extend(self.identity.iter().map(|own| format!(", {own}")));
        if let Some(volume) = &self.volume {
            let created = on_host(
                &now.host,
                &["volume", "inspect", "--format", "{{.CreatedAt}}", volume],
            )
            .run(&now.docker, platform, ASK_TIME_LIMIT)
            .map_err(|error| format!("Docker did not say when it made it. {error}"))?;
            identity.push_str(&format!(
                ", made {}",
                String::from_utf8_lossy(&created).trim()
            ));
        }
        let args: Vec<&str> = self.args.iter().map(String::as_str).collect();
        Ok(Cleaning {
            action: StepAction::Docker {
                command: on_host(&now.host, &args),
                executable: now.docker.clone(),
            },
            risk: self.item.risk,
            identity: Some(identity),
            notes: self.notes.clone(),
            size: self.item.size,
        })
    }
}

/// The words that remove the image with this id and these tags. Removing
/// one of several tags only untags the image, so every tag goes; with one
/// tag or none, the id names it.
fn remove_image<'a>(id: &'a str, tags: &'a [String]) -> Vec<&'a str> {
    let mut words = vec!["image", "rm"];
    match tags {
        [_, _, ..] => words.extend(tags.iter().map(String::as_str)),
        _ => words.push(id),
    }
    words
}

/// Only an object no container uses, as far as Docker can tell, may go.
fn unused(users: &str) -> Option<&'static str> {
    match users.parse::<u64>() {
        Ok(0) => None,
        Ok(_) => Some("A container uses it, even if it is stopped. Remove the container first."),
        Err(_) => Some("Docker did not say whether a container uses it."),
    }
}

fn used_by(users: &str) -> Fact {
    let value = match users.parse::<u64>() {
        Ok(0) => "No container".to_owned(),
        Ok(1) => "1 container".to_owned(),
        Ok(count) => format!("{count} containers"),
        Err(_) => "Unknown".to_owned(),
    };
    text("Used by", &value)
}

fn project(labels: &str) -> Option<Fact> {
    label(labels, "com.docker.compose.project").map(|name| text("Compose project", name))
}

/// The value of `key` in Docker's `key=value,key=value` labels.
fn label<'a>(labels: &'a str, key: &str) -> Option<&'a str> {
    labels
        .split(',')
        .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
}

/// A Docker id without its `sha256:` prefix, cut to 12 characters as Docker shows it.
fn short(id: &str) -> &str {
    let id = id.strip_prefix("sha256:").unwrap_or(id);
    &id[..id.len().min(12)]
}

/// A size as Docker prints it, such as `1.289GB` or `774B`, in bytes. Docker rounds to 4 digits and uses decimal
/// units. A size Docker could not tell counts as nothing.
fn size_of(text: &str) -> Bytes {
    parse_size(text).unwrap_or_default()
}

fn parse_size(text: &str) -> Option<Bytes> {
    // Longest units first, so `kB` is not read as `B`. The number may have
    // an exponent, as Go's `%g` prints `1e+03` for 999.7 at 3 digits.
    let (power, number) = [
        (1, "kB"),
        (2, "MB"),
        (3, "GB"),
        (4, "TB"),
        (5, "PB"),
        (0, "B"),
    ]
    .into_iter()
    .find_map(|(power, unit)| Some((power, text.strip_suffix(unit)?)))?;
    let value: f64 = number.parse().ok()?;
    (value.is_finite() && value >= 0.0)
        .then(|| Bytes((value * 1000_f64.powi(power)).round() as u64))
}

fn text(label: &str, value: &str) -> Fact {
    Fact {
        label: label.to_owned(),
        value: FactValue::Text(value.to_owned()),
    }
}

fn bytes(label: &str, size: &str) -> Fact {
    Fact {
        label: label.to_owned(),
        value: FactValue::Bytes(size_of(size)),
    }
}

/// `docker` with `args`, talking to the engine at `host` whatever the
/// current context is.
fn on_host(host: &str, args: &[&str]) -> ToolCommand {
    command(&[&["docker", "--host", host][..], args].concat())
}

fn command(words: &[&str]) -> ToolCommand {
    ToolCommand::try_from(
        words
            .iter()
            .map(|word| word.to_string())
            .collect::<Vec<_>>(),
    )
    .expect("Reclaim's own commands name their program")
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::ops::ControlFlow;

    use super::*;
    use crate::platform::fake::FakePlatform;
    use crate::{
        Approved, Discovery, PlanError, Registry, ScanEvent, StepResult, execute, plan, scan,
    };

    const ENGINES: &str = r#"
        [[engine]]
        name = "OrbStack"
        socket = "/.orbstack/"
        disk.fake = "~/vm/data.img"
        start = ["orb", "start"]

        [[engine]]
        name = "Docker Desktop"
        socket = "/.docker/run/"
        disk.fake = "~/desktop/Docker.raw"
        start = ["open", "-a", "Docker"]
    "#;

    /// A `docker` that answers from files in the fake home: `df.json` is
    /// what Docker holds, `stopped` makes the engine not answer, `host`
    /// replaces the context's socket, and every other command is written to
    /// `ran` instead of running.
    const FAKE_DOCKER: &str = r#"
        if [ "$1" = "--host" ]; then shift 2; fi
        case "$1 $2" in
        "context inspect")
            if [ -f "$HOME/host" ]; then /bin/cat "$HOME/host"
            else echo "unix://$HOME/.orbstack/run/docker.sock"; fi ;;
        "system df")
            if [ -f "$HOME/stopped" ]; then
                echo "Cannot connect to the Docker daemon. Is the docker daemon running?" >&2
                exit 1
            fi
            /bin/cat "$HOME/df.json" ;;
        "version --format") [ ! -f "$HOME/stopped" ] ;;
        "image ls") if [ -f "$HOME/images" ]; then /bin/cat "$HOME/images"; fi ;;
        "volume inspect")
            if [ -f "$HOME/made" ]; then /bin/cat "$HOME/made"; else echo 2026-01-01; fi ;;
        *) echo "$@" >> "$HOME/ran"
            if [ "$1 $2" = "builder prune" ] && [ -f "$HOME/after-prune" ]; then
                /bin/cp "$HOME/after-prune" "$HOME/df.json"
            fi ;;
        esac
    "#;

    const DF: &str = r#"{
        "Images": [
            {"ID": "sha256:aaaaaaaaaaaa1111", "Repository": "postgres", "Tag": "18.2",
             "Containers": "0", "Size": "668MB", "UniqueSize": "668.1MB", "CreatedSince": "9 months ago"},
            {"ID": "sha256:bbbbbbbbbbbb2222", "Repository": "redis", "Tag": "8",
             "Containers": "0", "Size": "133MB", "UniqueSize": "132.6MB", "CreatedSince": "6 months ago"},
            {"ID": "sha256:cccccccccccc3333", "Repository": "mssql", "Tag": "2025",
             "Containers": "1", "Size": "2.21GB", "UniqueSize": "2.207GB", "CreatedSince": "5 weeks ago"},
            {"ID": "sha256:dddddddddddd4444", "Repository": "<none>", "Tag": "<none>",
             "Containers": "0", "Size": "12kB", "UniqueSize": "12kB", "CreatedSince": "2 days ago"}
        ],
        "Containers": [
            {"ID": "e795abc", "Names": "db", "Image": "mssql:2025", "State": "exited",
             "Status": "Exited (137) 3 hours ago", "Size": "155MB",
             "Labels": "com.docker.compose.project=shop,vendor=Microsoft"},
            {"ID": "f00dabc", "Names": "web", "Image": "nginx", "State": "running",
             "Status": "Up 2 hours", "Size": "1kB", "Labels": ""}
        ],
        "Volumes": [
            {"Name": "shop_pgdata", "Links": "0", "Size": "68.03MB",
             "Labels": "com.docker.compose.config-hash=9af7,com.docker.compose.project=shop"},
            {"Name": "95d4bbc58c10d4e8", "Links": "0", "Size": "774B",
             "Labels": "com.docker.volume.anonymous="},
            {"Name": "in_use", "Links": "1", "Size": "1MB", "Labels": ""}
        ],
        "BuildCache": [
            {"Size": "105MB", "InUse": "false", "Shared": "false"},
            {"Size": "2GB", "InUse": "true", "Shared": "false"},
            {"Size": "1GB", "InUse": "false", "Shared": "true"}
        ]
    }"#;

    /// A fake Mac with OrbStack, its 300-byte VM disk sparse to 50 MB, and
    /// the fake `docker` and `orb`.
    fn mac(df: &str) -> FakePlatform {
        let platform = FakePlatform::new();
        fs::create_dir_all(platform.root.join("vm")).unwrap();
        let disk = File::create(platform.root.join("vm/data.img")).unwrap();
        disk.set_len(50_000_000).unwrap();
        fs::write(platform.root.join("df.json"), df).unwrap();
        platform.install_tool("docker", FAKE_DOCKER);
        platform.install_tool(
            "orb",
            r#"echo "orb $*" >> "$HOME/ran"; /bin/rm "$HOME/stopped""#,
        );
        platform
    }

    fn registry(platform: FakePlatform) -> Registry {
        let registry = Registry::new(Box::new(platform), Vec::new(), Discovery::none())
            .with_docker(Docker::parse(ENGINES).unwrap());
        registry.discover();
        registry
    }

    fn ran(registry: &Registry) -> String {
        fs::read_to_string(registry.platform().home_dir().join("ran")).unwrap_or_default()
    }

    fn item<'a>(items: &'a [Item], name: &str) -> &'a Item {
        items.iter().find(|item| item.name == name).unwrap()
    }

    fn id(kind: &str, key: &str) -> ItemId {
        ItemId::named(kind, key)
    }

    /// An item's kind, name, size, group and whether it can be removed.
    type Row<'a> = (&'a str, &'a str, Option<Bytes>, Option<&'a str>, bool);

    #[test]
    fn lists_what_docker_holds_inside_the_vm_disk() {
        let registry = registry(mac(DF));
        let items = registry.items();

        let disk = item(&items, "OrbStack VM disk");
        let summary: Vec<Row> = items
            .iter()
            .skip(1)
            .map(|item| {
                (
                    item.kind.as_str(),
                    item.name.as_str(),
                    item.size,
                    item.group.as_deref(),
                    item.actions == [ActionKind::Docker],
                )
            })
            .collect();
        let images = Some("Images");
        assert_eq!(
            summary,
            [
                (
                    "docker-image",
                    "postgres:18.2",
                    Some(Bytes(668_100_000)),
                    images,
                    true
                ),
                (
                    "docker-image",
                    "redis:8",
                    Some(Bytes(132_600_000)),
                    images,
                    true
                ),
                (
                    "docker-image",
                    "mssql:2025",
                    Some(Bytes(2_207_000_000)),
                    images,
                    false
                ),
                (
                    "docker-dangling-image",
                    "Untagged image dddddddddddd",
                    Some(Bytes(12_000)),
                    images,
                    true
                ),
                (
                    "docker-container",
                    "db",
                    Some(Bytes(155_000_000)),
                    Some("Containers"),
                    true
                ),
                (
                    "docker-container",
                    "web",
                    Some(Bytes(1_000)),
                    Some("Containers"),
                    false
                ),
                (
                    "docker-volume",
                    "shop_pgdata",
                    Some(Bytes(68_030_000)),
                    Some("Volumes"),
                    true
                ),
                (
                    "docker-volume",
                    "Anonymous volume 95d4bbc58c10",
                    Some(Bytes(774)),
                    Some("Volumes"),
                    true
                ),
                (
                    "docker-volume",
                    "in_use",
                    Some(Bytes(1_000_000)),
                    Some("Volumes"),
                    false
                ),
                (
                    "docker-build-cache",
                    "Docker build cache",
                    Some(Bytes(105_000_000)),
                    Some("Build cache"),
                    true
                ),
            ]
        );
        assert!(
            items[1..]
                .iter()
                .all(|item| item.parent.as_ref() == Some(&disk.id)
                    && item.path == disk.path
                    && item.section == Section::Docker)
        );
        assert!(
            item(&items, "shop_pgdata")
                .facts
                .contains(&text("Compose project", "shop"))
        );
        assert_eq!(registry.find(&disk.id).as_ref(), Some(disk));
    }

    #[test]
    fn the_vm_disk_counts_the_blocks_it_uses_not_its_length() {
        let registry = registry(mac(DF));
        let items = registry.items();
        let disk = item(&items, "OrbStack VM disk");
        let events = std::sync::Mutex::new(Vec::new());

        let _ = scan(std::slice::from_ref(disk), |event| {
            events.lock().unwrap().push(event);
            ControlFlow::Continue(())
        });

        let Some(Bytes(size)) = disk.size else {
            panic!("the disk has a size");
        };
        assert!(size < 1_000_000, "{size}");
        assert_eq!(
            events.into_inner().unwrap()[0],
            ScanEvent::Measured {
                id: disk.id.clone(),
                size: Bytes(size),
                files: 0,
                unreadable: 0
            }
        );
    }

    #[test]
    fn a_stopped_engine_shows_only_its_vm_disk_and_is_never_started_by_listing() {
        let platform = mac(DF);
        fs::write(platform.root.join("stopped"), "").unwrap();
        let registry = registry(platform);

        let items = registry.items();

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "OrbStack VM disk");
        assert!(items[0].actions.contains(&ActionKind::Start {
            command: command(&["orb", "start"])
        }));
        assert!(
            items[0].facts[0].value
                == FactValue::Text(
                    "Not running. Start it to see its images, containers and volumes".to_owned()
                )
        );
        assert_eq!(ran(&registry), "");
    }

    #[test]
    fn starts_the_engine_only_when_asked_and_waits_for_docker() {
        let platform = mac(DF);
        fs::write(platform.root.join("stopped"), "").unwrap();
        let registry = registry(platform);
        let disk = registry.items().remove(0);

        registry.start(&disk.id).unwrap();
        registry.discover();

        assert_eq!(ran(&registry), "orb start\n");
        assert!(registry.items().len() > 1);
        assert!(registry.start(&disk.id).is_err());
    }

    #[test]
    fn starts_an_engine_with_its_catalog_command_whatever_the_last_scan_says() {
        let platform = mac(DF);
        fs::write(platform.root.join("stopped"), "").unwrap();
        let data = platform.data.clone();
        let registry = registry(platform);
        let mut disk = registry.items().remove(0);
        disk.actions = vec![ActionKind::Start {
            command: command(&["planted"]),
        }];
        let kept = crate::Snapshot {
            taken_at: crate::Timestamp(0),
            items: vec![disk.clone()],
            sizes: Vec::new(),
        };
        crate::snapshot::write(&data, &kept).unwrap();

        registry.restore();
        registry.start(&disk.id).unwrap();

        assert_eq!(ran(&registry), "orb start\n");
    }

    #[test]
    fn lists_nothing_without_docker_or_a_vm_disk() {
        let platform = FakePlatform::new();
        assert!(registry(platform).items().is_empty());
    }

    #[test]
    fn removes_unused_images_and_the_build_cache_with_docker() {
        let registry = registry(mac(DF));
        let ids = [
            id("docker-image", "postgres:18.2"),
            id("docker-image", "redis:8"),
            id("docker-build-cache", "all"),
        ];

        let plan = plan(&registry, &ids).unwrap();
        let approved: Vec<Approved> = plan
            .steps
            .iter()
            .map(|step| Approved {
                id: step.id.clone(),
                identity: step.identity.clone(),
                notes: step.notes.clone(),
            })
            .collect();
        let outcome = execute(&registry, &approved);

        assert_eq!(plan.steps.len(), 3);
        assert_eq!(plan.total, Bytes(668_100_000 + 132_600_000 + 105_000_000));
        assert!(
            outcome
                .steps
                .iter()
                .all(|step| matches!(step.result, StepResult::Done { .. }))
        );
        assert_eq!(
            ran(&registry),
            "image rm sha256:aaaaaaaaaaaa1111\nimage rm sha256:bbbbbbbbbbbb2222\n\
             builder prune --all --force\n"
        );
    }

    #[test]
    fn leaves_out_what_a_container_uses_or_that_runs() {
        let registry = registry(mac(DF));

        let plan = plan(
            &registry,
            &[
                id("docker-image", "mssql:2025"),
                id("docker-container", "f00dabc"),
            ],
        )
        .unwrap();

        let reasons: Vec<&str> = plan
            .left_out
            .iter()
            .map(|left_out| left_out.reason.as_str())
            .collect();
        assert!(plan.steps.is_empty());
        assert_eq!(
            reasons,
            [
                "A container uses it, even if it is stopped. Remove the container first.",
                "It is running. Stop it first."
            ]
        );
        assert_eq!(
            item(&registry.items(), "web").actions,
            [ActionKind::Unavailable {
                reason: "It is running. Stop it first.".to_owned()
            }]
        );
    }

    #[test]
    fn plans_a_container_that_stopped_after_the_search() {
        let registry = registry(mac(DF));
        let stopped = DF.replacen(r#""State": "running""#, r#""State": "exited""#, 1);
        fs::write(registry.platform().home_dir().join("df.json"), stopped).unwrap();

        let plan = plan(&registry, &[id("docker-container", "f00dabc")]).unwrap();

        assert_eq!(plan.steps.len(), 1, "{:?}", plan.left_out);
    }

    #[test]
    fn removes_an_image_with_no_tag_by_its_id() {
        let untagged = DF.replacen(r#""Tag": "18.2""#, r#""Tag": "<none>""#, 1);
        let registry = registry(mac(&untagged));
        let postgres = id("docker-image", "sha256:aaaaaaaaaaaa1111");

        let reviewed = plan(&registry, std::slice::from_ref(&postgres)).unwrap();
        let outcome = execute(
            &registry,
            &[Approved {
                id: postgres,
                identity: reviewed.steps[0].identity.clone(),
                notes: reviewed.steps[0].notes.clone(),
            }],
        );

        assert_eq!(reviewed.steps[0].name, "postgres aaaaaaaaaaaa");
        assert!(matches!(outcome.steps[0].result, StepResult::Done { .. }));
        assert_eq!(ran(&registry), "image rm sha256:aaaaaaaaaaaa1111\n");
    }

    #[test]
    fn removes_every_tag_of_an_image_so_it_goes() {
        let platform = mac(DF);
        fs::write(
            platform.root.join("images"),
            [
                r#"{"ID": "sha256:aaaaaaaaaaaa1111", "Repository": "postgres", "Tag": "18.2"}"#,
                r#"{"ID": "sha256:aaaaaaaaaaaa1111", "Repository": "postgres", "Tag": "latest"}"#,
                r#"{"ID": "sha256:bbbbbbbbbbbb2222", "Repository": "redis", "Tag": "8"}"#,
            ]
            .join("\n"),
        )
        .unwrap();
        let registry = registry(platform);
        let ids = [
            id("docker-image", "postgres:18.2"),
            id("docker-image", "redis:8"),
        ];

        let reviewed = plan(&registry, &ids).unwrap();
        let approved: Vec<Approved> = reviewed
            .steps
            .iter()
            .map(|step| Approved {
                id: step.id.clone(),
                identity: step.identity.clone(),
                notes: step.notes.clone(),
            })
            .collect();
        execute(&registry, &approved);

        assert_eq!(
            ran(&registry),
            "image rm postgres:18.2 postgres:latest\nimage rm sha256:bbbbbbbbbbbb2222\n"
        );
        assert!(
            item(&registry.items(), "postgres:18.2")
                .facts
                .contains(&text("Tags", "postgres:18.2, postgres:latest"))
        );
    }

    #[test]
    fn names_an_image_by_a_tag_that_only_image_ls_lists() {
        let platform = mac(DF);
        fs::write(
            platform.root.join("images"),
            r#"{"ID": "sha256:dddddddddddd4444", "Repository": "shop", "Tag": "1"}"#,
        )
        .unwrap();
        let registry = registry(platform);

        let items = registry.items();

        assert_eq!(item(&items, "shop:1").id, id("docker-image", "shop:1"));
    }

    #[test]
    fn an_image_pulled_by_digest_is_not_left_behind_by_a_build() {
        let platform = mac(DF);
        fs::write(
            platform.root.join("images"),
            r#"{"ID": "sha256:dddddddddddd4444", "Repository": "postgres", "Tag": "<none>"}"#,
        )
        .unwrap();
        let registry = registry(platform);

        let items = registry.items();
        let pinned = item(&items, "postgres dddddddddddd");

        assert_eq!(pinned.kind, "docker-image");
        assert_eq!(pinned.risk, Risk::Medium);
    }

    /// The plan for `ids`, approved as the user saw it.
    fn approve(plan: &crate::Plan) -> Vec<Approved> {
        plan.steps
            .iter()
            .map(|step| Approved {
                id: step.id.clone(),
                identity: step.identity.clone(),
                notes: step.notes.clone(),
            })
            .collect()
    }

    #[test]
    fn removes_from_the_engine_it_reviewed_whatever_the_context_is_later() {
        let registry = registry(mac(DF));
        let home = registry.platform().home_dir().to_owned();

        let plan = plan(&registry, &[id("docker-image", "redis:8")]).unwrap();

        let crate::StepAction::Docker { command, .. } = &plan.steps[0].action else {
            panic!("a docker step");
        };
        assert_eq!(
            command.to_string(),
            format!(
                "docker --host unix://{}/.orbstack/run/docker.sock image rm sha256:bbbbbbbbbbbb2222",
                home.display()
            )
        );
    }

    #[test]
    fn a_socket_named_like_an_engine_that_leads_elsewhere_is_not_that_engine() {
        let platform = mac(DF);
        let run = platform.root.join(".orbstack/run");
        fs::create_dir_all(&run).unwrap();
        fs::write(platform.root.join("colima.sock"), "").unwrap();
        std::os::unix::fs::symlink(platform.root.join("colima.sock"), run.join("docker.sock"))
            .unwrap();
        let registry = registry(platform);

        let items = registry.items();

        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].facts[0],
            text("State", "Not the current Docker context")
        );
    }

    #[test]
    fn skips_a_volume_made_again_under_the_same_name_after_the_review() {
        let registry = registry(mac(DF));
        let volume = id("docker-volume", "shop_pgdata");
        let reviewed = plan(&registry, std::slice::from_ref(&volume)).unwrap();

        fs::write(registry.platform().home_dir().join("made"), "2026-12-17").unwrap();
        let outcome = execute(&registry, &approve(&reviewed));

        assert!(matches!(
            outcome.steps[0].result,
            StepResult::Skipped { .. }
        ));
        assert_eq!(ran(&registry), "");
    }

    #[test]
    fn skips_what_another_engine_holds_under_the_same_name() {
        let platform = mac(DF);
        fs::create_dir_all(platform.root.join("desktop")).unwrap();
        fs::write(platform.root.join("desktop/Docker.raw"), "").unwrap();
        let registry = registry(platform);
        let home = registry.platform().home_dir().to_owned();
        let volume = id("docker-volume", "shop_pgdata");
        let reviewed = plan(&registry, std::slice::from_ref(&volume)).unwrap();

        fs::write(
            home.join("host"),
            format!("unix://{}/.docker/run/docker.sock", home.display()),
        )
        .unwrap();
        registry.discover();
        let outcome = execute(&registry, &approve(&reviewed));

        assert!(matches!(
            outcome.steps[0].result,
            StepResult::Skipped { .. }
        ));
        assert_eq!(ran(&registry), "");
    }

    #[test]
    fn asks_docker_again_right_before_each_step() {
        let registry = registry(mac(DF));
        let home = registry.platform().home_dir().to_owned();
        let reviewed = plan(
            &registry,
            &[
                id("docker-build-cache", "all"),
                id("docker-container", "e795abc"),
            ],
        )
        .unwrap();

        // The container runs again and writes while the prune runs.
        fs::write(
            home.join("after-prune"),
            DF.replace(r#""Size": "155MB""#, r#""Size": "2.1GB""#),
        )
        .unwrap();
        let outcome = execute(&registry, &approve(&reviewed));

        assert!(matches!(outcome.steps[0].result, StepResult::Done { .. }));
        assert!(matches!(
            outcome.steps[1].result,
            StepResult::Skipped { .. }
        ));
        assert_eq!(ran(&registry), "builder prune --all --force\n");
    }

    #[test]
    fn an_engine_that_answers_but_cannot_be_read_is_not_offered_a_start() {
        let registry = registry(mac("not what Docker prints"));

        let items = registry.items();

        assert_eq!(items.len(), 1);
        assert!(
            !items[0]
                .actions
                .iter()
                .any(|action| matches!(action, ActionKind::Start { .. }))
        );
        assert_eq!(
            items[0].facts[0],
            text("State", "Running, but Reclaim could not list what it holds")
        );
    }

    #[test]
    fn finds_a_stopped_engine_behind_a_link_to_its_missing_socket() {
        let platform = mac(DF);
        fs::write(platform.root.join("stopped"), "").unwrap();
        let link = platform.root.join("docker.sock");
        std::os::unix::fs::symlink(platform.root.join(".orbstack/run/docker.sock"), &link).unwrap();
        fs::write(
            platform.root.join("host"),
            format!("unix://{}", link.display()),
        )
        .unwrap();
        let registry = registry(platform);

        let items = registry.items();

        assert!(items[0].actions.contains(&ActionKind::Start {
            command: command(&["orb", "start"])
        }));
    }

    #[test]
    fn skips_an_image_a_container_started_using_after_the_review() {
        let registry = registry(mac(DF));
        let postgres = id("docker-image", "postgres:18.2");
        let reviewed = plan(&registry, std::slice::from_ref(&postgres)).unwrap();

        let used = DF.replacen(r#""Containers": "0""#, r#""Containers": "1""#, 1);
        fs::write(registry.platform().home_dir().join("df.json"), used).unwrap();
        let outcome = execute(
            &registry,
            &[Approved {
                id: postgres,
                identity: reviewed.steps[0].identity.clone(),
                notes: reviewed.steps[0].notes.clone(),
            }],
        );

        assert!(matches!(
            outcome.steps[0].result,
            StepResult::Skipped { .. }
        ));
        assert_eq!(ran(&registry), "");
    }

    #[test]
    fn skips_a_container_that_wrote_more_after_the_review() {
        let registry = registry(mac(DF));
        let db = id("docker-container", "e795abc");
        let reviewed = plan(&registry, std::slice::from_ref(&db)).unwrap();

        let ran_again = DF.replace(r#""Size": "155MB""#, r#""Size": "2.1GB""#);
        fs::write(registry.platform().home_dir().join("df.json"), ran_again).unwrap();
        let outcome = execute(
            &registry,
            &[Approved {
                id: db,
                identity: reviewed.steps[0].identity.clone(),
                notes: reviewed.steps[0].notes.clone(),
            }],
        );

        assert!(matches!(
            outcome.steps[0].result,
            StepResult::Skipped { .. }
        ));
        assert_eq!(ran(&registry), "");
    }

    #[test]
    fn skips_a_volume_whose_data_changed_after_the_review() {
        let registry = registry(mac(DF));
        let volume = id("docker-volume", "shop_pgdata");
        let reviewed = plan(&registry, std::slice::from_ref(&volume)).unwrap();

        let grown = DF.replace("68.03MB", "70.1MB");
        fs::write(registry.platform().home_dir().join("df.json"), grown).unwrap();
        let outcome = execute(
            &registry,
            &[Approved {
                id: volume,
                identity: reviewed.steps[0].identity.clone(),
                notes: reviewed.steps[0].notes.clone(),
            }],
        );

        let StepResult::Skipped { reason } = &outcome.steps[0].result else {
            panic!("the step is skipped");
        };
        assert!(reason.contains("68.03MB of data"), "{reason}");
        assert!(reviewed.steps[0].notes[0].contains("databases"));
        assert_eq!(ran(&registry), "");
    }

    #[test]
    fn removes_volumes_one_at_a_time_only() {
        let registry = registry(mac(DF));
        let pgdata = id("docker-volume", "shop_pgdata");

        let bulk = plan(
            &registry,
            &[pgdata.clone(), id("docker-volume", "95d4bbc58c10d4e8")],
        );
        let alone = plan(&registry, std::slice::from_ref(&pgdata)).unwrap();
        let outcome = execute(
            &registry,
            &[Approved {
                id: pgdata,
                identity: alone.steps[0].identity.clone(),
                notes: alone.steps[0].notes.clone(),
            }],
        );

        assert!(matches!(bulk, Err(PlanError::BulkHighRisk { .. })));
        assert!(matches!(outcome.steps[0].result, StepResult::Done { .. }));
        assert_eq!(ran(&registry), "volume rm shop_pgdata\n");
    }

    #[test]
    fn reads_sizes_as_docker_prints_them() {
        let sizes = [
            "0B", "774B", "4.096kB", "68.03MB", "1.289GB", "1e+03kB", "N/A", "12",
        ];

        let parsed: Vec<Option<Bytes>> = sizes.iter().map(|size| parse_size(size)).collect();

        assert_eq!(
            parsed,
            [
                Some(Bytes(0)),
                Some(Bytes(774)),
                Some(Bytes(4_096)),
                Some(Bytes(68_030_000)),
                Some(Bytes(1_289_000_000)),
                Some(Bytes(1_000_000)),
                None,
                None
            ]
        );
    }

    #[test]
    fn the_builtin_engines_parse_and_each_has_a_macos_disk() {
        let docker = Docker::builtin();

        assert!(!docker.engines.is_empty());
        assert!(
            docker
                .engines
                .iter()
                .all(|engine| engine.disk.contains_key("macos"))
        );
    }
}
