//! Busca das afirmações antigas oferecidas ao modelo como candidatas.

use super::standings;
use crate::candidates::{CANDIDATE_CAP, pick_candidates};
use crate::ids::ClaimId;
use crate::model::{Claim, Entity, Message};
use crate::ports::{SearchMode, Store, StoreError};
use crate::state::Standing;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// As 8 palavras distintas mais longas (3+ letras), separadas por espaço.
fn search_query(text: &str) -> String {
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

/// Itens vigentes ligados às entidades marcadas, depois os achados pelo texto; os mais novos
/// primeiro (ver `pick_candidates`).
pub(super) async fn gather_candidates<S: Store>(
    store: &S,
    message: &Message,
    tagged: &[Entity],
) -> Result<Vec<Claim>, StoreError> {
    let mut by_entity = Vec::new();
    for e in tagged {
        by_entity.extend(store.claims_of_entity(e.id).await?);
    }
    let query = search_query(&message.text);
    let by_text = if query.is_empty() {
        Vec::new()
    } else {
        // Folga: vigência e data ainda vão filtrar; o teto final é do pick_candidates.
        store
            .search_text(&query, SearchMode::Any, CANDIDATE_CAP * 3)
            .await?
    };

    let pool: Vec<Claim> = by_entity.iter().chain(&by_text).cloned().collect();
    let st = standings(store, &pool).await?;
    let current: HashSet<ClaimId> = st
        .into_iter()
        .filter(|(_, s)| *s == Standing::Current)
        .map(|(id, _)| id)
        .collect();
    let keep = |v: Vec<Claim>| -> Vec<Claim> {
        v.into_iter().filter(|c| current.contains(&c.id)).collect()
    };
    let (by_entity, by_text) = (keep(by_entity), keep(by_text));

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
