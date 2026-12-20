//! A project judged from its outline (`Store::outline_of_entity`): the state of every item, without
//! reading any item whole. What the project page groups and counts, the sidebar counts and the
//! «Excluir projeto» dialog counts.

use super::entities::{excluded_ids, live_project};
use crate::ids::{ClaimId, EntityId};
use crate::item_page::is_copy;
use crate::model::{EntityKind, ItemOutline, Retraction};
use crate::ports::{Store, StoreError};
use crate::state::{Standing, standing};
use std::collections::{HashMap, HashSet};

/// Every item of a project with its state.
#[derive(Debug)]
pub(crate) struct Judged {
    /// In the order of `claims_of_entity`.
    pub outline: Vec<ItemOutline>,
    pub standing: HashMap<ClaimId, Standing>,
    /// Superseded by their own copy (moved or edited): what lists them lists the copy instead.
    pub copied: HashSet<ClaimId>,
}

/// The items of `project` judged as `item_lines` judges them: by the relations that touch them,
/// `retractions` (as `retractions_seen` or `in_force` give them, with the exclusions' holds) and the
/// state of whoever superseded or completed them. Reads whole only those that superseded from
/// another project and the person's own copies.
pub(crate) async fn judge<S: Store>(
    store: &S,
    project: EntityId,
    retractions: &[Retraction],
) -> Result<Judged, StoreError> {
    let (outline, relations) = store.outline_of_entity(project).await?;
    let n = outline.len();
    let mut pool = outline;
    let mut at: HashMap<ClaimId, usize> = pool.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    // `standing` ignores a relation whose `from` it does not know.
    for r in &relations {
        if !at.contains_key(&r.from)
            && let Some(c) = store.claim(r.from).await?
        {
            at.insert(c.id, pool.len());
            pool.push(ItemOutline::of(&c, false));
        }
    }
    let st = standing(&pool, &relations, retractions);
    let mut copied = HashSet::new();
    for o in &pool[..n] {
        let Some(Standing::SupersededBy(from)) = st.get(&o.id) else {
            continue;
        };
        let Some(new) = at.get(from).map(|&i| &pool[i]) else {
            continue;
        };
        if !(new.by_person && new.kind == o.kind) {
            continue;
        }
        if let (Some(new), Some(old)) = (store.claim(new.id).await?, store.claim(o.id).await?)
            && is_copy(&new, &old)
        {
            copied.insert(o.id);
        }
    }
    pool.truncate(n);
    Ok(Judged {
        outline: pool,
        standing: st,
        copied,
    })
}

/// What excluding `project` would do: how many current items are its alone (they go with it), and
/// how many items in force (current, replaced or completed) stay in another live project. Only the
/// items that mention another project are read whole.
pub(crate) async fn reach<S: Store>(
    store: &S,
    j: &Judged,
    project: EntityId,
) -> Result<(usize, usize), StoreError> {
    let excluded = excluded_ids(store).await?;
    let me = store.survivor(project).await?;
    // The project the page shows, as an item's own projects are drawn: by survivor, without the
    // excluded ones.
    let alone = |alive: Option<EntityId>| alive.is_none_or(|a| a == project);
    let here = alone(live_project(store, project, &excluded).await?);
    let mut alive: HashMap<EntityId, Option<Option<EntityId>>> = HashMap::new();
    let (mut only_here, mut shared) = (0, 0);
    for o in &j.outline {
        let st = j.standing.get(&o.id);
        let current = st == Some(&Standing::Current);
        if !o.elsewhere {
            only_here += usize::from(current && here);
            continue;
        }
        let Some(c) = store.claim(o.id).await? else {
            continue;
        };
        let mut lives = Vec::new();
        for e in &c.entities {
            let a = match alive.get(e) {
                Some(a) => *a,
                None => {
                    let project = store
                        .entity(*e)
                        .await?
                        .is_some_and(|x| x.kind == EntityKind::Project);
                    let a = if project {
                        Some(live_project(store, *e, &excluded).await?)
                    } else {
                        None
                    };
                    alive.insert(*e, a);
                    a
                }
            };
            lives.extend(a);
        }
        only_here += usize::from(current && lives.iter().all(|a| alone(*a)));
        let in_force = !matches!(st, Some(Standing::Retracted | Standing::Pending(_)) | None);
        shared += usize::from(in_force && lives.iter().any(|a| a.is_some() && *a != me));
    }
    Ok((only_here, shared))
}
