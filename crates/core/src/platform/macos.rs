use std::collections::HashMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use super::{OpenFile, Platform, PlatformError};
use crate::{Bytes, process};

/// The app's bundle identifier, which names its folder in Application Support.
const APP_ID: &str = "io.github.cmglezpdev.reclaim";

/// The longest `lsof` may run before Reclaim gives up on it.
const LSOF_TIME_LIMIT: Duration = Duration::from_secs(10);

/// The longest the user's login shell may take to report its environment.
const SHELL_TIME_LIMIT: Duration = Duration::from_secs(10);

/// Printed right before the shell's environment, to skip what its startup files print.
const ENV_MARKER: &[u8] = b"__RECLAIM_ENV__";

/// Where installers put tools on a Mac, searched after the shell's `PATH`.
/// `~/` means the home folder.
const TOOL_DIRS: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/usr/local/share/dotnet",
    "/usr/local/go/bin",
    "~/.cargo/bin",
    "~/.local/bin",
    "~/Library/pnpm",
    "~/Library/pnpm/bin",
    "~/go/bin",
];

pub struct MacOs {
    home: PathBuf,
    cache: PathBuf,
    temp: PathBuf,
    data: PathBuf,
    user_env: OnceLock<HashMap<OsString, OsString>>,
}

impl MacOs {
    pub fn new() -> Result<Self, PlatformError> {
        let home = std::env::home_dir().ok_or(PlatformError::HomeNotFound)?;
        Ok(Self::at(&home))
    }

    /// The platform for a user whose home is `home`.
    ///
    /// Folders are kept at their real location, with links and letter case
    /// resolved, so the paths of items match what the safety checks resolve.
    fn at(home: &Path) -> Self {
        let home = real(home);
        Self {
            cache: real(&home.join("Library/Caches")),
            temp: real(&std::env::temp_dir()),
            data: home.join("Library/Application Support").join(APP_ID),
            home,
            user_env: OnceLock::new(),
        }
    }
}

/// The real location of `path`, or `path` itself when it cannot be resolved.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

impl Platform for MacOs {
    fn id(&self) -> &'static str {
        "macos"
    }

    fn home_dir(&self) -> &Path {
        &self.home
    }

    fn cache_dir(&self) -> &Path {
        &self.cache
    }

    fn temp_dir(&self) -> &Path {
        &self.temp
    }

    fn data_dir(&self) -> &Path {
        &self.data
    }

    fn free_space(&self, path: &Path) -> io::Result<Bytes> {
        let stats = rustix::fs::statfs(path)?;
        Ok(Bytes(stats.f_bavail * u64::from(stats.f_bsize)))
    }

    /// Lists the files other processes have open, with `lsof`, which sees only
    /// the user's own processes. Reclaim's own files, such as the folders a
    /// running scan holds open, are left out.
    fn open_files(&self) -> io::Result<Vec<OpenFile>> {
        lsof(&[])
    }

    /// Lists the working folders of other processes, with `lsof`, the same way.
    fn working_folders(&self) -> io::Result<Vec<OpenFile>> {
        lsof(&["-a", "-d", "cwd"])
    }

    /// Asks the user's login shell for its environment the first time, since
    /// an app opened from the Finder gets only a minimal `PATH`.
    ///
    /// Falls back to this process's environment if the shell fails, and adds
    /// the folders where installers put tools to the end of `PATH` either way.
    fn user_env(&self) -> &HashMap<OsString, OsString> {
        self.user_env.get_or_init(|| {
            let shell = env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
            let mut vars = shell_env(&shell).unwrap_or_else(|| env::vars_os().collect());
            let mut path: Vec<PathBuf> = vars
                .get(OsStr::new("PATH"))
                .map(|path| env::split_paths(path).collect())
                .unwrap_or_default();
            for dir in TOOL_DIRS {
                let dir = match dir.strip_prefix("~/") {
                    Some(rest) => self.home.join(rest),
                    None => PathBuf::from(dir),
                };
                if !path.contains(&dir) {
                    path.push(dir);
                }
            }
            if let Ok(path) = env::join_paths(path) {
                vars.insert("PATH".into(), path);
            }
            vars
        })
    }
}

