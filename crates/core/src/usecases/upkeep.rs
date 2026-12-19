//! Maintenance rules that the window used to apply straight on the `Store` port: what deleting
//! changes, notes stalled for lack of a model response, ibid's error, the note deleted midway and
//! the oldest read of the repositories.

use chrono::{DateTime, Utc};

use crate::host::RepoRef;
use crate::ids::{ClaimId, MessageId};
use crate::model::{MessageState, StructureFailure};
use crate::ports::{Clock, Repos, Store, StoreError};

/// The notes whose cards change when `id` is deleted: those that point to its items (supersede,
/// complete or relate) and those that have items that return to effect. Each one once, without
/// `id`. Call before deleting.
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

/// Among the `scan` most recent, from oldest to newest, those left with no response from the model
/// (unavailable, logged out, offline, took too long), with the reason.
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

/// The note stays "Não organizada" because of an error in ibid itself and leaves the queue.
pub async fn mark_internal<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), StoreError> {
    let broke = MessageState::Unstructured(StructureFailure::Internal);
    store.set_message_state(id, broke, clock.now()).await
}

/// The note stays "Não organizada" because the person cancelled; only if it is still Waiting.
pub async fn mark_cancelled<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), StoreError> {
    // Organized, or already decided another way: the cancel did nothing.
    if store.message_state(id).await? != MessageState::Waiting {
        return Ok(());
    }
    let cancelled = MessageState::Unstructured(StructureFailure::Cancelled);
    store.set_message_state(id, cancelled, clock.now()).await
}

/// The note was deleted (while the model was thinking, for example).
pub async fn gone<S: Store>(store: &S, id: MessageId) -> Result<bool, StoreError> {
    match store.message(id).await {
        Ok(_) => Ok(false),
        Err(StoreError::NotFound) => Ok(true),
        Err(e) => Err(e),
    }
}

/// The oldest successful read among these repositories; `None` if any was never read.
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
