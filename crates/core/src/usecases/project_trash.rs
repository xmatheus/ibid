//! «Excluir projeto» and restoring it from «Excluídos»: the project and its items leave and come
//! back together, at one instant.

use super::entities::{NameError, rename_any};
use super::standing::{in_force, standings_with};
use crate::ids::{ClaimId, EntityId, RetractionId};
use crate::model::{Author, Claim, EntityKind, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::Standing;
use chrono::{DateTime, Utc};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectTrashError {
    /// «Notas sem projeto» is never excluded.
    Inbox,
    /// Restoring: another project answers now to its name, or to the name of a project merged into
    /// it; rename it (or the other one) first.
    Taken,
    /// Restoring: it is not excluded.
    NotExcluded,
    /// «Renomear e restaurar»: the new name was refused.
    Name(NameError),
    Store(StoreError),
}

impl From<StoreError> for ProjectTrashError {
    fn from(e: StoreError) -> Self {
        ProjectTrashError::Store(e)
    }
}

/// Excludes the project and retracts, at the same instant, every item of it still standing (in
/// force, superseded or concluded: a superseded one would come back in force otherwise). Items that
/// wait for an answer, or already deleted, stay as they are; so do items that also belong to another
/// live project: they only stop showing this one while it is excluded. The notes stay in the chat.
pub async fn delete_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
) -> Result<(), ProjectTrashError> {
    let found = store.entity(project).await?.ok_or(StoreError::NotFound)?;
    if found.is_inbox() {
        return Err(ProjectTrashError::Inbox);
    }
    let at = clock.now();
    let claims = store.claims_of_entity(project).await?;
    let st = standings_with(store, &claims, &in_force(store).await?).await?;
    let mut rs: Vec<Retraction> = Vec::new();
    for c in &claims {
        if !matches!(st[&c.id], Standing::Retracted | Standing::Pending(_))
            && !in_another_live_project(store, c, project).await?
        {
            rs.push(retraction(RetractionTarget::Claim(c.id), at));
        }
    }
    Ok(store.set_project_excluded(project, true, &rs, at).await?)
}

/// How many items would stay in force in another live project when `project` is excluded: the
/// dialog says so before the person confirms.
pub async fn shared_with_live_projects<S: Store>(
    store: &S,
    project: EntityId,
) -> Result<usize, StoreError> {
    let claims = store.claims_of_entity(project).await?;
    let st = standings_with(store, &claims, &in_force(store).await?).await?;
    let mut n = 0;
    for c in &claims {
        if !matches!(st[&c.id], Standing::Retracted | Standing::Pending(_))
            && in_another_live_project(store, c, project).await?
        {
            n += 1;
        }
    }
    Ok(n)
}

