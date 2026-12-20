//! The card timeline and the preview of what deleting a message does.

use super::standings;
use crate::card::{Card, card};
use crate::ids::{ClaimId, MessageId, RetractionId};
use crate::item_page::copied_away;
use crate::model::{Claim, Message, Retraction};
use crate::ports::{Since, Store, StoreError};
use crate::state::{Standing, standing};
use std::collections::HashSet;

/// The `limit` most recent cards before `before`, from oldest to newest.
pub async fn timeline<S: Store>(
    store: &S,
    before: Option<MessageId>,
    limit: usize,
) -> Result<Vec<Card>, StoreError> {
    let (retractions, held) = super::standing::seen_and_held(store).await?;
    let mut out = Vec::new();
    for m in store.messages_before(before, limit).await? {
        out.push(build(store, m, &retractions, &held).await?);
    }
    Ok(out)
}

/// The `limit` oldest cards from `from` on, from oldest to newest: the page the chat jumps to, and
/// the newer pages below it.
pub async fn timeline_from<S: Store>(
    store: &S,
    from: Since,
    limit: usize,
) -> Result<Vec<Card>, StoreError> {
    let (retractions, held) = super::standing::seen_and_held(store).await?;
    let mut out = Vec::new();
    for m in store.messages_from(from, limit).await? {
        out.push(build(store, m, &retractions, &held).await?);
    }
    Ok(out)
}

/// A message's card; None if it does not exist.
pub async fn card_of<S: Store>(store: &S, id: MessageId) -> Result<Option<Card>, StoreError> {
    let (retractions, held) = super::standing::seen_and_held(store).await?;
    card_with(store, id, &retractions, &held).await
}

/// `card_of` with the retractions and the held set already read, for many cards in a row.
pub(super) async fn card_with<S: Store>(
    store: &S,
    id: MessageId,
    retractions: &[Retraction],
    held: &HashSet<RetractionId>,
) -> Result<Option<Card>, StoreError> {
    let message = match store.message(id).await {
        Ok(m) => m,
        Err(StoreError::NotFound) => return Ok(None),
        Err(e) => return Err(e),
    };
    build(store, message, retractions, held).await.map(Some)
}

async fn build<S: Store>(
    store: &S,
    message: Message,
    retractions: &[Retraction],
    held: &HashSet<RetractionId>,
) -> Result<Card, StoreError> {
    let state = store.message_state(message.id).await?;
    let claims = store.claims_of_message(message.id).await?;
    let mut parts = super::lines::parts_of(store, claims, retractions).await?;
    parts.questions = store.questions_of_message(message.id).await?;
    parts.held = parts
        .retractions
        .iter()
        .map(|r| r.id)
        .filter(|id| held.contains(id))
        .collect();
    let mut c = card(message, state, parts);
    if c.undone {
        let back: Vec<Claim> = c
            .undone_lines
            .iter()
            .flat_map(|l| l.replaces.iter().chain(&l.concludes))
            .cloned()
            .collect();
        let active: Vec<Retraction> = crate::state::active_retractions(retractions)
            .into_iter()
            .cloned()
            .collect();
        let now = super::standing::standings_with(store, &back, &active).await?;
        c.holds_again = back
            .into_iter()
            .filter(|b| now.get(&b.id) == Some(&Standing::Current))
            .collect();
    }
    Ok(c)
}

/// What permanently deleting a message takes away and gives back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgePreview {
    /// The items that deleting takes from the database, as the person sees them: the undone ones
    /// and those that left with the question they were awaiting too; a moved item and its copies
    /// count once.
    pub items: usize,
    pub images: usize,
    /// Items of other messages that become valid again (superseded or completed only by items of
    /// this one).
    pub comes_back: Vec<Claim>,
}

pub async fn purge_preview<S: Store>(store: &S, id: MessageId) -> Result<PurgePreview, StoreError> {
    let message = store.message(id).await?;
    let own = store.claims_of_message(id).await?;
    let retractions = super::standing::retractions_seen(store).await?;
    let ids: Vec<ClaimId> = own.iter().map(|c| c.id).collect();
    let own_ids: HashSet<ClaimId> = ids.iter().copied().collect();
    let mut targets: Vec<Claim> = Vec::new();
    for r in store.relations_touching(&ids).await? {
        if own_ids.contains(&r.from)
            && !own_ids.contains(&r.to)
            && !targets.iter().any(|t| t.id == r.to)
        {
            targets.extend(store.claim(r.to).await?);
        }
    }
    let now = standings(store, &targets).await?;
    // Without this message's relations: whoever is left decides whether the target comes back.
    let target_ids: Vec<ClaimId> = targets.iter().map(|c| c.id).collect();
    let relations: Vec<_> = store
        .relations_touching(&target_ids)
        .await?
        .into_iter()
        .filter(|r| !own_ids.contains(&r.from))
        .collect();
    let mut pool = targets.clone();
    let mut loaded = HashSet::new();
    for r in &relations {
        if !pool.iter().any(|c| c.id == r.from) && loaded.insert(r.message) {
            pool.extend(store.claims_of_message(r.message).await?);
        }
    }
    let after = standing(&pool, &relations, &retractions);
    let comes_back = targets
        .into_iter()
        .filter(|c| now[&c.id] != Standing::Current && after[&c.id] == Standing::Current)
        .collect();
    let items = super::lines::item_lines(store, &own)
        .await?
        .iter()
        .filter(|l| !copied_away(l))
        .count();
    Ok(PurgePreview {
        items,
        images: message.attachments.len(),
        comes_back,
    })
}
