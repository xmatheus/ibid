//! Os ajustes da pessoa: o programa de modelo, o modelo e as orientações. Único lugar que conhece
//! as chaves com que a `Store` os guarda.

use crate::ports::{Clock, Store, StoreError};
use crate::prompt::DEFAULT_GUIDANCE;

const PROVIDER: &str = "provider";
const MODEL: &str = "model";
/// Vazio = as orientações do ibid (`DEFAULT_GUIDANCE`).
const GUIDANCE: &str = "default_prompt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuidanceError {
    /// Só espaços: para voltar ao padrão, `reset_guidance`.
    Empty,
    Store(StoreError),
}

impl From<StoreError> for GuidanceError {
    fn from(e: StoreError) -> Self {
        GuidanceError::Store(e)
    }
}

pub async fn provider<S: Store>(store: &S) -> Result<Option<String>, StoreError> {
    store.setting(PROVIDER).await
}

pub async fn model<S: Store>(store: &S) -> Result<Option<String>, StoreError> {
    store.setting(MODEL).await
}

/// As orientações guardadas; None = as do ibid (nunca guardadas, ou guardadas vazias).
pub async fn guidance<S: Store>(store: &S) -> Result<Option<String>, StoreError> {
    Ok(store
        .setting(GUIDANCE)
        .await?
        .filter(|g| !g.trim().is_empty()))
}

pub async fn save_provider<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<(), StoreError> {
    store.set_setting(PROVIDER, name, clock.now()).await
}

pub async fn save_model<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<(), StoreError> {
    store.set_setting(MODEL, name, clock.now()).await
}

/// Guarda as orientações. Texto igual ao padrão (sem contar espaços nas pontas) é guardado como o
/// padrão: se o padrão mudar numa versão nova, quem não o editou recebe o novo.
pub async fn save_guidance<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    text: &str,
) -> Result<(), GuidanceError> {
    if text.trim().is_empty() {
        return Err(GuidanceError::Empty);
    }
    if text.trim() == DEFAULT_GUIDANCE.trim() {
        return Ok(reset_guidance(store, clock).await?);
    }
    Ok(store.set_setting(GUIDANCE, text, clock.now()).await?)
}

pub async fn reset_guidance<S: Store, C: Clock>(store: &S, clock: &C) -> Result<(), StoreError> {
    store.set_setting(GUIDANCE, "", clock.now()).await
}