/// The files `lsof` lists with these extra arguments, leaving out Reclaim's
/// own. A fork of Reclaim that has not yet run its program holds Reclaim's
/// files too, under its own pid, so it is left out as well: its parent is
/// Reclaim and its command is still Reclaim's.
fn lsof(args: &[&str]) -> io::Result<Vec<OpenFile>> {
    let lsof = process::run(
        Command::new("/usr/sbin/lsof")
            .args(args)
            .args(["-n", "-P", "-w", "-F", "cRn"])
            .env("LC_ALL", "en_US.UTF-8"),
        LSOF_TIME_LIMIT,
    )
    .map_err(|error| io::Error::new(error.kind(), format!("lsof did not finish: {error}")))?;
    if !lsof.status.success() {
        return Err(io::Error::other(format!(
            "lsof failed with {}",
            lsof.status
        )));
    }

    let own = std::process::id().to_string().into_bytes();
    let processes = processes(&lsof.stdout);
    let own_command = processes
        .iter()
        .find(|process| process.pid == own)
        .map(|process| process.command);
    Ok(processes
        .into_iter()
        .filter(|process| {
            process.pid != own && !(process.parent == own && Some(process.command) == own_command)
        })
        .flat_map(|process| process.names)
        .filter(|name| name.starts_with(b"/"))
        .map(read_name)
        .collect())
}

/// One process in `lsof -F cRn` output, with the names of the files it holds.
struct LsofProcess<'a> {
    pid: &'a [u8],
    command: &'a [u8],
    parent: &'a [u8],
    names: Vec<&'a [u8]>,
}

/// Splits `lsof -F` output into its processes. Each starts at a `p` line.
fn processes(output: &[u8]) -> Vec<LsofProcess<'_>> {
    let mut processes: Vec<LsofProcess> = Vec::new();
    for line in output.split(|byte| *byte == b'\n') {
        let Some((&field, value)) = line.split_first() else {
            continue;
        };
        if field == b'p' {
            processes.push(LsofProcess {
                pid: value,
                command: b"",
                parent: b"",
                names: Vec::new(),
            });
            continue;
        }
        let Some(process) = processes.last_mut() else {
            continue;
        };
        match field {
            b'c' => process.command = value,
            b'R' => process.parent = value,
            b'n' => process.names.push(value),
            _ => {}
        }
    }
    processes
}

/// The environment a login, interactive shell ends up with, which is where
/// version managers such as fnm or nvm put their tools on the `PATH`.
///
/// The shell starts in `/`, so no project's settings, such as a direnv
/// `.envrc`, load into the environment every tool command gets.
fn shell_env(shell: &OsStr) -> Option<HashMap<OsString, OsString>> {
    let script = format!(
        "printf %s {}; exec /usr/bin/env -0",
        String::from_utf8_lossy(ENV_MARKER)
    );
    let output = process::run(
        Command::new(shell)
            .args(["-l", "-i", "-c", &script])
            .current_dir("/"),
        SHELL_TIME_LIMIT,
    )
    .ok()
    .filter(|output| output.status.success())?;
    let start = output
        .stdout
        .windows(ENV_MARKER.len())
        .position(|window| window == ENV_MARKER)?
        + ENV_MARKER.len();
    let vars: HashMap<OsString, OsString> = output.stdout[start..]
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let equals = entry.iter().position(|byte| *byte == b'=')?;
            Some((
                OsStr::from_bytes(&entry[..equals]).to_owned(),
                OsStr::from_bytes(&entry[equals + 1..]).to_owned(),
            ))
        })
        .collect();
    vars.contains_key(OsStr::new("PATH")).then_some(vars)
}

