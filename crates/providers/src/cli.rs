//! Process boundary: no shell, prompt only through stdin, isolated environment and cwd,
//! a timeout that kills the whole process group.

use ibid_core::ports::{Cancel, StructurerError};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

const ERROR_TEXT_CAP: usize = 2000;
/// Cap on reading each output of the child; stdout above it is a failure.
const OUTPUT_CAP: usize = 8 * 1024 * 1024;

pub(crate) struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// An empty directory of our own (random, 0700, exclusive creation, removed on exit), instead of
/// the user's cwd (the CLI discovers CLAUDE.md, git and files from it).
pub(crate) fn isolated_dir() -> Result<PathBuf, StructurerError> {
    static DIR: OnceLock<Result<tempfile::TempDir, String>> = OnceLock::new();
    DIR.get_or_init(|| {
        tempfile::Builder::new()
            .prefix("ibid-providers-")
            .tempdir()
            .map_err(|e| e.to_string())
    })
    .as_ref()
    .map(|d| d.path().to_path_buf())
    .map_err(|e| StructurerError::Failed(cap(e)))
}

/// Variables that must not reach the CLI: the product uses the subscription login, and an
/// inherited API key would move the billing; the `CLAUDE*` ones describe the session that
/// called us.
pub(crate) fn is_stripped(name: &str) -> bool {
    // CLAUDE_CODE_OAUTH_TOKEN is the subscription token: it stays.
    name.starts_with("CLAUDECODE")
        || (name.starts_with("CLAUDE_CODE_") && name != "CLAUDE_CODE_OAUTH_TOKEN")
        || name == "ANTHROPIC_API_KEY"
        || name == "ANTHROPIC_AUTH_TOKEN"
        // The other programs' own switches (server, configuration, API key); OpenCode's key stays,
        // because it is a login of its own.
        || (name.starts_with("OPENCODE_") && name != "OPENCODE_API_KEY")
        || ["CURSOR_", "GROK_BUILD_", "ANTIGRAVITY_", "AGY_", "GEMINI_API_KEY"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// Runs and returns only stdout; an exit code ≠ 0 becomes an error with the stderr.
#[cfg(test)]
pub(crate) fn run(
    program: &Path,
    args: &[String],
    stdin: &str,
    timeout: Duration,
) -> Result<String, StructurerError> {
    run_until(program, args, stdin, timeout, &Cancel::default())
}

/// `run` that the flag cuts short (the program's group is killed).
pub(crate) fn run_until(
    program: &Path,
    args: &[String],
    stdin: &str,
    timeout: Duration,
    cancel: &Cancel,
) -> Result<String, StructurerError> {
    let o = run_raw(program, args, stdin, timeout, cancel, &isolated_dir()?, &[])?;
    if o.ok {
        Ok(o.stdout)
    } else {
        Err(classify_failure(&o.stderr))
    }
}

/// `env`: what this program needs, set after the cleanup.
pub(crate) fn run_raw(
    program: &Path,
    args: &[String],
    stdin: &str,
    timeout: Duration,
    cancel: &Cancel,
    cwd: &Path,
    env: &[(&str, OsString)],
) -> Result<Output, StructurerError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // shortcut: a child in its own group does not receive the terminal's Ctrl-C, and a
        // grandchild with `setsid` escapes the group kill; move up to cgroup/job if that matters.
        .process_group(0);
    for (k, _) in std::env::vars_os() {
        if k.to_str().is_some_and(is_stripped) {
            cmd.env_remove(k);
        }
    }
    cmd.envs(env.iter().map(|(k, v)| (k, v)));
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            StructurerError::Unavailable
        }
        _ => StructurerError::Failed(cap(&e.to_string())),
    })?;

    let deadline = Instant::now() + timeout;
    let mut sin = child.stdin.take().expect("stdin piped");
    let bytes = stdin.as_bytes().to_vec();
    // Own thread: the child may not read everything (or may hang) without holding the caller.
    thread::spawn(move || {
        let _ = sin.write_all(&bytes);
    });
    let out = drain(child.stdout.take().expect("stdout piped"));
    let err = drain(child.stderr.take().expect("stderr piped"));

    let timed_out = |child: &mut Child| {
        kill_group(child);
        StructurerError::Timeout
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            // Only with the child still running (not reaped): the group is the one we created here.
            Ok(None) if cancel.cancelled() => {
                kill_group(&mut child);
                return Err(StructurerError::Cancelled);
            }
            Ok(None) if Instant::now() >= deadline => return Err(timed_out(&mut child)),
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(StructurerError::Failed(cap(&e.to_string()))),
        }
    };
    // A grandchild that inherited the pipe cannot hold the read past the deadline.
    let left = |d: Instant| d.saturating_duration_since(Instant::now());
    let (Ok(out), Ok(err)) = (
        out.recv_timeout(left(deadline)),
        err.recv_timeout(left(deadline)),
    ) else {
        return Err(timed_out(&mut child));
    };
    if out.len() > OUTPUT_CAP {
        return Err(StructurerError::Failed(
            "model output over 8 MB, discarded".into(),
        ));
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

pub(crate) fn cap(s: &str) -> String {
    s.trim().chars().take(ERROR_TEXT_CAP).collect()
}

/// A login or network outage is not a failure of the answer: the provider is unavailable, and the
/// cause goes along so the window can say what to do.
pub(crate) fn classify_failure(message: &str) -> StructurerError {
    let m = message.to_lowercase();
    let login = ["login", "logged in", "authenticat"];
    let network = [
        "network",
        "econnrefused",
        "enotfound",
        "could not resolve",
        "etimedout",
        "eai_again",
    ];
    // The network wins over the login: offline, renewing the login fails too, and "/login"
    // would not help.
    if network.iter().any(|n| m.contains(n)) {
        StructurerError::Offline
    } else if login.iter().any(|n| m.contains(n)) {
        StructurerError::LoggedOut
    } else {
        StructurerError::Failed(cap(message))
    }
}
