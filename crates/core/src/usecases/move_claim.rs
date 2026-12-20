//! Move an item to another project: the "edit by hand" of an insert-only system.

use super::standings;
use crate::ids::{ClaimId, EntityId, RelationId};
use crate::model::{Author, Claim, Entity, EntityKind, Relation, RelationKind};
use crate::ports::{Clock, Store, StoreError};
use crate::state::Standing;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    /// Superseded, completed, retracted or pending a question: only an item in effect can be moved.
    NotCurrent,
    /// The item is already in that project.
    SameProject,
    NotAProject,
    /// The item is not in the source project.
    NotInProject,
    /// The destination is in «Excluídos».
    Excluded,
    Store(StoreError),
}

impl From<StoreError> for MoveError {
    fn from(e: StoreError) -> Self {
        MoveError::Store(e)
    }
}

/// The project where `e` ended up: the entity itself, or the one it was merged into, by id (a new
/// project that took a freed name is another project).
async fn survivor<S: Store>(store: &S, e: &Entity) -> Result<EntityId, StoreError> {
    Ok(store.survivor(e.id).await?.unwrap_or(e.id))
}

async fn project<S: Store>(store: &S, id: EntityId) -> Result<Entity, MoveError> {
    let e = store.entity(id).await?.ok_or(StoreError::NotFound)?;
    if e.kind == EntityKind::Project {
        Ok(e)
    } else {
        Err(MoveError::NotAProject)
    }
}

/// Writes a new item, equal to the old one but from the user, with project `from` replaced by `to`
/// (the other entities stay, in order), and a `Supersedes` relation from the new to the old, in a
/// single write. Returns the id of the new item. Merges apply in both projects.
pub async fn move_claim<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    claim: ClaimId,
    from: EntityId,
    to: EntityId,
) -> Result<ClaimId, MoveError> {
    let old = store.claim(claim).await?.ok_or(StoreError::NotFound)?;
    let from = survivor(store, &project(store, from).await?).await?;
    let to = survivor(store, &project(store, to).await?).await?;
    if from == to {
        return Err(MoveError::SameProject);
    }
    if super::entities::excluded_ids(store).await?.contains(&to) {
        return Err(MoveError::Excluded);
    }
    if standings(store, std::slice::from_ref(&old))
        .await?
        .get(&old.id)
        != Some(&Standing::Current)
    {
        return Err(MoveError::NotCurrent);
    }
    // Each entity of the item, with the live project it lands in (None if it is not a project).
    let mut resolved = Vec::new();
    for &e in &old.entities {
        let alive = match store.entity(e).await? {
            Some(x) if x.kind == EntityKind::Project => Some(survivor(store, &x).await?),
            _ => None,
        };
        resolved.push((e, alive));
    }
    if !resolved.iter().any(|(_, a)| *a == Some(from)) {
        return Err(MoveError::NotInProject);
    }
    let has_to = resolved.iter().any(|(_, a)| *a == Some(to));
    let mut entities = Vec::new();
    let mut placed = has_to;
    for (e, alive) in resolved {
        if alive != Some(from) {
            entities.push(e);
        } else if !placed {
            entities.push(to);
            placed = true;
        }
    }
    let now = clock.now();
    let new = Claim {
        id: ClaimId::new(now),
        device: store.device(),
        created_at: now,
        entities,
        author: Author::User,
        pending_on: None,
        ..old.clone()
    };
    let relation = Relation {
        id: RelationId::new(now),
        kind: RelationKind::Supersedes,
        from: new.id,
        to: old.id,
        message: old.message,
        created_at: now,
    };
    store.supersede_claim(&new, &relation).await?;
    Ok(new.id)
}
