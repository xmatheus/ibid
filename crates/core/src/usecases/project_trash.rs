//! «Excluir projeto» and restoring it from «Excluídos»: the project and its items leave and come
//! back together, at one instant.

use super::standing::{in_force, standings_with};
use crate::ids::{ClaimId, EntityId, RetractionId};
use crate::model::{Author, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::Standing;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectTrashError {
    /// «Notas sem projeto» is never excluded.
    Inbox,
    /// Restoring: another project took its name meanwhile; rename it first.
    Taken,
    /// Restoring: it is not excluded.
    NotExcluded,
    Store(StoreError),
}

impl From<StoreError> for ProjectTrashError {
    fn from(e: StoreError) -> Self {
        ProjectTrashError::Store(e)
    }
}

/// Excludes the project and retracts, at the same instant, every item of it still standing (in
/// force, superseded or concluded: a superseded one would come back in force otherwise). Items that
/// wait for an answer, or already deleted, stay as they are. The notes stay in the chat.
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
    let rs: Vec<Retraction> = claims
        .iter()
        .filter(|c| !matches!(st[&c.id], Standing::Retracted | Standing::Pending(_)))
        .map(|c| retraction(RetractionTarget::Claim(c.id), at))
        .collect();
    Ok(store.set_project_excluded(project, true, &rs, at).await?)
}

/// Brings back an excluded project and the items its exclusion retracted. `Taken` if another
/// project has its name now.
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
    let rs: Vec<Retraction> = exclusion_retractions(store, project, at)
        .await?
        .into_iter()
        .map(|r| retraction(RetractionTarget::Retraction(r.id), now))
        .collect();
    match store.set_project_excluded(project, false, &rs, now).await {
        Err(StoreError::Conflict) => Err(ProjectTrashError::Taken),
        r => Ok(r?),
    }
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

/// How many of the project's items were in force before its exclusion at `at`.
pub(crate) async fn items_at_exclusion<S: Store>(
    store: &S,
    project: EntityId,
    at: DateTime<Utc>,
) -> Result<usize, StoreError> {
    let claims = store.claims_of_entity(project).await?;
    let before: Vec<Retraction> = in_force(store)
        .await?
        .into_iter()
        .filter(|r| r.at != at)
        .collect();
    let st = standings_with(store, &claims, &before).await?;
    Ok(claims
        .iter()
        .filter(|c| st[&c.id] == Standing::Current)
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
