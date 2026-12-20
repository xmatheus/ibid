//! The state of loose graph items, with whoever superseded or completed them loaded alongside.

use crate::ids::{ClaimId, EntityId, RelationId, RetractionId};
use crate::item_page::is_copy;
use crate::model::{Claim, EntityKind, Relation, RelationKind, Retraction, RetractionTarget};
use crate::ports::{Store, StoreError};
use crate::state::{Standing, active_retractions, orphan_holds, standing};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

/// State of each given item. `standing` ignores a relation whose `from` it does not know: load
/// beforehand whoever superseded or completed, even if from another message or another project.
/// Reads only the retractions that touch these items and the holds of their exclusions: it costs
/// the same in a large file.
pub(crate) async fn standings<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<HashMap<ClaimId, Standing>, StoreError> {
    let (pool, relations) = with_relations(store, claims).await?;
    let ids: Vec<ClaimId> = pool.iter().map(|c| c.id).collect();
    let rels: Vec<RelationId> = relations.iter().map(|r| r.id).collect();
    let touching = store.retractions_touching(&ids, &rels).await?;
    let mut active: Vec<Retraction> = active_retractions(&touching).into_iter().cloned().collect();
    let holds = holds_of(store, &pool, &active).await?;
    active.extend(holds);
    Ok(standing(&pool, &relations, &active))
}

/// The orphan holds (`state::orphan_holds`) that fall on `pool`: an item's hold depends only on
/// its own projects, so the excluded projects' other items need not be read.
async fn holds_of<S: Store>(
    store: &S,
    pool: &[Claim],
    active: &[Retraction],
) -> Result<Vec<Retraction>, StoreError> {
    let excluded = store.excluded_projects().await?;
    let Some(((first, at), rest)) = excluded.split_first() else {
        return Ok(Vec::new());
    };
    // Every item of the pool listed once, under any excluded project: the rule looks at each
    // item's own projects, not at the list it came in.
    let mut lists = vec![(first.id, *at, pool.to_vec())];
    lists.extend(rest.iter().map(|(p, at)| (p.id, *at, Vec::new())));
    let survivor = project_survivors(store, pool).await?;
    let active: Vec<&Retraction> = active.iter().collect();
    Ok(orphan_holds(&lists, &survivor, &active))
}

/// The survivor of each project entity the items mention.
async fn project_survivors<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<HashMap<EntityId, EntityId>, StoreError> {
    let mut survivor = HashMap::new();
    let mut seen = HashSet::new();
    for e in claims.iter().flat_map(|c| &c.entities) {
        if !seen.insert(*e) {
            continue;
        }
        if let Some(x) = store.entity(*e).await?
            && x.kind == EntityKind::Project
            && let Some(s) = store.survivor(*e).await?
        {
            survivor.insert(*e, s);
        }
    }
    Ok(survivor)
}

/// The items and the relations that touch them, with the items of the notes those relations come
/// from (whoever superseded or completed them).
async fn with_relations<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<(Vec<Claim>, Vec<Relation>), StoreError> {
    let mut pool = claims.to_vec();
    let ids: Vec<ClaimId> = pool.iter().map(|c| c.id).collect();
    let relations = store.relations_touching(&ids).await?;
    let mut known: HashSet<ClaimId> = ids.into_iter().collect();
    let mut loaded = HashSet::new();
    for r in &relations {
        if !known.contains(&r.from) && loaded.insert(r.message) {
            for c in store.claims_of_message(r.message).await? {
                if known.insert(c.id) {
                    pool.push(c);
                }
            }
        }
    }
    Ok((pool, relations))
}

/// The retractions in force, with the holds orphans of the exclusions stand for
/// (`state::orphan_holds`): read once for a use case that judges many groups of items.
pub(crate) async fn in_force<S: Store>(store: &S) -> Result<Vec<Retraction>, StoreError> {
    let mut active: Vec<Retraction> = active_retractions(&store.retractions().await?)
        .into_iter()
        .cloned()
        .collect();
    let holds = orphan_holds_of(store, &active).await?;
    active.extend(holds);
    Ok(active)
}