/// Reads a file name as `lsof` prints it.
///
/// `lsof` prints a byte it will not show as `\\`, `\b`, `\f`, `\n`, `\r`, `\t`
/// or `\xNN`, which read back exactly. Other control bytes become `^` and a
/// character, which a name can also hold as it is, so from the first such pair
/// on the name is unknown.
fn read_name(printed: &[u8]) -> OpenFile {
    let mut name = Vec::with_capacity(printed.len());
    let mut rest = printed;
    while let Some((&byte, after)) = rest.split_first() {
        let read = match (byte, after) {
            (b'\\', [b'\\', ..]) => Some((b'\\', 1)),
            (b'\\', [b'b', ..]) => Some((0x08, 1)),
            (b'\\', [b'f', ..]) => Some((0x0c, 1)),
            (b'\\', [b'n', ..]) => Some((b'\n', 1)),
            (b'\\', [b'r', ..]) => Some((b'\r', 1)),
            (b'\\', [b't', ..]) => Some((b'\t', 1)),
            (b'\\', [b'x', high, low, ..]) => hex_byte(*high, *low).map(|byte| (byte, 3)),
            (b'\\', _) => None,
            (b'^', [next, ..]) if (b'@'..=b'_').contains(next) || *next == b'?' => None,
            _ => Some((byte, 0)),
        };
        let Some((byte, skipped)) = read else {
            return OpenFile::StartsWith(OsString::from_vec(name));
        };
        name.push(byte);
        rest = &after[skipped..];
    }
    OpenFile::Path(PathBuf::from(OsString::from_vec(name)))
}

