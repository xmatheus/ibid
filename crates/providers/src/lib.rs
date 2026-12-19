//! Adaptadores da porta `Structurer` que chamam o CLI de modelo já instalado.
//!
//! Só o Claude Code está habilitado (ver `ProviderKind::unsupported_reason`).

mod choice;
mod claude;
mod cli;
mod detect;
mod model;

use ibid_core::ports::{Cancel, Structurer, StructurerError};
use std::path::PathBuf;
use std::time::Duration;

pub use choice::{ChoiceError, Installed, installed_in, model_choice, provider_choice};
pub use detect::{Detected, detect, detect_in, detect_kind_in, detect_kind_in_cancellable};
pub use model::{DEFAULT_MODEL, Model, kind_named};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Claude,
    OpenCode,
    Cursor,
}

impl ProviderKind {
    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor-agent",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor",
        }
    }

    /// `None` = pode ser usado; `Some(motivo)` = não é usado porque não há como desligar as ferramentas.
    pub fn unsupported_reason(self) -> Option<&'static str> {
        match self {
            Self::Claude => None,
            Self::OpenCode => Some(
                "`opencode run --help` não tem opção para desligar ferramentas (só --agent e --auto)",
            ),
            Self::Cursor => Some(
                "`cursor-agent -p` \"has access to all tools, including write and shell\"; --mode ask é só leitura e o prompt por stdin não está documentado",
            ),
        }
    }
}

/// Modelos oferecidos. Claude: lista fixa; os demais não têm adaptador habilitado (`Unavailable`).
pub fn models(kind: ProviderKind) -> Result<Vec<String>, StructurerError> {
    match kind {
        ProviderKind::Claude => Ok(["sonnet", "haiku", "opus"].map(String::from).to_vec()),
        _ => Err(StructurerError::Unavailable),
    }
}

pub struct CliStructurer {
    kind: ProviderKind,
    program: PathBuf,
    model: String,
    timeout: Duration,
    cancel: Cancel,
}

impl CliStructurer {
    pub fn new(kind: ProviderKind, model: &str) -> Self {
        Self::with_program(kind, kind.program(), model)
    }

    pub fn from_detected(d: &Detected, model: &str) -> Self {
        Self::with_program(d.kind, d.path.clone(), model)
    }

    /// Para usar um caminho específico (ou um executável falso nos testes).
    pub fn with_program(kind: ProviderKind, program: impl Into<PathBuf>, model: &str) -> Self {
        Self {
            kind,
            program: program.into(),
            model: model.to_string(),
            timeout: Duration::from_secs(90),
            cancel: Cancel::default(),
        }
    }

    pub fn with_timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }

    /// A bandeira que corta a chamada em curso: o grupo de processos do programa é morto.
    pub fn with_cancel(mut self, c: Cancel) -> Self {
        self.cancel = c;
        self
    }
}

impl Structurer for CliStructurer {
    async fn complete(&self, prompt: &str, _images: &[Vec<u8>]) -> Result<String, StructurerError> {
        if self.kind.unsupported_reason().is_some() {
            return Err(StructurerError::Unavailable);
        }
        let args = claude::claude_args(&self.model);
        let o = cli::run_raw(
            &self.program,
            &args,
            prompt,
            self.timeout,
            &self.cancel,
            &cli::isolated_dir()?,
            &[],
        )?;
        if o.ok {
            return claude::claude_text(&o.stdout);
        }
        // Saída ≠ 0: o envelope em stdout traz o motivo (lido como na saída 0); sem ele, o stderr.
        if claude::claude_error_reason(&o.stdout).is_some() {
            return claude::claude_text(&o.stdout);
        }
        Err(cli::classify_failure(&o.stderr))
    }

    fn identity(&self) -> (String, String) {
        (self.kind.name().to_string(), self.model.clone())
    }

    /// `--input-format stream-json` existe, mas o esquema da mensagem não está no help:
    /// imagens ficam desligadas até serem conferidas com uma chamada real.
    fn accepts_images(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