/// The item belongs to a live project other than `project` (a merged id counts as its survivor).
async fn in_another_live_project<S: Store>(
    store: &S,
    c: &Claim,
    project: EntityId,
) -> Result<bool, StoreError> {
    for id in &c.entities {
        let Some(e) = store.entity(*id).await? else {
            continue;
        };
        // Its name answers for its live survivor; nobody answers for an excluded one.
        if e.kind == EntityKind::Project
            && store
                .entity_by_name(e.kind, &e.name)
                .await?
                .is_some_and(|alive| alive.id != project)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Brings back an excluded project and the items its exclusion retracted, and its items that
/// another project's exclusion retracted while it was excluded too (an item of a live project is
/// never held by an exclusion). `Taken` if another project answers now to one of its names.
pub async fn restore_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
) -> Result<(), ProjectTrashError> {
    let excluded = store.excluded_projects().await?;
    let Some(&(_, at)) = excluded.iter().find(|(e, _)| e.id == project) else {
        return Err(ProjectTrashError::NotExcluded);
    };
    let now = clock.now();
    let mine: HashSet<ClaimId> = store
        .claims_of_entity(project)
        .await?
        .iter()
        .map(|c| c.id)
        .collect();
    let mut back = exclusion_retractions(store, project, at).await?;
    for (other, other_at) in excluded.iter().filter(|(e, _)| e.id != project) {
        back.extend(
            exclusion_retractions(store, other.id, *other_at)
                .await?
                .into_iter()
                .filter(|r| matches!(r.target, RetractionTarget::Claim(c) if mine.contains(&c))),
        );
    }
    let rs: Vec<Retraction> = back
        .into_iter()
        .map(|r| retraction(RetractionTarget::Retraction(r.id), now))
        .collect();
    match store.set_project_excluded(project, false, &rs, now).await {
        // Conflict is also «not excluded any more»; with fresh retraction ids, what is left is a
        // name that answers for another project.
        Err(StoreError::Conflict) => {
            let still = store.excluded_projects().await?;
            if still.iter().any(|(e, _)| e.id == project) {
                Err(ProjectTrashError::Taken)
            } else {
                Err(ProjectTrashError::NotExcluded)
            }
        }
        r => Ok(r?),
    }
}

/// «Renomear e restaurar»: gives the excluded project a new name, then restores it. If the restore
/// is refused, the new name stays.
pub async fn rename_and_restore_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    name: &str,
) -> Result<(), ProjectTrashError> {
    let excluded = store.excluded_projects().await?;
    if !excluded.iter().any(|(e, _)| e.id == project) {
        return Err(ProjectTrashError::NotExcluded);
    }
    rename_any(store, clock, project, name)
        .await
        .map_err(ProjectTrashError::Name)?;
    restore_project(store, clock, project).await
}

/// The retractions in force that a project exclusion still in force wrote: they belong to
/// `restore_project`, so a card is not «undone» by them and undo, redo and «Restaurar» on an item
/// leave them alone.
pub(crate) async fn held_by_exclusions<S: Store>(
    store: &S,
) -> Result<HashSet<RetractionId>, StoreError> {
    let mut out = HashSet::new();
    for (p, at) in store.excluded_projects().await? {
        out.extend(
            exclusion_retractions(store, p.id, at)
                .await?
                .into_iter()
                .map(|r| r.id),
        );
    }
    Ok(out)
}

/// The retractions in force that the project's exclusion at `at` wrote on its items.
pub(crate) async fn exclusion_retractions<S: Store>(
    store: &S,
    project: EntityId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, StoreError> {
    let mine: Vec<ClaimId> = store
        .claims_of_entity(project)
        .await?
        .iter()
        .map(|c| c.id)
        .collect();
    Ok(in_force(store)
        .await?
        .into_iter()
        .filter(|r| r.at == at && r.author == Author::User)
        .filter(|r| matches!(r.target, RetractionTarget::Claim(c) if mine.contains(&c)))
        .collect())
}

/// How many of the project's items were in force before its exclusion at `at` and left with it.
pub(crate) async fn items_at_exclusion<S: Store>(
    store: &S,
    project: EntityId,
    at: DateTime<Utc>,
) -> Result<usize, StoreError> {
    let claims = store.claims_of_entity(project).await?;
    let held = exclusion_retractions(store, project, at).await?;
    let before: Vec<Retraction> = in_force(store)
        .await?
        .into_iter()
        .filter(|r| !held.contains(r))
        .collect();
    let st = standings_with(store, &claims, &before).await?;
    // Only those that left with it: an item shared with a live project stayed there.
    let left = |c: &Claim| {
        held.iter()
            .any(|r| r.target == RetractionTarget::Claim(c.id))
    };
    Ok(claims
        .iter()
        .filter(|c| st[&c.id] == Standing::Current && left(c))
        .count())
}

fn retraction(target: RetractionTarget, at: DateTime<Utc>) -> Retraction {
    Retraction {
        id: RetractionId::new(at),
        target,
        at,
        author: Author::User,
    }
}
