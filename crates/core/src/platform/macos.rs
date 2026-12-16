use std::ffi::OsStr;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
        Ok(Self {
            cache: home.join("Library/Caches"),
            temp: std::env::temp_dir(),
            data: home.join("Library/Application Support").join(APP_ID),
            home,
        })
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
        let mut lsof = Command::new("/usr/sbin/lsof")
            .args(["-n", "-P", "-w", "-F", "n"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut stdout = lsof.stdout.take().expect("stdout is piped");
        let reader = thread::spawn(move || {
            let mut output = Vec::new();
            stdout.read_to_end(&mut output).map(|_| output)
        });

        let deadline = Instant::now() + LSOF_TIME_LIMIT;
        let status = loop {
            if let Some(status) = lsof.try_wait()? {
                break status;
            }
            if Instant::now() > deadline {
                lsof.kill()?;
                lsof.wait()?;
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

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn open_files_lists_a_file_this_process_holds_open() {
        let dir = TempDir::new().unwrap();
        let path = fs::canonicalize(dir.path()).unwrap().join("held");
        let _held = File::create(&path).unwrap();

        let open_files = MacOs::new().unwrap().open_files().unwrap();

        assert!(open_files.contains(&path));
    }
}
