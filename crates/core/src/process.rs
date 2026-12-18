use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group, setsid};

/// How long a stopped command gets to exit after `SIGTERM` before `SIGKILL`.
const GRACE: Duration = Duration::from_secs(5);

/// How long each output pipe may stay open after the command exits.
const OUTPUT_GRACE: Duration = Duration::from_secs(2);

/// What a command left behind when it exited on its own.
pub(crate) struct Finished {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// A child process in its own session, and so its own process group.
/// Dropping it kills the group and reaps the child, so no early return leaves
/// the child, or what it started, running.
pub(crate) struct Reaped(Child);

impl Reaped {
    /// Starts `command` in a new session, with no controlling terminal, so a
    /// shell that reads or sets up the terminal never stops waiting for it.
    #[expect(
        clippy::disallowed_methods,
        reason = "the one place that starts a program"
    )]
    pub(crate) fn spawn(command: &mut Command) -> io::Result<Self> {
        // SAFETY: setsid is async-signal-safe and the error is an errno, so the
        // closure allocates nothing between fork and exec.
        unsafe {
            command.pre_exec(|| setsid().map(drop).map_err(Into::into));
        }
        command.spawn().map(Self)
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
/// running in that group is killed once it exits. Fails with `TimedOut` when
/// it had to be stopped: it gets `SIGTERM` first, then `SIGKILL` if it is
/// still running after a grace period. Also fails with `TimedOut` when
/// something it started outside its group still holds its output open two
/// seconds after it exited; that output is lost.
pub(crate) fn run(command: &mut Command, limit: Duration) -> io::Result<Finished> {
    let mut child = Reaped::spawn(
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    )?;
    let stdout = read_all(child.0.stdout.take().expect("stdout is piped"));
    let stderr = read_all(child.0.stderr.take().expect("stderr is piped"));
    let timed_out = |what: &str, time: Duration| {
        io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{what} longer than {} seconds", time.as_secs()),
        )
    };

    let Some(status) = wait(&mut child.0, limit)? else {
        child.signal(Signal::TERM);
        wait(&mut child.0, GRACE)?;
        return Err(timed_out("it ran", limit));
    };
    drop(child);
    let output = |reader: Receiver<io::Result<Vec<u8>>>| {
        reader
            .recv_timeout(OUTPUT_GRACE)
            .map_err(|_| timed_out("its output stayed open after it exited", OUTPUT_GRACE))?
    };
    Ok(Finished {
        status,
        stdout: output(stdout)?,
        stderr: output(stderr)?,
    })
}

/// Reads a pipe to its end on its own thread, so a full pipe never blocks the
/// child. The thread sends what it read once the pipe closes; nobody waits
/// for a pipe that never closes.
fn read_all(mut pipe: impl Read + Send + 'static) -> Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = Vec::new();
        let _ = sender.send(pipe.read_to_end(&mut output).map(|_| output));
    });
    receiver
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

    use rustix::process::{kill_process, test_kill_process};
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
    fn keeps_output_that_closes_soon_after_a_command_that_exits_near_its_limit() {
        let script = "use POSIX; if (fork) { sleep 1; print qq(done\\n) } \
                      else { POSIX::setsid(); select undef, undef, undef, 2.5; print qq(late\\n) }";

        let finished = run(
            Command::new("/usr/bin/perl").args(["-e", script]),
            Duration::from_secs(2),
        )
        .unwrap();

        assert_eq!(finished.stdout, b"done\nlate\n");
    }

    #[test]
    fn returns_soon_after_it_exits_when_something_outside_its_group_holds_its_output() {
        let dir = TempDir::new().unwrap();
        let pid_file = dir.path().join("pid");
        let script = format!(
            "use POSIX; if (my $pid = fork) {{ open my $f, '>', '{}'; print $f $pid; close $f; \
             print qq(done\\n) }} else {{ POSIX::setsid(); sleep 30; exit }}",
            pid_file.display()
        );
        let started = Instant::now();

        let error = run(
            Command::new("/usr/bin/perl").args(["-e", &script]),
            Duration::from_secs(1),
        )
        .err()
        .unwrap();

        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        let escaped: i32 = fs::read_to_string(pid_file).unwrap().parse().unwrap();
        let _ = kill_process(Pid::from_raw(escaped).unwrap(), Signal::KILL);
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
