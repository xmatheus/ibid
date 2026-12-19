//! A porta `Structurer` do CLI: o claude de verdade ou, nos testes, um arquivo no lugar do modelo.

use crate::messages;
use ibid_core::ports::{Store, Structurer, StructurerError};
use ibid_providers::{CliStructurer, ProviderKind, detect};
use std::path::PathBuf;

pub const DEFAULT_MODEL: &str = "sonnet";

pub enum Model {
    Cli(CliStructurer),
    /// `IBID_FAKE_RESPONSE` (só em build de depuração): o conteúdo do arquivo é a resposta, lido a
    /// cada chamada. Sem o arquivo, o modelo está "indisponível".
    File(PathBuf),
    /// `IBID_FAKE_ERROR` (só em build de depuração): o provedor falha com este texto.
    Failing(String),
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

pub fn kind_named(name: &str) -> Option<ProviderKind> {
    [
        ProviderKind::Claude,
        ProviderKind::OpenCode,
        ProviderKind::Cursor,
    ]
    .into_iter()
    .find(|k| k.name() == name || k.program() == name)
}

/// O modelo a usar, ou o motivo (em pt-BR) de não haver um.
pub async fn load<S: Store>(store: &S) -> Result<Model, String> {
    #[cfg(debug_assertions)]
    if let Some(text) = std::env::var_os("IBID_FAKE_ERROR") {
        return Ok(Model::Failing(text.to_string_lossy().into_owned()));
    }
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("IBID_FAKE_RESPONSE") {
        return Ok(Model::File(p.into()));
    }
    let name = store
        .setting("provider")
        .await
        .map_err(|e| messages::store(&e))?;
    let Some(kind) = name.as_deref().and_then(kind_named) else {
        return Err(messages::NO_PROVIDER.into());
    };
    let found = detect().into_iter().find(|d| d.kind == kind);
    let Some(found) = found else {
        return Err(messages::program_missing(kind.program()));
    };
    let model = configured_model(store).await?;
    Ok(Model::Cli(CliStructurer::from_detected(&found, &model)))
}

pub async fn configured_model<S: Store>(store: &S) -> Result<String, String> {
    let m = store
        .setting("model")
        .await
        .map_err(|e| messages::store(&e))?;
    Ok(m.unwrap_or_else(|| DEFAULT_MODEL.into()))
}
