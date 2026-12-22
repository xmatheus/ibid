//! Process boundary (same design as `ibid-providers/src/cli.rs`): no shell, closed stdin,
//! own process group, a deadline that kills the whole group, bounded reading.

use ibid_core::ports::{Cancel, HostError};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// Cap on reading each output of the child; stdout above it is a failure.
const OUTPUT_CAP: usize = 32 * 1024 * 1024;
const REASON_CAP: usize = 300;
const DRAIN_GRACE: Duration = Duration::from_millis(200);

pub(crate) struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs `gh` with the inherited environment (HOME, config, `GH_TOKEN`), no pager, color or prompts.
/// `token`: of the chosen github.com account, for this call only, in place of the active one's.
pub(crate) fn run(
    program: &Path,
    args: &[&str],
    token: Option<&str>,
    timeout: Duration,
    cancel: &Cancel,
) -> Result<Output, HostError> {
    let mut command = Command::new(program);
    if let Some(token) = token {
        command.env("GH_TOKEN", token).env("GH_HOST", crate::GITHUB);
    }
    let mut child = command
        .args(args)
        .env("GH_PAGER", "")
        .env("PAGER", "cat")
        .env("NO_COLOR", "1")
        .env("GH_PROMPT_DISABLED", "1")
        // GH_DEBUG (or the old DEBUG) would make gh write the HTTP conversation to stderr, which
        // becomes error text.
        .env("GH_DEBUG", "0")
        .env_remove("DEBUG")
        // gh must not take context (git repository, local config) from the cwd of whoever called
        // us.
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // shortcut: a grandchild with `setsid` escapes the group kill; move up to cgroup if that
        // matters.
        .process_group(0)
        .spawn()
        // The system's text does not reach the person: gh could not be run.
        .map_err(|_| HostError::CannotRun)?;

    let deadline = Instant::now() + timeout;
    let out = drain(child.stdout.take().expect("stdout piped"));
    let err = drain(child.stderr.take().expect("stderr piped"));
    let timed_out = |child: &mut Child| {
        kill_group(child);
        HostError::Timeout
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            // Only with the child still running (not reaped): the group is the one we created here.
            Ok(None) if cancel.cancelled() => {
                kill_group(&mut child);
                return Err(HostError::Cancelled);
            }
            // After the deadline, one last look: the child may have just finished.
            Ok(None) if Instant::now() >= deadline => match child.try_wait() {
                Ok(Some(s)) => break s,
                _ => return Err(timed_out(&mut child)),
            },
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => return Err(HostError::Failed(String::new())),
        }
    };
    // A grandchild that inherited the pipe cannot hold the read past the deadline; a short grace
    // lets the reader threads finish when the child ended right at the deadline.
    let left = |d: Instant| d.saturating_duration_since(Instant::now()).max(DRAIN_GRACE);
    let (Ok(out), Ok(err)) = (
        out.recv_timeout(left(deadline)),
        err.recv_timeout(left(deadline)),
    ) else {
        return Err(timed_out(&mut child));
    };
    if out.len() > OUTPUT_CAP {
        return Err(HostError::BadResponse);
    }
    Ok(Output {
        ok: status.success(),
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
    })
}

/// Kills the group (the child is the leader of its own group) and reaps the child. `unsafe` is
/// forbidden in the workspace, so the signal goes through the `kill` program.
fn kill_group(child: &mut Child) {
    let _ = Command::new(kill_program())
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// The `kill` program by absolute path: a `kill` on the PATH (of whoever called us) never runs.
pub(crate) fn kill_program() -> &'static Path {
    let usr = Path::new("/usr/bin/kill");
    [Path::new("/bin/kill"), usr]
        .into_iter()
        .find(|p| p.is_file())
        // Neither of the two: `kill` fails and only the leader dies (`child.kill()`); the
        // grandchildren remain.
        .unwrap_or(usr)
}

/// Reads up to `OUTPUT_CAP` + 1 bytes and closes the pipe: a writer that sends more gets EPIPE
/// and does not hang.
fn drain(r: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.take(OUTPUT_CAP as u64 + 1).read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx
}

/// Classifies a `gh api` that exited with an error, by the text `gh` puts on stderr.
pub(crate) fn api_failure(stderr: &str) -> HostError {
    let m = stderr.to_lowercase();
    let offline = [
        "error connecting to",
        "dial tcp",
        "no such host",
        "check your internet connection",
    ];
    if m.contains("rate limit") {
        // A 403 for a limit is not a lack of access.
        HostError::RateLimited
    } else if m.contains("gh auth login") || m.contains("(http 401)") {
        HostError::Unavailable
    } else if m.contains("(http 404)") || m.contains("(http 403)") {
        HostError::NotFound
    } else if offline.iter().any(|o| m.contains(o)) {
        HostError::Offline
    } else {
        HostError::Failed(short(stderr))
    }
}

/// Short text for `HostError::Failed`: first non-empty line, without control characters, up to 300.
pub(crate) fn short(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(REASON_CAP)
        .collect()
}
