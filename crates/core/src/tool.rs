use std::env;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize, de};
use specta::Type;

use crate::{Platform, process};

/// A command-line tool and its arguments, such as `npm cache clean --force`.
///
/// It names the program, never a path: Reclaim finds it in the user's `PATH`.
/// Commands run directly, never through a shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ToolCommand(Vec<String>);

impl<'de> Deserialize<'de> for ToolCommand {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let words = Vec::<String>::deserialize(deserializer)?;
        Self::try_from(words).map_err(de::Error::custom)
    }
}

impl TryFrom<Vec<String>> for ToolCommand {
    type Error = &'static str;

    fn try_from(words: Vec<String>) -> Result<Self, Self::Error> {
        match words.first() {
            None => Err("a command needs at least a program"),
            Some(program) if program.is_empty() || program.contains('/') => {
                Err("a command names its program, not a path to it")
            }
            Some(_) => Ok(Self(words)),
        }
    }
}

impl fmt::Display for ToolCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join(" "))
    }
}

impl ToolCommand {
    pub fn program(&self) -> &str {
        &self.0[0]
    }

    /// The program's executable in the user's `PATH`, if it is installed.
    ///
    /// Only absolute folders count: a relative one, such as `.` or
    /// `node_modules/.bin`, would point into whatever folder Reclaim started in.
    pub(crate) fn find(&self, platform: &dyn Platform) -> Option<PathBuf> {
        let path = platform.user_env().get(std::ffi::OsStr::new("PATH"))?;
        env::split_paths(path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(self.program()))
            .find(|candidate| is_executable(candidate))
    }

    /// Runs `executable` with this command's arguments and the user's
    /// environment, from `/` so no project's settings apply. Corepack and Go
    /// may not download a tool to run it.
    ///
    /// Returns what it printed, or why it failed.
    pub(crate) fn run(
        &self,
        executable: &Path,
        platform: &dyn Platform,
        limit: Duration,
    ) -> Result<Vec<u8>, String> {
        let finished = process::run(user_command(executable, platform).args(&self.0[1..]), limit)
            .map_err(|error| format!("{self} did not finish: {error}."))?;
        if finished.status.success() {
            return Ok(finished.stdout);
        }
        let stderr = String::from_utf8_lossy(&finished.stderr);
        let failed = format!("{self} failed with {}.", finished.status);
        Err(match stderr.trim() {
            "" => failed,
            stderr => format!("{failed} {}", tail(stderr, 500)),
        })
    }
}

/// A command for `executable` with the user's environment, run from `/` so no
/// project's settings apply.
pub(crate) fn user_command(executable: &Path, platform: &dyn Platform) -> Command {
    let mut command = Command::new(executable);
    command
        .current_dir("/")
        .env_clear()
        .envs(platform.user_env())
        .env("NO_COLOR", "1")
        .env("COREPACK_ENABLE_NETWORK", "0")
        .env("COREPACK_ENABLE_DOWNLOAD_PROMPT", "0")
        .env("GOTOOLCHAIN", "local");
    command
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// The last `max` bytes of `text`, cut at a character boundary.
pub(crate) fn tail(text: &str, max: usize) -> &str {
    let mut start = text.len().saturating_sub(max);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

#[cfg(test)]
mod tests {
    use std::path::Component;

    use super::*;
    use crate::platform::fake::FakePlatform;

    fn command(words: &[&str]) -> Result<ToolCommand, &'static str> {
        ToolCommand::try_from(
            words
                .iter()
                .map(|word| word.to_string())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn a_command_needs_a_program_name_not_a_path() {
        assert!(command(&[]).is_err());
        assert!(command(&["", "x"]).is_err());
        assert!(command(&["/bin/rm", "-rf"]).is_err());
        assert_eq!(
            command(&["npm", "cache", "clean"]).unwrap().to_string(),
            "npm cache clean"
        );
    }

    #[test]
    fn finds_a_program_only_in_absolute_path_folders() {
        let mut platform = FakePlatform::new();
        platform.install_tool("tool", "true");
        let from_here: PathBuf = env::current_dir()
            .unwrap()
            .components()
            .skip(1)
            .map(|_| Component::ParentDir)
            .chain(platform.bin.components().skip(1))
            .collect();
        let tool = command(&["tool"]).unwrap();
        assert_eq!(tool.find(&platform), Some(platform.bin.join("tool")));

        platform.env.insert("PATH".into(), from_here.into());

        assert_eq!(tool.find(&platform), None);
    }

    #[test]
    fn reports_a_failed_run_with_what_it_printed_to_stderr() {
        let platform = FakePlatform::new();
        platform.install_tool("quiet", "exit 1");
        platform.install_tool("loud", "echo 'out of disk' >&2; exit 1");
        let error = |program: &str| {
            command(&[program, "now"])
                .unwrap()
                .run(
                    &platform.bin.join(program),
                    &platform,
                    Duration::from_secs(10),
                )
                .unwrap_err()
        };

        assert_eq!(error("quiet"), "quiet now failed with exit status: 1.");
        assert_eq!(
            error("loud"),
            "loud now failed with exit status: 1. out of disk"
        );
    }

    #[test]
    fn a_tool_runs_with_downloads_of_other_tools_turned_off() {
        let mut platform = FakePlatform::new();
        platform.env.insert("GOTOOLCHAIN".into(), "go1.99.0".into());
        platform.install_tool(
            "tool",
            r#"echo "$COREPACK_ENABLE_NETWORK $COREPACK_ENABLE_DOWNLOAD_PROMPT $GOTOOLCHAIN""#,
        );

        let printed = command(&["tool"])
            .unwrap()
            .run(
                &platform.bin.join("tool"),
                &platform,
                Duration::from_secs(10),
            )
            .unwrap();

        assert_eq!(String::from_utf8(printed).unwrap(), "0 0 local\n");
    }

    #[test]
    fn tail_keeps_the_end_of_long_text() {
        assert_eq!(tail("abcdef", 3), "def");
        assert_eq!(tail("ab", 3), "ab");
        assert_eq!(tail("aé", 1), "");
    }
}
