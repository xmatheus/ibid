//! The model of the composition roots (CLI and window): the real CLI or, in a debug build,
//! a file or an error in its place. The root chooses the variant.

use crate::{CliStructurer, ProviderKind};
use ibid_core::ports::{Cancel, Structurer, StructurerError};
use std::path::PathBuf;

/// Claude Code's model when the `model` setting says no other.
pub const DEFAULT_MODEL: &str = "sonnet";
/// «Automatic»: the program picks (no `--model`). Its other models change with the account.
pub const AUTO_MODEL: &str = "auto";

pub fn default_model(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Claude => DEFAULT_MODEL,
        _ => AUTO_MODEL,
    }
}

pub enum Model {
    Cli(CliStructurer),
    /// `IBID_FAKE_RESPONSE` (debug build only): the file's content is the answer, read on every
    /// call. Without the file, the model is "unavailable".
    File(PathBuf),
    /// `IBID_FAKE_ERROR` (debug build only): the provider fails with this text.
    Failing(String),
}

impl Model {
    /// The flag that cuts the call in progress; only the real program has something to cut.
    pub fn with_cancel(self, c: Cancel) -> Self {
        match self {
            Model::Cli(cli) => Model::Cli(cli.with_cancel(c)),
            other => other,
        }
    }
}

impl Structurer for Model {
    async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError> {
        match self {
            Model::Cli(c) => c.complete(prompt, images).await,
            Model::File(p) => std::fs::read_to_string(p).map_err(|_| StructurerError::Unavailable),
            Model::Failing(text) => Err(StructurerError::Failed(text.clone())),
        }
    }

    fn identity(&self) -> (String, String) {
        match self {
            Model::Cli(c) => c.identity(),
            Model::File(_) | Model::Failing(_) => ("fake".into(), "fake".into()),
        }
    }

    fn accepts_images(&self) -> bool {
        matches!(self, Model::Cli(c) if c.accepts_images())
    }
}

/// The provider by configuration name (`claude`) or program name (`cursor-agent`).
pub fn kind_named(name: &str) -> Option<ProviderKind> {
    ProviderKind::ALL
        .into_iter()
        .find(|k| k.name() == name || k.program() == name)
}
