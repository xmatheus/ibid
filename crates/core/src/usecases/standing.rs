//! The state of loose graph items, with whoever superseded or completed them loaded alongside.

use crate::ids::{ClaimId, RelationId, RetractionId};
use crate::item_page::is_copy;
use crate::model::{Claim, EntityKind, Relation, RelationKind, Retraction, RetractionTarget};
use crate::ports::{Store, StoreError};
use crate::state::{Standing, active_retractions, orphan_holds, standing};
use std::collections::{HashMap, HashSet};

/// State of each given item. `standing` ignores a relation whose `from` it does not know: load
/// beforehand whoever superseded or completed, even if from another message or another project.
pub(crate) async fn standings<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<HashMap<ClaimId, Standing>, StoreError> {
    standings_with(store, claims, &in_force(store).await?).await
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

/// Loads what `state::orphan_holds` needs: nothing past one read with no project excluded.
pub(crate) async fn orphan_holds_of<S: Store>(
    store: &S,
    active: &[Retraction],
) -> Result<Vec<Retraction>, StoreError> {
    let mut excluded = Vec::new();
    for (p, at) in store.excluded_projects().await? {
        excluded.push((p.id, at, store.claims_of_entity(p.id).await?));
    }
    let mut survivor = HashMap::new();
    for e in excluded
        .iter()
        .flat_map(|(_, _, cs)| cs.iter().flat_map(|c| &c.entities))
    {
        if survivor.contains_key(e) {
            continue;
        }
        if let Some(x) = store.entity(*e).await?
            && x.kind == EntityKind::Project
            && let Some(s) = store.survivor(*e).await?
        {
            survivor.insert(*e, s);
        }
    }
    let active: Vec<&Retraction> = active.iter().collect();
    Ok(orphan_holds(&excluded, &survivor, &active))
}

/// `standings` with `active` as `in_force` gives it.
pub(crate) async fn standings_with<S: Store>(
    store: &S,
    claims: &[Claim],
    active: &[Retraction],
) -> Result<HashMap<ClaimId, Standing>, StoreError> {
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