/// Every stored retraction plus the orphan holds: what reads judge items with. Plans that write
/// read `store.retractions()`, so no write ever targets a hold.
pub(crate) async fn retractions_seen<S: Store>(store: &S) -> Result<Vec<Retraction>, StoreError> {
    let mut all = store.retractions().await?;
    let active: Vec<Retraction> = active_retractions(&all).into_iter().cloned().collect();
    let holds = orphan_holds_of(store, &active).await?;
    all.extend(holds);
    Ok(all)
}

/// The retractions aimed at these items or relations and, transitively, those aimed at them, in
/// the order given. A retraction is in force by what targets it, so `active_retractions` judges
/// each of these the same on this subset as on the whole list.
pub(crate) fn touching(
    all: &[Retraction],
    claims: &HashSet<ClaimId>,
    relations: &HashSet<RelationId>,
) -> Vec<Retraction> {
    let mut by_target: HashMap<RetractionId, Vec<&Retraction>> = HashMap::new();
    for r in all {
        if let RetractionTarget::Retraction(t) = r.target {
            by_target.entry(t).or_default().push(r);
        }
    }
    let mut stack: Vec<&Retraction> = all
        .iter()
        .filter(|r| match r.target {
            RetractionTarget::Claim(c) => claims.contains(&c),
            RetractionTarget::Relation(id) => relations.contains(&id),
            RetractionTarget::Retraction(_) => false,
        })
        .collect();
    let mut kept = HashSet::new();
    while let Some(r) = stack.pop() {
        if kept.insert(r.id) {
            stack.extend(by_target.get(&r.id).into_iter().flatten());
        }
    }
    all.iter()
        .filter(|r| kept.contains(&r.id))
        .cloned()
        .collect()
}

/// Loads what `state::orphan_holds` needs: nothing past one read with no project excluded.
pub(crate) async fn orphan_holds_of<S: Store>(
    store: &S,
    active: &[Retraction],
) -> Result<Vec<Retraction>, StoreError> {
    let excluded = excluded_with_items(store).await?;
    holds_over(store, &excluded, active).await
}

/// Each excluded project with the instant of its exclusion and its items.
type Excluded = Vec<(EntityId, DateTime<Utc>, Vec<Claim>)>;

async fn excluded_with_items<S: Store>(store: &S) -> Result<Excluded, StoreError> {
    let mut excluded = Vec::new();
    for (p, at) in store.excluded_projects().await? {
        excluded.push((p.id, at, store.claims_of_entity(p.id).await?));
    }
    Ok(excluded)
}

async fn holds_over<S: Store>(
    store: &S,
    excluded: &Excluded,
    active: &[Retraction],
) -> Result<Vec<Retraction>, StoreError> {
    let all: Vec<Claim> = excluded.iter().flat_map(|(_, _, cs)| cs.clone()).collect();
    let survivor = project_survivors(store, &all).await?;
    let active: Vec<&Retraction> = active.iter().collect();
    Ok(orphan_holds(excluded, &survivor, &active))
}

/// `retractions_seen` and `project_trash::held_by_exclusions` together, reading the excluded
/// projects' items once, for reads that need both.
pub(crate) async fn seen_and_held<S: Store>(
    store: &S,
) -> Result<(Vec<Retraction>, HashSet<RetractionId>), StoreError> {
    let mut all = store.retractions().await?;
    let mut active: Vec<Retraction> = active_retractions(&all).into_iter().cloned().collect();
    let excluded = excluded_with_items(store).await?;
    let holds = holds_over(store, &excluded, &active).await?;
    all.extend(holds.iter().cloned());
    active.extend(holds);
    let mut held = HashSet::new();
    for (_, at, items) in &excluded {
        let mine: HashSet<ClaimId> = items.iter().map(|c| c.id).collect();
        held.extend(
            super::project_trash::written_on(&mine, *at, &active)
                .iter()
                .map(|r| r.id),
        );
    }
    Ok((all, held))
}

