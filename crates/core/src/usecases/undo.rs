//! Desfazer e refazer o que uma mensagem produziu.

use crate::ids::{ClaimId, MessageId, QuestionId, RetractionId};
use crate::model::{Claim, Relation, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, standing};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoError {
    NothingToUndo,
    Blocked { by: ClaimId },
    Store(StoreError),
}

impl From<StoreError> for UndoError {
    fn from(e: StoreError) -> Self {
        UndoError::Store(e)
    }
}

/// Retrata todos os itens e relações que saíram da mensagem. Bloqueado se um item dela já foi substituído ou concluído por item de outra mensagem.
pub async fn undo_message<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<Vec<RetractionId>, UndoError> {
    let g = Graph::load(store, id).await?;
    let st = standing(&g.pool, &g.relations, &g.retractions);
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
    let at = clock.now();
    let rs: Vec<Retraction> = claims
        .chain(relations)
        .map(|target| Retraction {
            id: RetractionId::new(at),
            target,
            at,
        })
        .collect();
    if rs.is_empty() {
        return Err(UndoError::NothingToUndo);
    }
    store.add_retractions(&rs).await?;
    Ok(rs.iter().map(|r| r.id).collect())
}

/// Retrata as retratações em vigor sobre itens e relações da mensagem, salvo as de itens
/// pendentes de pergunta já resolvida (essas vieram do descarte ou da resposta, não de desfazer).
pub async fn redo_message<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), UndoError> {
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
    let at = clock.now();
    let rs: Vec<Retraction> = active_retractions(&g.retractions)
        .into_iter()
        .filter(|r| undone(r.target))
        .map(|r| Retraction {
            id: RetractionId::new(at),
            target: RetractionTarget::Retraction(r.id),
            at,
        })
        .collect();
    if rs.is_empty() {
        return Err(UndoError::NothingToUndo);
    }
    store.add_retractions(&rs).await?;
    Ok(())
}

/// Os itens da mensagem e o que `standing` precisa para julgá-los.
struct Graph {
    own: Vec<Claim>,
    /// `own` mais os itens de outras mensagens que são `from` de relações com eles.
    pool: Vec<Claim>,
    relations: Vec<Relation>,
    retractions: Vec<Retraction>,
}

impl Graph {
    async fn load<S: Store>(store: &S, id: MessageId) -> Result<Self, StoreError> {
        store.message(id).await?;
        let own = store.claims_of_message(id).await?;
        let ids: Vec<ClaimId> = own.iter().map(|c| c.id).collect();
        let relations = store.relations_touching(&ids).await?;
        // `standing` ignora relação cujo `from` não conhece.
        let mut pool = own.clone();
        let mut loaded = HashSet::from([id]);
        for r in &relations {
            if !ids.contains(&r.from) && loaded.insert(r.message) {
                pool.extend(store.claims_of_message(r.message).await?);
            }
        }
        let retractions = store.retractions().await?;
        Ok(Self {
            own,
            pool,
            relations,
            retractions,
        })
    }
}

/// Em vigor = nenhuma retratação em vigor a mira; a mesma regra de `state::standing`.
fn active_retractions(rs: &[Retraction]) -> Vec<&Retraction> {
    fn active(
        id: RetractionId,
        by_target: &HashMap<RetractionId, Vec<RetractionId>>,
        memo: &mut HashMap<RetractionId, bool>,
    ) -> bool {
        if let Some(&v) = memo.get(&id) {
            return v;
        }
        // Ciclo malformado: enquanto visitada, conta como inativa.
        memo.insert(id, false);
        let v = !by_target
            .get(&id)
            .is_some_and(|ts| ts.iter().any(|&t| active(t, by_target, memo)));
        memo.insert(id, v);
        v
    }
    let mut by_target: HashMap<RetractionId, Vec<RetractionId>> = HashMap::new();
    for r in rs {
        if let RetractionTarget::Retraction(t) = r.target {
            by_target.entry(t).or_default().push(r.id);
        }
    }
    let mut memo = HashMap::new();
    rs.iter()
        .filter(|r| active(r.id, &by_target, &mut memo))
        .collect()
}
