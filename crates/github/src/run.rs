//! Fronteira de processo (mesmo desenho de `ibid-providers/src/cli.rs`): sem shell, stdin fechado,
//! grupo de processos próprio, prazo que mata o grupo inteiro, leitura limitada.

use ibid_core::ports::{Cancel, HostError};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// Teto de leitura de cada saída do filho; stdout acima disso é falha.
const OUTPUT_CAP: usize = 32 * 1024 * 1024;
const REASON_CAP: usize = 300;
const DRAIN_GRACE: Duration = Duration::from_millis(200);

pub(crate) struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Roda `gh` com o ambiente herdado (HOME, config, `GH_TOKEN`), sem pager, cor nem perguntas.
pub(crate) fn run(
    program: &Path,
    args: &[&str],
    timeout: Duration,
    cancel: &Cancel,
) -> Result<Output, HostError> {
    let mut child = Command::new(program)
        .args(args)
        .env("GH_PAGER", "")
        .env("PAGER", "cat")
        .env("NO_COLOR", "1")
        .env("GH_PROMPT_DISABLED", "1")
        // GH_DEBUG (ou o antigo DEBUG) faria o gh escrever a conversa HTTP no stderr, que vira texto de erro.
        .env("GH_DEBUG", "0")
        .env_remove("DEBUG")
        // O gh não deve tirar contexto (repositório git, config local) do cwd de quem nos chamou.
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // shortcut: um neto com `setsid` escapa do kill do grupo; subir para cgroup se isso importar.
        .process_group(0)
        .spawn()
        // O texto do sistema não chega à pessoa: o gh não pôde ser rodado.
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
            // Só com o filho ainda rodando (não recolhido): o grupo é o que criamos aqui.
            Ok(None) if cancel.cancelled() => {
                kill_group(&mut child);
                return Err(HostError::Cancelled);
            }
            // Vencido o prazo, uma última olhada: o filho pode ter acabado agora mesmo.
            Ok(None) if Instant::now() >= deadline => match child.try_wait() {
                Ok(Some(s)) => break s,
                _ => return Err(timed_out(&mut child)),
            },
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => return Err(HostError::Failed(String::new())),
        }
    };
    // Um neto que herdou o cano não pode segurar a leitura além do prazo; uma folga curta deixa as
    // threads de leitura terminarem quando o filho acabou bem em cima do prazo.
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

/// Mata o grupo (o filho é líder do próprio grupo) e recolhe o filho. `unsafe` é proibido no
/// workspace, então o sinal vai pelo programa `kill`.
fn kill_group(child: &mut Child) {
    let _ = Command::new(kill_program())
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// O programa `kill` por caminho absoluto: um `kill` no PATH (de quem nos chamou) nunca é o que roda.
pub(crate) fn kill_program() -> &'static Path {
    let usr = Path::new("/usr/bin/kill");
    [Path::new("/bin/kill"), usr]
        .into_iter()
        .find(|p| p.is_file())
        // Nenhum dos dois: o `kill` falha e só o líder morre (`child.kill()`); os netos sobram.
        .unwrap_or(usr)
}

/// Lê até `OUTPUT_CAP` + 1 bytes e fecha o cano: quem escreve mais recebe EPIPE e não trava.
fn drain(r: impl Read + Send + 'static) -> Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = r.take(OUTPUT_CAP as u64 + 1).read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx
}

/// Classifica um `gh api` que saiu com erro, pelo texto que o `gh` põe no stderr.
pub(crate) fn api_failure(stderr: &str) -> HostError {
    let m = stderr.to_lowercase();
    let offline = [
        "error connecting to",
        "dial tcp",
        "no such host",
        "check your internet connection",
    ];
    if m.contains("rate limit") {
        // Um 403 de limite não é falta de acesso.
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

/// Texto curto para `HostError::Failed`: primeira linha não vazia, sem caracteres de controle, até 300.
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
