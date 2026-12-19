//! Desfazer e refazer o que uma mensagem produziu.

use super::standings;
use crate::ids::{ClaimId, MessageId, QuestionId, RetractionId};
use crate::model::{Author, Claim, Relation, RelationKind, Retraction, RetractionTarget};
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
    /// A nota espera a resposta de uma pergunta: responda ou descarte antes.
    AwaitingAnswer,
    Store(StoreError),
}

impl From<StoreError> for UndoError {
    fn from(e: StoreError) -> Self {
        UndoError::Store(e)
    }
}

/// Retrata todos os itens e relações que saíram da mensagem. Bloqueado se um item dela já foi substituído ou concluído por item de outra mensagem.
/// Todas as retratações de um desfazer saem com UM `clock.now()`: `redo_message` reconhece o
/// ato pelo instante.
pub async fn undo_message<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<Vec<RetractionId>, UndoError> {
    let rs = undo_plan(store, id, clock.now()).await?;
    store.add_retractions(&rs).await?;
    Ok(rs.iter().map(|r| r.id).collect())
}

/// As retratações que `undo_message` gravaria em `at`, ou por que recusaria; não grava nada.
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

/// Retrata as retratações em vigor sobre itens e relações da mensagem, salvo as de itens
/// pendentes de pergunta já resolvida (essas vieram do descarte ou da resposta, não de desfazer).
pub async fn redo_message<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<(), UndoError> {
    let rs = redo_plan(store, id, clock.now()).await?;
    store.add_retractions(&rs).await?;
    Ok(())
}

/// As retratações que `redo_message` gravaria em `at`, ou por que recusaria; não grava nada.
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
    let active: Vec<&Retraction> = active_retractions(&g.retractions)
        .into_iter()
        .filter(|r| undone(r.target))
        .collect();
    // Refazer desfaz o último ato: as retratações de itens gravadas no instante mais recente
    // (cada ato grava as suas com um `clock.now()` só). Um item desfeito antes, por outro ato
    // («Desfazer» de uma mudança), continua desfeito.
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
    // Uma relação volta só junto com o item de onde ela sai, retratado no mesmo ato: reabrir ou
    // desfazer a troca à mão grava a retratação da relação sozinha, e refazer não a desfaz.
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
    // Refazer devolveria a relação a um item que outro item (não o de onde ela sai) já
    // substituiu ou concluiu, como `restore_item`.
    let mut pairs: Vec<(ClaimId, Claim)> = Vec::new();
    for r in &restored {
        if let RetractionTarget::Relation(rid) = r.target
            && let Some(rel) = g.relations.iter().find(|x| x.id == rid)
            // "Relaciona" não disputa o lugar de ninguém: só substituir e concluir bloqueiam.
            && rel.kind != RelationKind::Relates
            && rel.from != rel.to
            && let Some(c) = store.claim(rel.to).await?
        {
            pairs.push((rel.from, c));
        }
    }
    let targets: Vec<Claim> = pairs.iter().map(|(_, c)| c.clone()).collect();
    let tst = standings(store, &targets).await?;
    for (from, t) in &pairs {
        if let Some(Standing::SupersededBy(by) | Standing::ConcludedBy(by)) = tst.get(&t.id)
            && by != from
        {
            return Err(UndoError::Blocked { by: *by });
        }
    }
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
    Ok(rs)
}

/// Os itens da mensagem e o que `standing` precisa para julgá-los.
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
        let retractions = store.retractions().await?;
        Ok(Self {
            own,
            st,
            relations,
            retractions,
        })
    }
}
