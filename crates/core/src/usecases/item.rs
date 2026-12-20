//! What the item panel writes on a single item: complete, reopen, undo the swap, undo and redo.
//! Each action has the check (`*_plan`, writes nothing) and the write; the panel offers an action
//! only if the check accepts it.

use super::{restore_conflict, standings};
use crate::ids::{ClaimId, RelationId, RetractionId};
use crate::item_page::is_copy;
use crate::model::{
    Author, Claim, ClaimKind, Relation, RelationKind, Retraction, RetractionTarget,
};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, active_retractions};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemError {
    /// Only a task can be completed.
    NotATask,
    /// The item is not in the state the action requires (already completed, superseded, retracted,
    /// pending).
    NotCurrent,
    /// Another note superseded or completed the item (or the item the action would bring back).
    Blocked {
        by: ClaimId,
    },
    NothingToUndo,
    /// The item awaits the answer to a question: answer or discard it first (like `undo_message`).
    AwaitingAnswer,
    Store(StoreError),
}

impl From<StoreError> for ItemError {
    fn from(e: StoreError) -> Self {
        ItemError::Store(e)
    }
}

/// Manually completes a task in effect: a `Concludes` relation from the item to itself, from the
/// item's note (undoing the note undoes the completion too).
pub async fn conclude_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<RelationId, ItemError> {
    let relation = conclude_plan(store, id, clock.now()).await?;
    store.conclude_claim(&relation).await?;
    Ok(relation.id)
}

pub(crate) async fn conclude_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Relation, ItemError> {
    let g = Around::load(store, id).await?;
    if g.claim.kind != ClaimKind::Task {
        return Err(ItemError::NotATask);
    }
    if g.standing() != Standing::Current {
        return Err(ItemError::NotCurrent);
    }
    Ok(Relation {
        id: RelationId::new(at),
        kind: RelationKind::Concludes,
        from: id,
        to: id,
        message: g.claim.message,
        created_at: at,
    })
}

/// Retracts the `Concludes` relations in effect that reach the item (manual or from another note).
pub async fn reopen_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = reopen_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn reopen_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    match g.standing() {
        Standing::ConcludedBy(_) => {}
        Standing::Current => return Err(ItemError::NothingToUndo),
        _ => return Err(ItemError::NotCurrent),
    }
    let targets = g
        .live_into(RelationKind::Concludes)
        .map(|r| RetractionTarget::Relation(r.id));
    Ok(retractions(targets, at))
}

/// Retracts the `Supersedes` relations in effect that reach the item: it becomes valid again and
/// whoever superseded it remains valid. If the superseder is the copy made by a move or an edit, the
/// copy goes away too (the item goes back to its previous project or text).
pub async fn unreplace_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = unreplace_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn unreplace_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    if !matches!(g.standing(), Standing::SupersededBy(_)) {
        return Err(ItemError::NotCurrent);
    }
    let mut targets = Vec::new();
    for r in g.live_into(RelationKind::Supersedes) {
        targets.push(RetractionTarget::Relation(r.id));
        let Some(copy) = g.claim_of(r.from) else {
            continue;
        };
        if !is_copy(copy, &g.claim) {
            continue;
        }
        // Taking the copy out of effect would give its place back to whoever superseded or
        // completed it. Completed by hand as well: undoing the swap would erase the completion and
        // the task would come back open.
        if let Some(Standing::SupersededBy(by) | Standing::ConcludedBy(by)) = g.st.get(&copy.id) {
            return Err(ItemError::Blocked { by: *by });
        }
        targets.push(RetractionTarget::Claim(copy.id));
    }
    Ok(retractions(targets.into_iter(), at))
}

/// Retracts an item in effect and the relations that leave it («Desfazer» of a single item; after a
/// move, it undoes the move). Blocked if another note superseded or completed it, like
/// `undo_message`.
/// All retractions are written with ONE `clock.now()`: `restore_item` and `redo_message` recognize
/// the act by its instant.
pub async fn retract_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = retract_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn retract_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    match g.standing() {
        Standing::Current => {}
        Standing::SupersededBy(by) | Standing::ConcludedBy(by) => {
            // From another note: blocks like `undo_message`. From the same one (the manual
            // completion, the moved copy): the item is just not in effect.
            let other = g.claim_of(by).is_some_and(|c| c.message != g.claim.message);
            return Err(if other {
                ItemError::Blocked { by }
            } else {
                ItemError::NotCurrent
            });
        }
        Standing::Retracted => return Err(ItemError::NothingToUndo),
        Standing::Pending(_) => return Err(ItemError::AwaitingAnswer),
    }
    let relations = g
        .relations
        .iter()
        .filter(|r| r.from == id && !g.retracted.contains(&r.id))
        .map(|r| RetractionTarget::Relation(r.id));
    let targets = std::iter::once(RetractionTarget::Claim(id)).chain(relations);
    Ok(retractions(targets, at))
}

