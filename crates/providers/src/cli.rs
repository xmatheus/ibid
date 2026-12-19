//! Fronteira de processo: sem shell, prompt só por stdin, ambiente e cwd isolados,
//! tempo limite que mata o grupo de processos inteiro.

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
/// Teto de leitura de cada saída do filho; stdout acima disso é falha.
const OUTPUT_CAP: usize = 8 * 1024 * 1024;

pub(crate) struct Output {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Diretório vazio só nosso (aleatório, 0700, criação exclusiva, removido ao sair), em vez do cwd do usuário
/// (o CLI descobre CLAUDE.md, git e arquivos a partir dele).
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

/// Variáveis que não podem chegar ao CLI: o produto usa o login da assinatura, e uma chave de API herdada
/// moveria a cobrança; as `CLAUDE*` descrevem a sessão que nos chamou.
fn is_stripped(name: &str) -> bool {
    // CLAUDE_CODE_OAUTH_TOKEN é o token da assinatura: fica.
    name.starts_with("CLAUDECODE")
        || (name.starts_with("CLAUDE_CODE_") && name != "CLAUDE_CODE_OAUTH_TOKEN")
        || name == "ANTHROPIC_API_KEY"
        || name == "ANTHROPIC_AUTH_TOKEN"
}

/// Roda e devolve só o stdout; saída ≠ 0 vira erro com o stderr.
#[cfg(test)]
pub(crate) fn run(
    program: &Path,
    args: &[String],
    stdin: &str,
    timeout: Duration,
) -> Result<String, StructurerError> {
    run_until(program, args, stdin, timeout, &Cancel::default())
}

/// `run` que a bandeira corta (o grupo do programa é morto).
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

/// `extra_env`: variáveis a acrescentar antes da limpeza (existe para os testes provarem a limpeza).
pub(crate) fn run_raw(
    program: &Path,
    args: &[String],
    stdin: &str,
    timeout: Duration,
    cancel: &Cancel,
    cwd: &Path,
    extra_env: &[(&str, &str)],
) -> Result<Output, StructurerError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // shortcut: filho em grupo próprio não recebe o Ctrl-C do terminal, e um neto com `setsid`
        // escapa do kill do grupo; subir para cgroup/job se isso importar.
        .process_group(0);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let names: Vec<OsString> = std::env::vars_os()
        .map(|(k, _)| k)
        .chain(extra_env.iter().map(|(k, _)| OsString::from(k)))
        .collect();
    for k in names {
        if k.to_str().is_some_and(is_stripped) {
            cmd.env_remove(k);
        }
    }
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied => {
            StructurerError::Unavailable
        }
        _ => StructurerError::Failed(cap(&e.to_string())),
    })?;

    let deadline = Instant::now() + timeout;
    let mut sin = child.stdin.take().expect("stdin piped");
    let bytes = stdin.as_bytes().to_vec();
    // Thread própria: o filho pode não ler tudo (ou travar) sem prender o chamador.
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
            // Só com o filho ainda rodando (não recolhido): o grupo é o que criamos aqui.
            Ok(None) if cancel.cancelled() => {
                kill_group(&mut child);
                return Err(StructurerError::Cancelled);
            }
            Ok(None) if Instant::now() >= deadline => return Err(timed_out(&mut child)),
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(StructurerError::Failed(cap(&e.to_string()))),
        }
    };
    // Um neto que herdou o pipe não pode segurar a leitura além do prazo.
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

/// Mata o grupo (o filho é líder do próprio grupo) e recolhe o filho. `unsafe` é proibido no workspace,
/// então o sinal vai pelo programa `kill`.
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

pub(crate) fn cap(s: &str) -> String {
    s.trim().chars().take(ERROR_TEXT_CAP).collect()
}

/// Login ou rede fora do ar não é falha da resposta: o provedor está indisponível, e a causa vai
/// junto para a janela dizer o que fazer.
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
    // A rede vence o login: sem rede, renovar o login também falha, e "/login" não resolveria.
    if network.iter().any(|n| m.contains(n)) {
        StructurerError::Offline
    } else if login.iter().any(|n| m.contains(n)) {
        StructurerError::LoggedOut
    } else {
        StructurerError::Failed(cap(message))
    }
}
