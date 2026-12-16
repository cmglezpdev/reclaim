use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::{OpenFile, Platform, PlatformError};
use crate::Bytes;

/// The app's bundle identifier, which names its folder in Application Support.
const APP_ID: &str = "io.github.cmglezpdev.reclaim";

/// The longest `lsof` may run before Reclaim gives up on it.
const LSOF_TIME_LIMIT: Duration = Duration::from_secs(10);

pub struct MacOs {
    home: PathBuf,
    cache: PathBuf,
    temp: PathBuf,
    data: PathBuf,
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
        }
    }
}

/// The real location of `path`, or `path` itself when it cannot be resolved.
fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// A child process that is killed and reaped when this is dropped, so no early
/// return leaves it running.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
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
        let mut lsof = Reaped(
            Command::new("/usr/sbin/lsof")
                .args(["-n", "-P", "-w", "-F", "n"])
                .env("LC_ALL", "en_US.UTF-8")
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let mut stdout = lsof.0.stdout.take().expect("stdout is piped");
        let reader = thread::spawn(move || {
            let mut output = Vec::new();
            stdout.read_to_end(&mut output).map(|_| output)
        });

        let deadline = Instant::now() + LSOF_TIME_LIMIT;
        let status = loop {
            if let Some(status) = lsof.0.try_wait()? {
                break status;
            }
            if Instant::now() > deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "lsof took too long",
                ));
            }
            thread::sleep(Duration::from_millis(20));
        };
        let output = reader.join().expect("the lsof reader never panics")?;
        if !status.success() {
            return Err(io::Error::other(format!("lsof failed with {status}")));
        }

        let own = format!("p{}", std::process::id()).into_bytes();
        let mut ours = false;
        Ok(output
            .split(|byte| *byte == b'\n')
            .filter_map(|line| {
                if line.starts_with(b"p") {
                    ours = line == own;
                }
                line.strip_prefix(b"n").filter(|_| !ours)
            })
            .filter(|name| name.starts_with(b"/"))
            .map(read_name)
            .collect())
    }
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
    use std::os::unix::fs::symlink;

    use tempfile::TempDir;

    use super::*;
    use crate::{AppCaches, Registry, StepResult, execute};

    /// A registry over a home at `home` that holds one app cache folder.
    fn registry_with_cache(home: &Path, real_home: &Path) -> (Registry, PathBuf) {
        let folder = real_home.join("Library/Caches/com.example.app");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("blob"), "x").unwrap();
        let registry = Registry::new(Box::new(MacOs::at(home)), vec![Box::new(AppCaches)]);
        (registry, folder)
    }

    fn execute_all(registry: &Registry) -> Vec<StepResult> {
        let ids: Vec<_> = registry.items().into_iter().map(|item| item.id).collect();
        let outcome = execute(registry, &ids).unwrap();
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

    /// Another process that holds `paths` open until this is dropped.
    fn held_open(paths: &[PathBuf]) -> Reaped {
        for path in paths {
            File::create(path).unwrap();
        }
        let tail = Command::new("/usr/bin/tail")
            .arg("-f")
            .args(paths)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_millis(300));
        Reaped(tail)
    }

    #[test]
    fn skips_a_cache_with_an_accented_name_while_a_file_in_it_is_open() {
        let home = TempDir::new().unwrap();
        let folder = fs::canonicalize(home.path())
            .unwrap()
            .join("Library/Caches/café");
        fs::create_dir_all(&folder).unwrap();
        let _held = held_open(&[folder.join("held")]);
        let registry = Registry::new(Box::new(MacOs::at(home.path())), vec![Box::new(AppCaches)]);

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
}