/// Retracts the retractions in effect on the item and, of the relations that leave it, those
/// written together (by `retract_item` or `undo_message`). Blocked like `redo_message`, by
/// `restore_conflict`: if after coming back the lineage would have two items in effect.
pub async fn restore_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = restore_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn restore_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    // Retracted and pending: it left together with the question it was waiting for, as in
    // `redo_message`.
    if g.standing() != Standing::Retracted || g.claim.pending_on.is_some() {
        return Err(ItemError::NothingToUndo);
    }
    let active = active_retractions(&g.retractions);
    let on_claim: Vec<&Retraction> = active
        .iter()
        .copied()
        .filter(|r| r.target == RetractionTarget::Claim(id))
        .collect();
    let when: HashSet<DateTime<Utc>> = on_claim.iter().map(|r| r.at).collect();
    let mut restored = on_claim;
    for rel in g.relations.iter().filter(|r| r.from == id) {
        let together: Vec<&Retraction> = active
            .iter()
            .copied()
            .filter(|r| r.target == RetractionTarget::Relation(rel.id) && when.contains(&r.at))
            .collect();
        restored.extend(together);
    }
    let targets = restored
        .into_iter()
        .map(|r| RetractionTarget::Retraction(r.id));
    let rs = retractions(targets, at);
    if let Some(by) = restore_conflict(store, &rs).await? {
        return Err(ItemError::Blocked { by });
    }
    Ok(rs)
}

fn retractions(
    targets: impl Iterator<Item = RetractionTarget>,
    at: DateTime<Utc>,
) -> Vec<Retraction> {
    targets
        .map(|target| Retraction {
            id: RetractionId::new(at),
            target,
            at,
            author: Author::User,
        })
        .collect()
}

/// The item, the relations that touch it, the items at the other end and the state of all.
struct Around {
    claim: Claim,
    relations: Vec<Relation>,
    others: Vec<Claim>,
    retractions: Vec<Retraction>,
    /// Relations with a retraction in effect.
    retracted: HashSet<RelationId>,
    st: HashMap<ClaimId, Standing>,
}

impl Around {
    async fn load<S: Store>(store: &S, id: ClaimId) -> Result<Self, StoreError> {
        let claim = store.claim(id).await?.ok_or(StoreError::NotFound)?;
        let relations = store.relations_touching(&[id]).await?;
        let mut others: Vec<Claim> = Vec::new();
        for r in &relations {
            for end in [r.from, r.to] {
                if end != id && !others.iter().any(|c| c.id == end) {
                    others.extend(store.claim(end).await?);
                }
            }
        }
        let mut all = vec![claim.clone()];
        all.extend(others.iter().cloned());
        let st = standings(store, &all).await?;
        let retractions = store.retractions().await?;
        let retracted = active_retractions(&retractions)
            .into_iter()
            .filter_map(|r| match r.target {
                RetractionTarget::Relation(id) => Some(id),
                _ => None,
            })
            .collect();
        Ok(Self {
            claim,
            relations,
            others,
            retractions,
            retracted,
            st,
        })
    }

    fn standing(&self) -> Standing {
        self.st[&self.claim.id]
    }

    fn claim_of(&self, id: ClaimId) -> Option<&Claim> {
        if id == self.claim.id {
            return Some(&self.claim);
        }
        self.others.iter().find(|c| c.id == id)
    }

    /// The relations of the kind that reach the item and count: with no retraction in effect and
    /// from an item that is neither retracted nor pending.
    fn live_into(&self, kind: RelationKind) -> impl Iterator<Item = &Relation> {
        self.relations.iter().filter(move |r| {
            r.kind == kind
                && r.to == self.claim.id
                && !self.retracted.contains(&r.id)
                && !matches!(
                    self.st.get(&r.from),
                    None | Some(Standing::Retracted | Standing::Pending(_))
                )
        })
    }
}
