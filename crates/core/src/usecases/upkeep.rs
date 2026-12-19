//! Regras de manutenção que a janela aplicava direto na porta `Store`: o que apagar muda, as
//! notas paradas por falta de resposta do modelo, o erro do ibid, a nota apagada no meio e a
//! leitura mais antiga dos repositórios.

use chrono::{DateTime, Utc};

use crate::host::RepoRef;
use crate::ids::{ClaimId, MessageId};
use crate::model::{MessageState, StructureFailure};
use crate::ports::{Clock, Repos, Store, StoreError};

/// As notas cujos cartões mudam quando `id` é apagada: as que apontam para os itens dela
/// (substituem, concluem ou relacionam) e as que têm itens que voltam a valer. Cada uma uma vez,
/// sem `id`. Chame antes de apagar.
pub async fn purge_touches<S: Store>(
    store: &S,
    id: MessageId,
) -> Result<Vec<MessageId>, StoreError> {
    let back = super::purge_preview(store, id).await?;
    let own: Vec<ClaimId> = store
        .claims_of_message(id)
        .await?
        .iter()
        .map(|c| c.id)
        .collect();
    let mut out: Vec<MessageId> = store
        .relations_touching(&own)
        .await?
        .into_iter()
        .filter(|r| own.contains(&r.to))
        .map(|r| r.message)
        .chain(back.comes_back.iter().map(|c| c.message))
        .filter(|m| *m != id)
        .collect();
    out.sort_by_key(|m| m.0);
    out.dedup();
    Ok(out)
}

/// Entre as `scan` mais recentes, da mais antiga para a mais nova, as que ficaram sem resposta
/// do modelo (indisponível, deslogado, sem rede, demorou demais), com o motivo.
pub async fn stalled<S: Store>(
    store: &S,
    scan: usize,
) -> Result<Vec<(MessageId, StructureFailure)>, StoreError> {
    let mut out = Vec::new();
    for m in store.messages_before(None, scan).await? {
        let MessageState::Unstructured(why) = store.message_state(m.id).await? else {
            continue;
        };
        match why {
            StructureFailure::ProviderUnavailable
            | StructureFailure::ProviderLoggedOut
            | StructureFailure::ProviderOffline
            | StructureFailure::Timeout => out.push((m.id, why)),
            StructureFailure::InvalidResponse
            | StructureFailure::Internal
            | StructureFailure::Cancelled => {}
        }
    }
    Ok(out)
}

/// A nota fica "Não organizada" por um erro do próprio ibid e sai da fila.
pub async fn mark_internal<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), StoreError> {
    let broke = MessageState::Unstructured(StructureFailure::Internal);
    store.set_message_state(id, broke, clock.now()).await
}

/// A nota fica "Não organizada" porque a pessoa cancelou; só se ainda está Waiting.
pub async fn mark_cancelled<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), StoreError> {
    // Organizada, ou já decidida por outro caminho: o cancelar não fez nada.
    if store.message_state(id).await? != MessageState::Waiting {
        return Ok(());
    }
    let cancelled = MessageState::Unstructured(StructureFailure::Cancelled);
    store.set_message_state(id, cancelled, clock.now()).await
}

/// A nota foi apagada (enquanto o modelo pensava, por exemplo).
pub async fn gone<S: Store>(store: &S, id: MessageId) -> Result<bool, StoreError> {
    match store.message(id).await {
        Ok(_) => Ok(false),
        Err(StoreError::NotFound) => Ok(true),
        Err(e) => Err(e),
    }
}

/// A leitura bem-sucedida mais antiga entre estes repositórios; `None` se algum nunca foi lido.
pub async fn oldest_read<S: Repos>(
    store: &S,
    repos: &[RepoRef],
) -> Result<Option<DateTime<Utc>>, StoreError> {
    let mut oldest: Option<DateTime<Utc>> = None;
    for repo in repos {
        let Some(at) = store.last_read(repo).await? else {
            return Ok(None);
        };
        oldest = Some(oldest.map_or(at, |o| o.min(at)));
    }
    Ok(oldest)
}