fn hex_byte(high: u8, low: u8) -> Option<u8> {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    Some((digit(high)? * 16 + digit(low)?) as u8)
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    use std::thread;

    use tempfile::TempDir;

    use super::*;
    use crate::process::Reaped;
    use crate::{AppCaches, Discovery, Registry, StepResult, execute};

    /// A registry over a home at `home` that holds one app cache folder.
    fn registry_with_cache(home: &Path, real_home: &Path) -> (Registry, PathBuf) {
        let folder = real_home.join("Library/Caches/com.example.app");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("blob"), "x").unwrap();
        let registry = Registry::new(
            Box::new(MacOs::at(home)),
            vec![Box::new(AppCaches)],
            Discovery::none(),
        );
        (registry, folder)
    }

    fn execute_all(registry: &Registry) -> Vec<StepResult> {
        let ids: Vec<_> = registry
            .items()
            .into_iter()
            .map(|item| item.id.into())
            .collect();
        let outcome = execute(registry, &ids);
        outcome.steps.into_iter().map(|step| step.result).collect()
    }

    #[test]
    fn deletes_a_cache_in_a_home_reached_through_a_link() {
        let dir = TempDir::new().unwrap();
        let real_home = dir.path().join("real");
        let link = dir.path().join("link");
        fs::create_dir(&real_home).unwrap();
        symlink(&real_home, &link).unwrap();
        let (registry, folder) = registry_with_cache(&link, &real_home);

        let results = execute_all(&registry);

        assert!(matches!(results[..], [StepResult::Done { .. }]));
        assert!(!folder.exists());
    }

    /// A scratch disk image mounted at a folder, detached when this is dropped.
    struct Mounted(PathBuf);

    impl Mounted {
        fn at(mount: &Path, scratch: &Path) -> Self {
            let image = scratch.join("disk.dmg");
            hdiutil(&["create", "-size", "1m", "-fs", "HFS+"], &image);
            let mount_point = mount.to_str().unwrap();
            hdiutil(&["attach", "-nobrowse", "-mountpoint", mount_point], &image);
            fs::write(mount.join("on-the-volume"), "x").unwrap();
            Self(mount.to_owned())
        }
    }

    impl Drop for Mounted {
        fn drop(&mut self) {
            hdiutil(&["detach"], &self.0);
        }
    }

    #[test]
    #[ignore = "mounts a disk image with hdiutil"]
    fn skips_a_folder_with_a_volume_mounted_inside() {
        let home = TempDir::new().unwrap();
        let (registry, folder) = registry_with_cache(home.path(), home.path());
        let mount = folder.join("mounted");
        fs::create_dir(&mount).unwrap();
        let mounted = Mounted::at(&mount, home.path());

        let results = execute_all(&registry);
        let kept = mount.join("on-the-volume").exists();
        drop(mounted);

        assert!(matches!(results[..], [StepResult::Skipped { .. }]));
        assert!(kept);
        assert!(folder.join("blob").exists());
    }

    #[test]
    #[ignore = "mounts a disk image with hdiutil"]
    fn skips_a_folder_that_is_a_mount_point() {
        let home = TempDir::new().unwrap();
        let (registry, folder) = registry_with_cache(home.path(), home.path());
        let mounted = Mounted::at(&folder, home.path());

        let results = execute_all(&registry);
        let kept = folder.join("on-the-volume").exists();
        drop(mounted);

        let reason = "Another disk or volume is mounted at it, which Reclaim never deletes.";
        assert_eq!(
            results,
            [StepResult::Skipped {
                reason: reason.to_owned()
            }]
        );
        assert!(kept);
        assert!(folder.join("blob").exists());
    }

    fn hdiutil(args: &[&str], path: &Path) {
        let status = Command::new("/usr/bin/hdiutil")
            .args(args)
            .arg(path)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "hdiutil {args:?} failed");
    }

    #[test]
    fn the_login_shell_starts_in_the_root_folder() {
        let dir = TempDir::new().unwrap();
        let shell = dir.path().join("shell");
        fs::write(
            &shell,
            "#!/bin/sh\nSTARTED_IN=$(pwd -P) exec /bin/sh -c \"$4\"\n",
        )
        .unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();

        let vars = shell_env(shell.as_os_str()).unwrap();

        assert_eq!(
            vars.get(OsStr::new("STARTED_IN")),
            Some(&OsString::from("/"))
        );
    }

    #[test]
    fn open_files_lists_a_file_another_process_holds_open() {
        let dir = TempDir::new().unwrap();
        let path = fs::canonicalize(dir.path()).unwrap().join("held");
        let _held = held_open(std::slice::from_ref(&path));

        let open_files = MacOs::new().unwrap().open_files().unwrap();

        assert!(open_files.contains(&OpenFile::Path(path)));
    }

    #[test]
    fn open_files_leaves_out_what_reclaim_itself_holds_open() {
        let dir = TempDir::new().unwrap();
        let path = fs::canonicalize(dir.path()).unwrap().join("held");
        let _held = File::create(&path).unwrap();

        let open_files = MacOs::new().unwrap().open_files().unwrap();

        assert!(!open_files.contains(&OpenFile::Path(path)));
    }

    #[test]
    fn open_files_leaves_out_what_a_fork_of_reclaim_holds_before_it_runs_its_program() {
        let dir = TempDir::new().unwrap();
        let path = fs::canonicalize(dir.path()).unwrap().join("held");
        let _held = File::create(&path).unwrap();
        let (reader, mut writer) = std::io::pipe().unwrap();
        let mut command = Command::new("/usr/bin/true");
        // SAFETY: read is async-signal-safe and allocates nothing. The fork
        // waits in it, still holding this process's files, until told to go.
        unsafe {
            command.pre_exec(move || {
                let _ = rustix::io::read(&reader, &mut [0u8; 1]);
                Ok(())
            });
        }
        // `spawn` returns only once the fork runs its program.
        let spawned = thread::spawn(move || command.status());
        thread::sleep(Duration::from_millis(300));

        let open_files = MacOs::new().unwrap().open_files().unwrap();
        std::io::Write::write_all(&mut writer, b"x").unwrap();
        spawned.join().unwrap().unwrap();

        assert!(!open_files.contains(&OpenFile::Path(path)));
    }

    /// Another process that holds `paths` open until this is dropped.
    fn held_open(paths: &[PathBuf]) -> Reaped {
        for path in paths {
            File::create(path).unwrap();
        }
        let tail = Reaped::spawn(
            Command::new("/usr/bin/tail")
                .arg("-f")
                .args(paths)
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .unwrap();
        thread::sleep(Duration::from_millis(300));
        tail
    }

    #[test]
    fn skips_a_cache_with_an_accented_name_while_a_file_in_it_is_open() {
        let home = TempDir::new().unwrap();
        let folder = fs::canonicalize(home.path())
            .unwrap()
            .join("Library/Caches/café");
        fs::create_dir_all(&folder).unwrap();
        let _held = held_open(&[folder.join("held")]);
        let registry = Registry::new(
            Box::new(MacOs::at(home.path())),
            vec![Box::new(AppCaches)],
            Discovery::none(),
        );

        let results = execute_all(&registry);

        assert!(matches!(results[..], [StepResult::Skipped { .. }]));
        assert!(folder.join("held").exists());
    }

    #[test]
    fn open_files_reads_names_that_lsof_escapes() {
        let temp = TempDir::new().unwrap();
        let dir = fs::canonicalize(temp.path()).unwrap();
        let paths =
            ["café", "zero\u{200b}width", "back\\x41slash", "new\nline"].map(|name| dir.join(name));
        let _held = held_open(&paths);

        let open_files = MacOs::new().unwrap().open_files().unwrap();

        for path in paths {
            assert!(
                open_files.contains(&OpenFile::Path(path.clone())),
                "{path:?} is missing"
            );
        }
    }

    #[test]
    fn open_files_marks_a_name_it_cannot_read_as_unsure() {
        let temp = TempDir::new().unwrap();
        let dir = fs::canonicalize(temp.path()).unwrap();
        let folder = dir.join("escape\u{1b}");
        fs::create_dir(&folder).unwrap();
        let _held = held_open(&[folder.join("held")]);

        let open_files = MacOs::new().unwrap().open_files().unwrap();

        assert!(open_files.iter().any(|file| file.may_be_in(&folder)));
        assert!(
            !open_files
                .iter()
                .any(|file| file.may_be_in(&dir.join("other")))
        );
    }

    #[test]
    fn reads_back_what_lsof_escapes() {
        let path = |name: &[u8]| OpenFile::Path(PathBuf::from(OsString::from_vec(name.to_vec())));
        let unsure = |start: &[u8]| OpenFile::StartsWith(OsString::from_vec(start.to_vec()));

        assert_eq!(read_name(br"/a/caf\xc3\xa9"), path("/a/café".as_bytes()));
        assert_eq!(read_name(br"/a/b\\x41\n\t"), path(b"/a/b\\x41\n\t"));
        assert_eq!(read_name(b"/a/caret^x^"), path(b"/a/caret^x^"));
        assert_eq!(read_name(b"/a/escape^[/held"), unsure(b"/a/escape"));
        assert_eq!(read_name(br"/a/odd\q"), unsure(b"/a/odd"));
    }

    #[test]
    fn open_files_lists_the_folder_another_process_works_in() {
        let dir = TempDir::new().unwrap();
        let folder = fs::canonicalize(dir.path()).unwrap();
        let mut server = Command::new("/bin/sleep")
            .arg("30")
            .current_dir(&folder)
            .spawn()
            .unwrap();

        let open_files = MacOs::new().unwrap().open_files();
        server.kill().unwrap();
        server.wait().unwrap();

        assert!(open_files.unwrap().contains(&OpenFile::Path(folder)));
    }

    #[test]
    fn working_folders_lists_only_the_folders_processes_work_in() {
        let dir = TempDir::new().unwrap();
        let folder = fs::canonicalize(dir.path()).unwrap();
        let held = folder.join("held");
        let _held = held_open(std::slice::from_ref(&held));
        let mut server = Command::new("/bin/sleep")
            .arg("30")
            .current_dir(&folder)
            .spawn()
            .unwrap();

        let working = MacOs::new().unwrap().working_folders();
        server.kill().unwrap();
        server.wait().unwrap();

        let working = working.unwrap();
        assert!(working.contains(&OpenFile::Path(folder)));
        assert!(!working.contains(&OpenFile::Path(held)));
    }

    #[test]
    fn user_env_has_a_path_with_the_usual_tool_folders() {
        let macos = MacOs::new().unwrap();

        let path = macos.user_env().get(OsStr::new("PATH")).unwrap();
        let dirs: Vec<PathBuf> = env::split_paths(path).collect();

        assert!(dirs.contains(&PathBuf::from("/usr/bin")));
        assert!(dirs.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert!(dirs.contains(&macos.home.join(".cargo/bin")));
    }
}
