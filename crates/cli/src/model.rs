//! Qual `Model` o CLI usa: o claude de verdade ou, nos testes, um arquivo no lugar do modelo.

use crate::messages;
use ibid_core::ports::Store;
use ibid_core::usecases as settings;
use ibid_providers::{CliStructurer, detect};
pub use ibid_providers::{DEFAULT_MODEL, Model, kind_named};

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
    let name = settings::provider(store)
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
    let m = settings::model(store)
        .await
        .map_err(|e| messages::store(&e))?;
    Ok(m.unwrap_or_else(|| DEFAULT_MODEL.into()))
}
