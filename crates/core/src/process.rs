use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

/// How long a stopped command gets to exit after `SIGTERM` before `SIGKILL`.
const GRACE: Duration = Duration::from_secs(5);

/// What a command left behind when it exited on its own.
pub(crate) struct Finished {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// A child process in its own process group. Dropping it kills the group and
/// reaps the child, so no early return leaves the child, or what it started,
/// running.
pub(crate) struct Reaped(Child);

impl Reaped {
    /// Starts `command` in a new process group.
    pub(crate) fn spawn(command: &mut Command) -> io::Result<Self> {
        command.process_group(0).spawn().map(Self)
    }

    /// Sends `signal` to the child's process group. A group that is already
    /// gone cannot be signaled, and that is fine.
    fn signal(&self, signal: Signal) {
        let _ = kill_process_group(Pid::from_child(&self.0), signal);
    }
}

impl Drop for Reaped {
    fn drop(&mut self) {
        self.signal(Signal::KILL);
        let _ = self.0.wait();
    }
}

/// Runs `command` with no input and stops it if it runs longer than `limit`.
///
/// The command runs in its own process group. Whatever it started and left
/// running is killed once it exits, so nothing holds its output open. Fails
/// with `TimedOut` when it had to be stopped: it gets `SIGTERM` first, then
/// `SIGKILL` if it is still running after a grace period.
pub(crate) fn run(command: &mut Command, limit: Duration) -> io::Result<Finished> {
    let mut child = Reaped::spawn(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    let stdout = read_all(child.0.stdout.take().expect("stdout is piped"));
    let stderr = read_all(child.0.stderr.take().expect("stderr is piped"));

    let Some(status) = wait(&mut child.0, limit)? else {
        child.signal(Signal::TERM);
        wait(&mut child.0, GRACE)?;
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("it ran longer than {} seconds", limit.as_secs()),
        ));
    };
    drop(child);
    Ok(Finished {
        status,
        stdout: stdout.join().expect("the reader never panics")?,
        stderr: stderr.join().expect("the reader never panics")?,
    })
}

/// Reads a pipe to its end on its own thread, so a full pipe never blocks the child.
fn read_all(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<io::Result<Vec<u8>>> {
    thread::spawn(move || {
        let mut output = Vec::new();
        pipe.read_to_end(&mut output).map(|_| output)
    })
}

/// The child's exit status, or `None` if it is still running after `limit`.
fn wait(child: &mut Child, limit: Duration) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() > deadline {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rustix::process::test_kill_process;
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn returns_what_the_command_printed_and_its_status() {
        let finished = run(
            Command::new("/bin/sh").args(["-c", "echo out; echo err >&2; exit 3"]),
            Duration::from_secs(10),
        )
        .unwrap();

        assert_eq!(finished.stdout, b"out\n");
        assert_eq!(finished.stderr, b"err\n");
        assert_eq!(finished.status.code(), Some(3));
    }

    #[test]
    fn returns_once_the_command_exits_even_if_what_it_started_holds_its_output() {
        let started = Instant::now();

        let finished = run(
            Command::new("/bin/sh").args(["-c", "sleep 30 & echo done"]),
            Duration::from_secs(10),
        )
        .unwrap();

        assert_eq!(finished.stdout, b"done\n");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn stops_a_command_and_what_it_started_when_it_runs_too_long() {
        let dir = TempDir::new().unwrap();
        let pid_file = dir.path().join("pid");
        let script = format!("sleep 30 & echo $! > {}; wait", pid_file.display());
        let started = Instant::now();

        let error = run(
            Command::new("/bin/sh").args(["-c", &script]),
            Duration::from_millis(300),
        )
        .err()
        .unwrap();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        let sleeper: i32 = fs::read_to_string(pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let sleeper = Pid::from_raw(sleeper).unwrap();
        thread::sleep(Duration::from_millis(100));
        assert!(test_kill_process(sleeper).is_err());
    }
}