/// `standings` with `active` as `in_force` gives it.
pub(crate) async fn standings_with<S: Store>(
    store: &S,
    claims: &[Claim],
    active: &[Retraction],
) -> Result<HashMap<ClaimId, Standing>, StoreError> {
    let (pool, relations) = with_relations(store, claims).await?;
    let known: HashSet<ClaimId> = pool.iter().map(|c| c.id).collect();
    // Only those that touch these items: no retraction in force is the target of another one in
    // force, so the subset gives the same states for less work.
    let rels: HashSet<RelationId> = relations.iter().map(|r| r.id).collect();
    let mine: Vec<Retraction> = active
        .iter()
        .filter(|r| match r.target {
            RetractionTarget::Claim(c) => known.contains(&c),
            RetractionTarget::Relation(id) => rels.contains(&id),
            RetractionTarget::Retraction(_) => false,
        })
        .cloned()
        .collect();
    Ok(standing(&pool, &relations, &mine))
}

/// The item that prevents `plan` (retractions of retractions, from `restore_item` or
/// `redo_message`) from bringing items back, judged by the state AFTER the return.
///
/// Invariant: in a lineage, only one item in effect. No item stays superseded or completed by two
/// from different notes (items of the same note already held together and do not block each other;
/// manual completion and the moved copy count as from another note), and of a moved item and its
/// copies only one is in effect.
/// Only counts what the return changes: relations that start to hold and items that return to
/// effect.
pub(crate) async fn restore_conflict<S: Store>(
    store: &S,
    plan: &[Retraction],
) -> Result<Option<ClaimId>, StoreError> {
    let before = store.retractions().await?;
    let undone: HashSet<RetractionId> = plan
        .iter()
        .filter_map(|r| match r.target {
            RetractionTarget::Retraction(id) => Some(id),
            _ => None,
        })
        .collect();
    let seeds: Vec<ClaimId> = before
        .iter()
        .filter(|r| undone.contains(&r.id))
        .filter_map(|r| match r.target {
            RetractionTarget::Claim(c) => Some(c),
            _ => None,
        })
        .collect();
    // The items that come back, what they supersede or complete along with whoever else does so,
    // and the whole lineage of moves, in any state.
    let mut pool: HashMap<ClaimId, Claim> = HashMap::new();
    for &c in &seeds {
        pool.extend(store.claim(c).await?.map(|x| (c, x)));
    }
    let mut rels: Vec<Relation> = Vec::new();
    let mut expanded: HashSet<ClaimId> = HashSet::new();
    let mut frontier = seeds.clone();
    while !frontier.is_empty() {
        frontier.retain(|c| expanded.insert(*c));
        let mut next = Vec::new();
        for r in store.relations_touching(&frontier).await? {
            if rels.iter().any(|x| x.id == r.id) {
                continue;
            }
            for end in [r.from, r.to] {
                if !pool.contains_key(&end) {
                    pool.extend(store.claim(end).await?.map(|x| (end, x)));
                }
            }
            if is_lineage(&r, &pool) {
                next.extend([r.from, r.to]);
            } else if seeds.contains(&r.from) {
                next.push(r.to);
            }
            rels.push(r);
        }
        frontier = next;
    }
    let claims: Vec<Claim> = pool.values().cloned().collect();
    let mut after = before.clone();
    after.extend(plan.iter().cloned());
    let (st0, st1) = (
        standing(&claims, &rels, &before),
        standing(&claims, &rels, &after),
    );
    let (live0, live1) = (live(&rels, &before, &st0), live(&rels, &after, &st1));
    let together = |a: &Relation, b: &Relation| {
        a.from != a.to
            && b.from != b.to
            && a.message == b.message
            && !is_lineage(a, &pool)
            && !is_lineage(b, &pool)
    };
    for r in rels
        .iter()
        .filter(|r| live1.contains(&r.id) && !live0.contains(&r.id))
    {
        if let Some(o) = rels
            .iter()
            .find(|o| o.id != r.id && o.to == r.to && live1.contains(&o.id) && !together(r, o))
        {
            return Ok(Some(o.from));
        }
    }
    let in_effect = |st: &HashMap<ClaimId, Standing>, c: &ClaimId| {
        matches!(
            st.get(c),
            Some(Standing::Current | Standing::ConcludedBy(_))
        )
    };
    for x in seeds
        .iter()
        .filter(|x| in_effect(&st1, x) && !in_effect(&st0, x))
    {
        let mut lineage = vec![*x];
        let mut i = 0;
        while let Some(&c) = lineage.get(i) {
            i += 1;
            for r in rels.iter().filter(|r| is_lineage(r, &pool)) {
                let other = if r.from == c {
                    r.to
                } else if r.to == c {
                    r.from
                } else {
                    continue;
                };
                if !lineage.contains(&other) {
                    lineage.push(other);
                }
            }
        }
        if let Some(y) = lineage[1..].iter().find(|y| in_effect(&st1, y)) {
            return Ok(Some(*y));
        }
    }
    Ok(None)
}

