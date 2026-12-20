//! Undo and redo what a message produced.

use super::project_trash::held_by_exclusions;
use super::{restore_conflict, standings};
use crate::ids::{ClaimId, MessageId, QuestionId, RetractionId};
use crate::model::{Author, Claim, Relation, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, active_retractions};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoError {
    NothingToUndo,
    Blocked {
        by: ClaimId,
    },
    /// The note awaits the answer to a question: answer or discard it first.
    AwaitingAnswer,
    Store(StoreError),
}

impl From<StoreError> for UndoError {
    fn from(e: StoreError) -> Self {
        UndoError::Store(e)
    }
}

/// Retracts all items and relations that came out of the message. Blocked if one of its items was
/// already superseded or completed by an item of another message.
/// All retractions of an undo are written with ONE `clock.now()`: `redo_message` recognizes the act
/// by its instant.
pub async fn undo_message<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<Vec<RetractionId>, UndoError> {
    let rs = undo_plan(store, id, clock.now()).await?;
    store.add_retractions(&rs).await?;
    Ok(rs.iter().map(|r| r.id).collect())
}

/// The retractions `undo_message` would write at `at`, or why it would refuse; writes nothing.
pub(crate) async fn undo_plan<S: Store>(
    store: &S,
    id: MessageId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, UndoError> {
    let g = Graph::load(store, id).await?;
    let asked = store.questions_of_message(id).await?;
    if asked.iter().any(|a| a.resolution.is_none()) {
        return Err(UndoError::AwaitingAnswer);
    }
    let st = &g.st;
    let own: HashSet<ClaimId> = g.own.iter().map(|c| c.id).collect();
    for c in &g.own {
        if let Some(Standing::SupersededBy(by) | Standing::ConcludedBy(by)) = st.get(&c.id)
            && !own.contains(by)
        {
            return Err(UndoError::Blocked { by: *by });
        }
    }
    let active = active_retractions(&g.retractions);
    let relation_retracted = |r: &Relation| {
        active
            .iter()
            .any(|x| x.target == RetractionTarget::Relation(r.id))
    };
    let claims = g
        .own
        .iter()
        .filter(|c| st.get(&c.id) != Some(&Standing::Retracted))
        .map(|c| RetractionTarget::Claim(c.id));
    let relations = g
        .relations
        .iter()
        .filter(|r| r.message == id && !relation_retracted(r))
        .map(|r| RetractionTarget::Relation(r.id));
    let rs: Vec<Retraction> = claims
        .chain(relations)
        .map(|target| Retraction {
            id: RetractionId::new(at),
            target,
            at,
            author: Author::User,
        })
        .collect();
    if rs.is_empty() {
        return Err(UndoError::NothingToUndo);
    }
    Ok(rs)
}

/// Retracts the retractions in effect on items and relations of the message, except those of items
/// pending a question already resolved (those came from the discard or the answer, not from an
/// undo).
pub async fn redo_message<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), UndoError> {
    let rs = redo_plan(store, id, clock.now()).await?;
    store.add_retractions(&rs).await?;
    Ok(())
}

/// The retractions `redo_message` would write at `at`, or why it would refuse; writes nothing.
pub(crate) async fn redo_plan<S: Store>(
    store: &S,
    id: MessageId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, UndoError> {
    let g = Graph::load(store, id).await?;
    let asked = store.questions_of_message(id).await?;
    let resolved = |q: QuestionId| {
        asked
            .iter()
            .any(|a| a.question.id == q && a.resolution.is_some())
    };
    let undone = |t: RetractionTarget| match t {
        RetractionTarget::Claim(c) => g
            .own
            .iter()
            .any(|x| x.id == c && !x.pending_on.is_some_and(resolved)),
        RetractionTarget::Relation(r) => g.relations.iter().any(|x| x.id == r && x.message == id),
        RetractionTarget::Retraction(_) => false,
    };
    // What a project exclusion in force retracted comes back only with the project.
    let held = held_by_exclusions(store).await?;
    let active: Vec<&Retraction> = active_retractions(&g.retractions)
        .into_iter()
        .filter(|r| undone(r.target) && !held.contains(&r.id))
        .collect();
    // Redo undoes the last act: the item retractions written at the most recent instant (each act
    // writes its own with a single `clock.now()`). An item undone earlier, by another act
    // («Desfazer» of a move), stays undone.
    let claim_at = |c: ClaimId, at: DateTime<Utc>| {
        active
            .iter()
            .any(|r| r.target == RetractionTarget::Claim(c) && r.at == at)
    };
    let latest = active
        .iter()
        .filter(|r| matches!(r.target, RetractionTarget::Claim(_)))
        .map(|r| r.at)
        .max();
    // A relation comes back only together with the item it leaves from, retracted in the same act:
    // reopening or undoing the swap by hand writes the relation's retraction alone, and redo does
    // not undo it.
    let restored: Vec<&Retraction> = active
        .iter()
        .copied()
        .filter(|r| Some(r.at) == latest)
        .filter(|r| match r.target {
            RetractionTarget::Claim(_) => true,
            RetractionTarget::Relation(rid) => g
                .relations
                .iter()
                .any(|x| x.id == rid && claim_at(x.from, r.at)),
            RetractionTarget::Retraction(_) => false,
        })
        .collect();
    let rs: Vec<Retraction> = restored
        .into_iter()
        .map(|r| Retraction {
            id: RetractionId::new(at),
            target: RetractionTarget::Retraction(r.id),
            at,
            author: Author::User,
        })
        .collect();
    if rs.is_empty() {
        return Err(UndoError::NothingToUndo);
    }
    // Like `restore_item`: judged by the state after the return.
    if let Some(by) = restore_conflict(store, &rs).await? {
        return Err(UndoError::Blocked { by });
    }
    Ok(rs)
}

/// The message's items and what `standing` needs to judge them.
struct Graph {
    own: Vec<Claim>,
    st: HashMap<ClaimId, Standing>,
    relations: Vec<Relation>,
    retractions: Vec<Retraction>,
}

impl Graph {
    async fn load<S: Store>(store: &S, id: MessageId) -> Result<Self, StoreError> {
        store.message(id).await?;
        let own = store.claims_of_message(id).await?;
        let ids: Vec<ClaimId> = own.iter().map(|c| c.id).collect();
        let relations = store.relations_touching(&ids).await?;
        let st = standings(store, &own).await?;
        let retractions = super::standing::retractions_seen(store).await?;
        Ok(Self {
            own,
            st,
            relations,
            retractions,
        })
    }
}
