//! Fetching the old claims offered to the model as candidates.

use super::standings;
use crate::candidates::{CANDIDATE_CAP, pick_candidates};
use crate::ids::EntityId;
use crate::model::{Claim, Entity, Message};
use crate::ports::{SearchMode, Store, StoreError};
use crate::state::Standing;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

/// The 8 longest distinct words (3+ letters), separated by a space.
pub(super) fn search_query(text: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric()) {
        let w = w.to_lowercase();
        if w.chars().count() >= 3 && !words.contains(&w) {
            words.push(w);
        }
    }
    words.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
    words.truncate(8);
    words.join(" ")
}

/// How many items of a tagged entity the first read takes, newest first; each further read takes
/// twice as many as the one before.
const PAGE: usize = 2 * CANDIDATE_CAP;

/// Standing items linked to the tagged entities, then those found by text; the newest first (see
/// `pick_candidates`). Reads of each entity only its newest standing items, a page at a time, until
/// it has `CANDIDATE_CAP` of them sent before the note: `pick_candidates` would leave every older
/// one out, behind those (each tagged entity's items enter in its own run, newest first, so `CAP`
/// of them come before any older one), except an older one the text search also found, which goes
/// ahead of all: those are taken from the text search itself.
pub(super) async fn gather_candidates<S: Store>(
    store: &S,
    message: &Message,
    tagged: &[Entity],
) -> Result<Vec<Claim>, StoreError> {
    let query = search_query(&message.text);
    let by_text = if query.is_empty() {
        Vec::new()
    } else {
        // Slack: standing and date will still filter; the final cap is in pick_candidates.
        store
            .search_text(&query, SearchMode::Any, CANDIDATE_CAP * 3)
            .await?
    };
    let by_text = current(store, by_text).await?;

    let mut survivors: HashMap<EntityId, Option<EntityId>> = HashMap::new();
    let mut by_entity = Vec::new();
    for e in tagged {
        let mut newest: Vec<Claim> = Vec::new();
        let (mut skip, mut limit) = (0, PAGE);
        loop {
            let page = store
                .claims_of_entity_before(e.id, message.sent_at, skip, limit)
                .await?;
            let full = page.len() == limit;
            skip += page.len();
            limit *= 2;
            newest.extend(current(store, page).await?);
            if !full || newest.len() >= CANDIDATE_CAP {
                break;
            }
        }
        // The text matches of this entity older than its page, in the entity's order (the text
        // search gives the last recorded first).
        let me = survivor_of(store, &mut survivors, e.id).await?;
        let mut older = Vec::new();
        for c in by_text.iter().rev() {
            if newest.iter().any(|n| n.id == c.id) {
                continue;
            }
            for x in &c.entities {
                if survivor_of(store, &mut survivors, *x).await? == me {
                    older.push(c.clone());
                    break;
                }
            }
        }
        by_entity.extend(newest);
        by_entity.extend(older);
    }

    let mut sent_at_of = HashMap::new();
    for c in by_entity.iter().chain(&by_text) {
        if let Entry::Vacant(slot) = sent_at_of.entry(c.message) {
            slot.insert(store.message(c.message).await?.sent_at);
        }
    }
    Ok(pick_candidates(
        by_entity,
        by_text,
        &sent_at_of,
        message.sent_at,
        CANDIDATE_CAP,
    ))
}

/// Only the standing ones, in the same order.
async fn current<S: Store>(store: &S, claims: Vec<Claim>) -> Result<Vec<Claim>, StoreError> {
    let st = standings(store, &claims).await?;
    Ok(claims
        .into_iter()
        .filter(|c| st.get(&c.id) == Some(&Standing::Current))
        .collect())
}

/// `Store::survivor`, remembered.
async fn survivor_of<S: Store>(
    store: &S,
    known: &mut HashMap<EntityId, Option<EntityId>>,
    e: EntityId,
) -> Result<Option<EntityId>, StoreError> {
    if let Some(s) = known.get(&e) {
        return Ok(*s);
    }
    let s = store.survivor(e).await?;
    known.insert(e, s);
    Ok(s)
}
