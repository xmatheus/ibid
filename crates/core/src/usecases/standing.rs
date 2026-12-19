//! O estado de itens soltos do grafo, com quem os substituiu ou concluiu carregado junto.

use crate::ids::{ClaimId, RelationId, RetractionId};
use crate::item_page::is_move;
use crate::model::{Claim, Relation, RelationKind, Retraction, RetractionTarget};
use crate::ports::{Store, StoreError};
use crate::state::{Standing, active_retractions, standing};
use std::collections::{HashMap, HashSet};

/// Estado de cada item dado. `standing` ignora relação cujo `from` não conhece: carrega antes
/// quem substituiu ou concluiu, mesmo vindo de outra mensagem ou de outro projeto.
pub(crate) async fn standings<S: Store>(
    store: &S,
    claims: &[Claim],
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
    Ok(standing(&pool, &relations, &store.retractions().await?))
}

/// O item que impede `plan` (retratações de retratações, de `restore_item` ou `redo_message`)
/// de trazer itens de volta, julgado pelo estado DEPOIS da volta.
///
/// Invariante: numa linhagem, um item só em vigor. Nenhum item fica substituído ou concluído
/// por dois de notas diferentes (itens da mesma nota já valeram juntos e não se bloqueiam; a
/// conclusão à mão e a cópia movida contam como de outra nota), e de um item movido e suas
/// cópias só um fica em vigor.
/// Só conta o que a volta muda: relações que passam a valer e itens que voltam a vigorar.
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
    // Os itens que voltam, o que eles substituem ou concluem com quem mais o faz, e a linhagem
    // de mudanças inteira, em qualquer estado.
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

/// Uma mudança de projeto: a cópia substitui o item de onde saiu.
fn is_lineage(r: &Relation, pool: &HashMap<ClaimId, Claim>) -> bool {
    r.kind == RelationKind::Supersedes
        && matches!((pool.get(&r.from), pool.get(&r.to)), (Some(new), Some(old)) if is_move(new, old))
}

/// As relações que substituem ou concluem e valem: sem retratação em vigor e de um item que
/// não está retratado nem pendente.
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