/// A move or an edit: the copy supersedes the item it came from.
fn is_lineage(r: &Relation, pool: &HashMap<ClaimId, Claim>) -> bool {
    r.kind == RelationKind::Supersedes
        && matches!((pool.get(&r.from), pool.get(&r.to)), (Some(new), Some(old)) if is_copy(new, old))
}

/// The relations that supersede or complete and hold: with no retraction in effect and from an item
/// that is neither retracted nor pending.
fn live(
    rels: &[Relation],
    retractions: &[Retraction],
    st: &HashMap<ClaimId, Standing>,
) -> HashSet<RelationId> {
    let gone: HashSet<RelationId> = active_retractions(retractions)
        .into_iter()
        .filter_map(|r| match r.target {
            RetractionTarget::Relation(id) => Some(id),
            _ => None,
        })
        .collect();
    rels.iter()
        .filter(|r| r.kind != RelationKind::Relates && !gone.contains(&r.id))
        .filter(|r| {
            !matches!(
                st.get(&r.from),
                None | Some(Standing::Retracted | Standing::Pending(_))
            )
        })
        .map(|r| r.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::touching;
    use crate::ids::{ClaimId, RelationId, RetractionId};
    use crate::model::{Author, Retraction, RetractionTarget};
    use crate::state::active_retractions;
    use chrono::{DateTime, Duration, Utc};
    use std::collections::HashSet;

    fn at(minute: i64) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T14:00:00Z")
            .unwrap()
            .to_utc()
            + Duration::minutes(minute)
    }

    fn retract(target: RetractionTarget, minute: i64) -> Retraction {
        Retraction {
            id: RetractionId::new(at(minute)),
            target,
            at: at(minute),
            author: Author::User,
        }
    }

    #[test]
    fn touching_keeps_the_chain_aimed_at_the_items_and_judges_it_the_same() {
        let (mine, other) = (ClaimId::new(at(0)), ClaimId::new(at(1)));
        let link = RelationId::new(at(2));
        let first = retract(RetractionTarget::Claim(mine), 10);
        let elsewhere = retract(RetractionTarget::Claim(other), 11);
        let undo = retract(RetractionTarget::Retraction(first.id), 12);
        let on_link = retract(RetractionTarget::Relation(link), 13);
        let redo = retract(RetractionTarget::Retraction(undo.id), 14);
        let undo_elsewhere = retract(RetractionTarget::Retraction(elsewhere.id), 15);
        let all = vec![
            first.clone(),
            elsewhere,
            undo.clone(),
            on_link.clone(),
            redo.clone(),
            undo_elsewhere,
        ];
        let kept = touching(&all, &HashSet::from([mine]), &HashSet::from([link]));
        assert_eq!(
            kept,
            vec![first, undo, on_link, redo],
            "chain kept, in order"
        );
        let active = |list: &[Retraction]| -> Vec<RetractionId> {
            active_retractions(list)
                .into_iter()
                .map(|r| r.id)
                .filter(|id| kept.iter().any(|k| k.id == *id))
                .collect()
        };
        assert_eq!(active(&kept), active(&all), "same retractions in force");
    }
}
