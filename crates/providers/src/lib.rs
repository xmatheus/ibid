//! Adapters of the `Structurer` port that call the already-installed model CLI, always with its
//! tools off (`claude`, `agents`).

mod agents;
mod choice;
mod claude;
mod cli;
mod detect;
mod model;

use ibid_core::ports::{Cancel, Structurer, StructurerError};
use std::path::PathBuf;
use std::time::Duration;

pub use choice::{ChoiceError, Installed, installed_in, model_choice, provider_choice};
pub use detect::{
    Detected, detect, detect_in, detect_kind_in, detect_kind_in_cancellable, list_models,
};
pub use model::{AUTO_MODEL, DEFAULT_MODEL, Model, default_model, kind_named};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Claude,
    OpenCode,
    Cursor,
    Antigravity,
}

impl ProviderKind {
    /// In the order the lists show them, which is also the order the first start picks from.
    pub const ALL: [ProviderKind; 4] = [
        Self::Claude,
        Self::OpenCode,
        Self::Cursor,
        Self::Antigravity,
    ];

    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor-agent",
            Self::Antigravity => "agy",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor",
            Self::Antigravity => "antigravity",
        }
    }
}

/// The models ibid knows without asking: only Claude Code's, from the smallest to the largest (the
/// order the window shows them in). The others' depend on the account: `list_models` asks.
pub fn known_models(kind: ProviderKind) -> Option<Vec<String>> {
    (kind == ProviderKind::Claude).then(|| ["haiku", "sonnet", "opus"].map(String::from).to_vec())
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
        let place = agents::place(self.kind)?;
        let o = cli::run_raw(
            &self.program,
            &agents::args(self.kind, &self.model),
            &agents::stdin(self.kind, prompt),
            self.timeout,
            &self.cancel,
            &place.cwd,
            &place.env,
        )?;
        // Exit code ≠ 0: the envelope on stdout carries the reason (read as on exit 0); without
        // it, stderr.
        if !o.ok && self.kind == ProviderKind::Claude {
            return match claude::claude_error_reason(&o.stdout) {
                Some(_) => claude::claude_text(&o.stdout),
                None => Err(cli::classify_failure(&o.stderr)),
            };
        }
        match agents::answer(self.kind, &o.stdout) {
            Some(Ok(text)) if o.ok => Ok(text),
            Some(Err(e)) => Err(e),
            _ if !o.stderr.trim().is_empty() => Err(cli::classify_failure(&o.stderr)),
            _ => Err(StructurerError::Failed(format!(
                "{}: no answer in the output",
                self.kind.name()
            ))),
        }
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
