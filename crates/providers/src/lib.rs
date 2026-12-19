//! Adapters of the `Structurer` port that call the already-installed model CLI.
//!
//! Only Claude Code is enabled (see `ProviderKind::unsupported_reason`).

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

    /// `None` = can be used; `Some(reason)` = not used because there is no way to turn the tools
    /// off.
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

/// Models offered. Claude: fixed list; the others have no enabled adapter (`Unavailable`).
pub fn models(kind: ProviderKind) -> Result<Vec<String>, StructurerError> {
    match kind {
        // From the smallest to the largest: the order the window shows them in.
        ProviderKind::Claude => Ok(["haiku", "sonnet", "opus"].map(String::from).to_vec()),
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

    /// To use a specific path (or a fake executable in tests).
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

    /// The flag that cuts the call in progress: the program's process group is killed.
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
        // Exit code ≠ 0: the envelope on stdout carries the reason (read as on exit 0); without
        // it, stderr.
        if claude::claude_error_reason(&o.stdout).is_some() {
            return claude::claude_text(&o.stdout);
        }
        Err(cli::classify_failure(&o.stderr))
    }

    fn identity(&self) -> (String, String) {
        (self.kind.name().to_string(), self.model.clone())
    }

    /// `--input-format stream-json` exists, but the message schema is not in the help:
    /// images stay off until checked with a real call.
    fn accepts_images(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
