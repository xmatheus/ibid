//! Adaptadores da porta `Structurer` que chamam o CLI de modelo já instalado.
//!
//! Só o Claude Code está habilitado: opencode e cursor-agent não têm modo sem
//! ferramentas confirmado pelo `--help` (ver `ProviderKind::unsupported_reason`).

mod claude;
mod cli;
mod detect;

use ibid_core::ports::{Structurer, StructurerError};
use std::path::PathBuf;
use std::time::Duration;

pub use detect::{Detected, detect};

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

/// Modelos oferecidos. Claude: lista fixa; os demais não têm adaptador habilitado.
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
}

impl CliStructurer {
    pub fn new(kind: ProviderKind, model: &str) -> Self {
        Self::with_program(kind, kind.program(), model)
    }

    /// Para usar um caminho específico (ou um executável falso nos testes).
    pub fn with_program(kind: ProviderKind, program: impl Into<PathBuf>, model: &str) -> Self {
        Self {
            kind,
            program: program.into(),
            model: model.to_string(),
            timeout: Duration::from_secs(90),
        }
    }

    pub fn with_timeout(mut self, t: Duration) -> Self {
        self.timeout = t;
        self
    }
}

impl Structurer for CliStructurer {
    async fn complete(&self, prompt: &str, _images: &[Vec<u8>]) -> Result<String, StructurerError> {
        if let Some(reason) = self.kind.unsupported_reason() {
            return Err(StructurerError::Failed(format!("unsupported: {reason}")));
        }
        let args = claude::claude_args(&self.model);
        let out = cli::run(&self.program, &args, prompt, self.timeout)?;
        claude::claude_text(&out)
    }

    fn identity(&self) -> (String, String) {
        (self.kind.name().to_string(), self.model.clone())
    }

    /// `claude --help` só documenta texto em `-p`; imagem exigiria stream-json não documentado.
    fn accepts_images(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
