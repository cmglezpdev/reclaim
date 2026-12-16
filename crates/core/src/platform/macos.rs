use std::ffi::OsStr;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::{Platform, PlatformError};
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
            temp: std::env::temp_dir(),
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
        let stats = rustix::fs::statvfs(path)?;
        Ok(Bytes(stats.f_bavail * stats.f_frsize))
    }

    /// Lists open files with `lsof`, which sees only the user's own processes.
    fn open_files(&self) -> io::Result<Vec<PathBuf>> {
        let mut lsof = Reaped(
            Command::new("/usr/sbin/lsof")
                .args(["-n", "-P", "-w", "-F", "n"])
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

        Ok(output
            .split(|byte| *byte == b'\n')
            .filter_map(|line| line.strip_prefix(b"n"))
            .map(|name| PathBuf::from(OsStr::from_bytes(name)))
            .collect())
    }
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

    #[test]
    #[ignore = "mounts a disk image with hdiutil"]
    fn skips_a_folder_with_a_volume_mounted_inside() {
        let home = TempDir::new().unwrap();
        let (registry, folder) = registry_with_cache(home.path(), home.path());
        let mount = folder.join("mounted");
        fs::create_dir(&mount).unwrap();
        let image = home.path().join("disk.dmg");
        hdiutil(&["create", "-size", "1m", "-fs", "HFS+"], &image);
        hdiutil(
            &[
                "attach",
                "-nobrowse",
                "-mountpoint",
                mount.to_str().unwrap(),
            ],
            &image,
        );
        fs::write(mount.join("on-the-volume"), "x").unwrap();

        let results = execute_all(&registry);
        let kept = mount.join("on-the-volume").exists();
        hdiutil(&["detach"], &mount);

        assert!(matches!(results[..], [StepResult::Skipped { .. }]));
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
    fn open_files_lists_a_file_this_process_holds_open() {
        let dir = TempDir::new().unwrap();
        let path = fs::canonicalize(dir.path()).unwrap().join("held");
        let _held = File::create(&path).unwrap();

        let open_files = MacOs::new().unwrap().open_files().unwrap();

        assert!(open_files.contains(&path));
    }
}
