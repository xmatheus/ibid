//! Item lines as the card builds them, for any items: one rule for the chat, the project page, the
//! item panel and the search.

use super::entities::{excluded_ids, live_project};
use crate::card::{CardLine, CardParts, card_lines};
use crate::ids::ClaimId;
use crate::image::markers;
use crate::model::{Claim, EntityKind, Retraction};
use crate::ports::{Store, StoreError};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// The lines `card_of` builds, for the given items, in the same order.
pub async fn item_lines<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<Vec<CardLine>, StoreError> {
    let retractions = super::standing::retractions_seen(store).await?;
    Ok(card_lines(
        &parts_of(store, claims.to_vec(), &retractions).await?,
    ))
}

/// What `card_lines` needs to judge the given items (without the questions); of `retractions`, only
/// those that touch them.
pub(super) async fn parts_of<S: Store>(
    store: &S,
    claims: Vec<Claim>,
    retractions: &[Retraction],
) -> Result<CardParts, StoreError> {
    let ids: HashSet<ClaimId> = claims.iter().map(|c| c.id).collect();
    let mut list: Vec<ClaimId> = claims.iter().map(|c| c.id).collect();
    list.dedup();
    let relations = store.relations_touching(&list).await?;
    let mut entities: Vec<crate::model::Entity> = Vec::new();
    let mut seen = HashSet::new();
    for id in claims.iter().flat_map(|c| &c.entities) {
        if seen.insert(*id) {
            entities.extend(store.entity(*id).await?);
        }
    }
    // A merged project leads to what remains, by id (as in `move_claim`); the item stops showing
    // an excluded one, or one merged into it, while it is excluded.
    let mut survivors = Vec::new();
    let excluded = excluded_ids(store).await?;
    let mut hidden = HashSet::new();
    for e in entities.iter().filter(|e| e.kind == EntityKind::Project) {
        match live_project(store, e.id, &excluded).await? {
            Some(alive) if alive != e.id => survivors.push((e.id, alive)),
            Some(_) => {}
            None => {
                hidden.insert(e.id);
            }
        }
    }
    entities.retain(|e| !hidden.contains(&e.id));
    let mut targets: Vec<Claim> = Vec::new();
    let mut wanted = HashSet::new();
    for r in relations.iter().filter(|r| ids.contains(&r.from)) {
        if wanted.insert(r.to) {
            targets.extend(store.claim(r.to).await?);
        }
    }
    // Whoever supersedes or completes comes from other messages: `standing` ignores a relation of
    // unknown origin.
    let mut sources: Vec<Claim> = Vec::new();
    let mut loaded = HashSet::new();
    for r in relations.iter().filter(|r| !ids.contains(&r.from)) {
        if loaded.insert(r.message) {
            sources.extend(store.claims_of_message(r.message).await?);
        }
    }
    let mut images = HashMap::new();
    for c in claims.iter().filter(|c| !markers(&c.text).is_empty()) {
        if let Entry::Vacant(slot) = images.entry(c.message) {
            let note = store.message(c.message).await?;
            slot.insert(note.attachments.into_iter().map(|a| a.sha256).collect());
        }
    }
    let judged: HashSet<ClaimId> = claims
        .iter()
        .chain(&targets)
        .chain(&sources)
        .map(|c| c.id)
        .collect();
    let rels = relations.iter().map(|r| r.id).collect();
    let retractions = super::standing::touching(retractions, &judged, &rels);
    Ok(CardParts {
        claims,
        relations,
        retractions,
        entities,
        targets,
        sources,
        questions: Vec::new(),
        survivors,
        held: HashSet::new(),
        images,
    })
}
