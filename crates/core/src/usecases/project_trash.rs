//! «Excluir projeto» and restoring it from «Excluídos»: the project and its items leave and come
//! back together, at one instant.

use super::entities::{NameError, excluded_ids, live_project, rename_any};
use super::standing::{in_force, standings_with};
use crate::fold::fold;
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
    /// Restoring: another project answers now to `name`, its own (`own`: renaming it resolves the
    /// clash) or one of a project merged into it (only renaming or excluding the other does).
    Taken {
        name: String,
        own: bool,
    },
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
    let others = Others::of(store, project).await?;
    let mut rs: Vec<Retraction> = Vec::new();
    for c in &claims {
        if !matches!(st[&c.id], Standing::Retracted | Standing::Pending(_))
            && !others.share(store, c).await?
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
    let others = Others::of(store, project).await?;
    let mut n = 0;
    for c in &claims {
        if !matches!(st[&c.id], Standing::Retracted | Standing::Pending(_))
            && others.share(store, c).await?
        {
            n += 1;
        }
    }
    Ok(n)
}

/// The live projects other than one: whether an item also belongs to one of them.
struct Others {
    project: Option<EntityId>,
    excluded: HashSet<EntityId>,
}

impl Others {
    async fn of<S: Store>(store: &S, project: EntityId) -> Result<Self, StoreError> {
        Ok(Others {
            project: store.survivor(project).await?,
            excluded: excluded_ids(store).await?,
        })
    }

    /// The item belongs to a live project other than this one (a merged id counts as its survivor,
    /// by id: a new project that took a freed name is not the excluded one).
    async fn share<S: Store>(&self, store: &S, c: &Claim) -> Result<bool, StoreError> {
        for id in &c.entities {
            if store.entity(*id).await?.map(|e| e.kind) != Some(EntityKind::Project) {
                continue;
            }
            if let Some(alive) = live_project(store, *id, &self.excluded).await?
                && Some(alive) != self.project
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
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
    let Some((found, at)) = excluded.iter().find(|(e, _)| e.id == project) else {
        return Err(ProjectTrashError::NotExcluded);
    };
    let now = clock.now();
    let mine: HashSet<ClaimId> = store
        .claims_of_entity(project)
        .await?
        .iter()
        .map(|c| c.id)
        .collect();
    let at = *at;
    let mut back = exclusion_retractions(store, project, at).await?;
    for (other, other_at) in excluded.iter().filter(|(e, _)| e.id != project) {
        back.extend(
            exclusion_retractions(store, other.id, *other_at)
                .await?
                .into_iter()
                .filter(|r| matches!(r.target, RetractionTarget::Claim(c) if mine.contains(&c))),
        );
    }
    // Only stored retractions: an orphan hold (`state::orphan_holds`) just stops once it is live.
    let stored: HashSet<RetractionId> = store.retractions().await?.iter().map(|r| r.id).collect();
    let rs: Vec<Retraction> = back
        .into_iter()
        .filter(|r| stored.contains(&r.id))
        .map(|r| retraction(RetractionTarget::Retraction(r.id), now))
        .collect();
    match store.set_project_excluded(project, false, &rs, now).await {
        Err(StoreError::NameTaken(name)) => {
            let own = fold(&name) == fold(&found.name);
            Err(ProjectTrashError::Taken { name, own })
        }
        // Conflict: not excluded any more.
        Err(StoreError::Conflict) => Err(ProjectTrashError::NotExcluded),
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
    let excluded = store.excluded_projects().await?;
    if excluded.is_empty() {
        return Ok(HashSet::new());
    }
    let active = in_force(store).await?;
    let mut out = HashSet::new();
    for (p, at) in excluded {
        out.extend(
            written_by(store, p.id, at, &active)
                .await?
                .iter()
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
    let active = in_force(store).await?;
    Ok(written_by(store, project, at, &active)
        .await?
        .into_iter()
        .cloned()
        .collect())
}

/// Of `active`, those the project's exclusion at `at` wrote on its items.
async fn written_by<'a, S: Store>(
    store: &S,
    project: EntityId,
    at: DateTime<Utc>,
    active: &'a [Retraction],
) -> Result<Vec<&'a Retraction>, StoreError> {
    let mine: HashSet<ClaimId> = store
        .claims_of_entity(project)
        .await?
        .iter()
        .map(|c| c.id)
        .collect();
    Ok(written_on(&mine, at, active))
}

/// Of `active`, those an exclusion at `at` wrote on these items.
pub(crate) fn written_on<'a>(
    mine: &HashSet<ClaimId>,
    at: DateTime<Utc>,
    active: &'a [Retraction],
) -> Vec<&'a Retraction> {
    active
        .iter()
        .filter(|r| {
            r.at == at
                && r.author == Author::User
                && matches!(r.target, RetractionTarget::Claim(c) if mine.contains(&c))
        })
        .collect()
}

/// How many of the project's items were in force before its exclusion at `at` and left with it.
/// `active` is what `in_force` gives.
pub(crate) async fn items_at_exclusion<S: Store>(
    store: &S,
    project: EntityId,
    at: DateTime<Utc>,
    active: &[Retraction],
) -> Result<usize, StoreError> {
    let claims = store.claims_of_entity(project).await?;
    let mine: HashSet<ClaimId> = claims.iter().map(|c| c.id).collect();
    let held: HashSet<RetractionId> = written_on(&mine, at, active).iter().map(|r| r.id).collect();
    let before: Vec<Retraction> = active
        .iter()
        .filter(|r| !held.contains(&r.id))
        .cloned()
        .collect();
    let st = standings_with(store, &claims, &before).await?;
    // Only those that left with it: an item shared with a live project stayed there.
    let gone: HashSet<ClaimId> = active
        .iter()
        .filter(|r| held.contains(&r.id))
        .filter_map(|r| match r.target {
            RetractionTarget::Claim(c) => Some(c),
            _ => None,
        })
        .collect();
    let left = |c: &Claim| gone.contains(&c.id);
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
