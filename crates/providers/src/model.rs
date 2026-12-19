//! O modelo das raízes de composição (CLI e janela): o CLI de verdade ou, em build de depuração,
//! um arquivo ou um erro no lugar dele. Quem escolhe a variante é a raiz.

use crate::{CliStructurer, ProviderKind};
use ibid_core::ports::{Cancel, Structurer, StructurerError};
use std::path::PathBuf;

/// O modelo quando a configuração `model` não diz outro.
pub const DEFAULT_MODEL: &str = "sonnet";

pub enum Model {
    Cli(CliStructurer),
    /// `IBID_FAKE_RESPONSE` (só em build de depuração): o conteúdo do arquivo é a resposta, lido a
    /// cada chamada. Sem o arquivo, o modelo está "indisponível".
    File(PathBuf),
    /// `IBID_FAKE_ERROR` (só em build de depuração): o provedor falha com este texto.
    Failing(String),
}

impl Model {
    /// A bandeira que corta a chamada em curso; só o programa de verdade tem o que cortar.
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

/// O provedor pelo nome da configuração (`claude`) ou do programa (`cursor-agent`).
pub fn kind_named(name: &str) -> Option<ProviderKind> {
    [
        ProviderKind::Claude,
        ProviderKind::OpenCode,
        ProviderKind::Cursor,
    ]
    .into_iter()
    .find(|k| k.name() == name || k.program() == name)
}
