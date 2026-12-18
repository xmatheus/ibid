//! Fronteira de processo: sem shell, prompt só por stdin, tempo limite com kill + wait.

use ibid_core::ports::StructurerError;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) fn run(
    program: &Path,
    args: &[String],
    stdin: &str,
    timeout: Duration,
) -> Result<String, StructurerError> {
    let mut child = spawn(program, args).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            StructurerError::Unavailable
        }
        _ => StructurerError::Failed(e.to_string()),
    })?;

    let mut sin = child.stdin.take().expect("stdin piped");
    let bytes = stdin.as_bytes().to_vec();
    // Thread própria: o filho pode não ler tudo (ou travar) sem prender o chamador.
    thread::spawn(move || {
        let _ = sin.write_all(&bytes);
    });
    let out = drain(child.stdout.take().expect("stdout piped"));
    let err = drain(child.stderr.take().expect("stderr piped"));

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(StructurerError::Timeout);
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(StructurerError::Failed(e.to_string())),
        }
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    if status.success() {
        Ok(String::from_utf8_lossy(&out).into_owned())
    } else {
        Err(classify_failure(&String::from_utf8_lossy(&err)))
    }
}

/// ETXTBSY: outro thread ainda tem o executável aberto para escrita (acontece com scripts recém-gravados).
fn spawn(program: &Path, args: &[String]) -> std::io::Result<std::process::Child> {
    let mut tries = 0;
    loop {
        let r = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        match r {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                thread::sleep(Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

fn drain(mut r: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.read_to_end(&mut buf);
        buf
    })
}

/// Rede ou login fora do ar não é falha da resposta: é provedor indisponível.
pub(crate) fn classify_failure(message: &str) -> StructurerError {
    let m = message.to_lowercase();
    let needles = [
        "login",
        "logged in",
        "authenticat",
        "network",
        "econnrefused",
        "enotfound",
        "could not resolve",
    ];
    if needles.iter().any(|n| m.contains(n)) {
        StructurerError::Unavailable
    } else {
        StructurerError::Failed(message.trim().to_string())
    }
}
