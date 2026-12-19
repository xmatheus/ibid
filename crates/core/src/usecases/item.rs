//! O que o painel do item grava num item só: concluir, reabrir, desfazer a troca, desfazer e
//! refazer. Cada ação tem a verificação (`*_plan`, não grava) e a gravação; o painel oferece uma
//! ação só se a verificação aceita.

use super::standings;
use crate::ids::{ClaimId, RelationId, RetractionId};
use crate::item_page::is_move;
use crate::model::{
    Author, Claim, ClaimKind, Relation, RelationKind, Retraction, RetractionTarget,
};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, active_retractions};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemError {
    /// Só tarefa se conclui.
    NotATask,
    /// O item não está no estado que a ação pede (já concluído, substituído, retratado, pendente).
    NotCurrent,
    /// Outra nota substituiu ou concluiu o item (ou o item que a ação traria de volta).
    Blocked {
        by: ClaimId,
    },
    NothingToUndo,
    /// O item espera a resposta de uma pergunta: responda ou descarte antes (como `undo_message`).
    AwaitingAnswer,
    Store(StoreError),
}

impl From<StoreError> for ItemError {
    fn from(e: StoreError) -> Self {
        ItemError::Store(e)
    }
}

/// Conclui à mão uma tarefa em vigor: uma relação `Concludes` do item para ele mesmo, da nota do
/// item (desfazer a nota desfaz a conclusão também).
pub async fn conclude_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<RelationId, ItemError> {
    let relation = conclude_plan(store, id, clock.now()).await?;
    store.conclude_claim(&relation).await?;
    Ok(relation.id)
}

pub(crate) async fn conclude_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Relation, ItemError> {
    let g = Around::load(store, id).await?;
    if g.claim.kind != ClaimKind::Task {
        return Err(ItemError::NotATask);
    }
    if g.standing() != Standing::Current {
        return Err(ItemError::NotCurrent);
    }
    Ok(Relation {
        id: RelationId::new(at),
        kind: RelationKind::Concludes,
        from: id,
        to: id,
        message: g.claim.message,
        created_at: at,
    })
}

/// Retrata as relações `Concludes` em vigor que chegam ao item (à mão ou de outra nota).
pub async fn reopen_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = reopen_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn reopen_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    match g.standing() {
        Standing::ConcludedBy(_) => {}
        Standing::Current => return Err(ItemError::NothingToUndo),
        _ => return Err(ItemError::NotCurrent),
    }
    let targets = g
        .live_into(RelationKind::Concludes)
        .map(|r| RetractionTarget::Relation(r.id));
    Ok(retractions(targets, at))
}

/// Retrata as relações `Supersedes` em vigor que chegam ao item: ele volta a valer e quem o
/// substituiu continua valendo. Se quem substituiu é a cópia de uma mudança, a cópia sai também
/// (o item volta ao projeto de antes).
pub async fn unreplace_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = unreplace_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn unreplace_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    if !matches!(g.standing(), Standing::SupersededBy(_)) {
        return Err(ItemError::NotCurrent);
    }
    let mut targets = Vec::new();
    for r in g.live_into(RelationKind::Supersedes) {
        targets.push(RetractionTarget::Relation(r.id));
        let Some(copy) = g.claim_of(r.from) else {
            continue;
        };
        if !is_move(copy, &g.claim) {
            continue;
        }
        // Tirar a cópia de vigor devolveria o lugar dela a quem a substituiu ou concluiu.
        // Concluída à mão também: desfazer a troca apagaria a conclusão e a tarefa voltaria aberta.
        if let Some(Standing::SupersededBy(by) | Standing::ConcludedBy(by)) = g.st.get(&copy.id) {
            return Err(ItemError::Blocked { by: *by });
        }
        targets.push(RetractionTarget::Claim(copy.id));
    }
    Ok(retractions(targets.into_iter(), at))
}

/// Retrata um item em vigor e as relações que saem dele («Desfazer» de um item só; depois de uma
/// mudança, desfaz a mudança). Bloqueado se outra nota o substituiu ou concluiu, como
/// `undo_message`.
/// Todas as retratações saem com UM `clock.now()`: `restore_item` e `redo_message` reconhecem o
/// ato pelo instante.
pub async fn retract_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = retract_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn retract_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    match g.standing() {
        Standing::Current => {}
        Standing::SupersededBy(by) | Standing::ConcludedBy(by) => {
            // De outra nota: bloqueia como `undo_message`. Da mesma (a conclusão à mão, a cópia
            // movida): o item só não está em vigor.
            let other = g.claim_of(by).is_some_and(|c| c.message != g.claim.message);
            return Err(if other {
                ItemError::Blocked { by }
            } else {
                ItemError::NotCurrent
            });
        }
        Standing::Retracted => return Err(ItemError::NothingToUndo),
        Standing::Pending(_) => return Err(ItemError::AwaitingAnswer),
    }
    let relations = g
        .relations
        .iter()
        .filter(|r| r.from == id && !g.retracted.contains(&r.id))
        .map(|r| RetractionTarget::Relation(r.id));
    let targets = std::iter::once(RetractionTarget::Claim(id)).chain(relations);
    Ok(retractions(targets, at))
}

/// Retrata as retratações em vigor sobre o item e, das relações que saem dele, as gravadas junto
/// (por `retract_item` ou `undo_message`). Bloqueado como `redo_message`: se outro item já
/// substituiu ou concluiu o que uma dessas relações substituía ou concluía.
pub async fn restore_item<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: ClaimId,
) -> Result<(), ItemError> {
    let rs = restore_plan(store, id, clock.now()).await?;
    Ok(store.add_retractions(&rs).await?)
}

pub(crate) async fn restore_plan<S: Store>(
    store: &S,
    id: ClaimId,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, ItemError> {
    let g = Around::load(store, id).await?;
    // Retratado e pendente: saiu com a pergunta que esperava, como em `redo_message`.
    if g.standing() != Standing::Retracted || g.claim.pending_on.is_some() {
        return Err(ItemError::NothingToUndo);
    }
    let active = active_retractions(&g.retractions);
    let on_claim: Vec<&Retraction> = active
        .iter()
        .copied()
        .filter(|r| r.target == RetractionTarget::Claim(id))
        .collect();
    let when: HashSet<DateTime<Utc>> = on_claim.iter().map(|r| r.at).collect();
    let mut restored = on_claim;
    for rel in g.relations.iter().filter(|r| r.from == id) {
        let together: Vec<&Retraction> = active
            .iter()
            .copied()
            .filter(|r| r.target == RetractionTarget::Relation(rel.id) && when.contains(&r.at))
            .collect();
        if together.is_empty() {
            continue;
        }
        if rel.kind != RelationKind::Relates
            && rel.to != id
            && let Some(Standing::SupersededBy(by) | Standing::ConcludedBy(by)) = g.st.get(&rel.to)
            && *by != id
        {
            return Err(ItemError::Blocked { by: *by });
        }
        restored.extend(together);
    }
    let targets = restored
        .into_iter()
        .map(|r| RetractionTarget::Retraction(r.id));
    Ok(retractions(targets, at))
}

fn retractions(
    targets: impl Iterator<Item = RetractionTarget>,
    at: DateTime<Utc>,
) -> Vec<Retraction> {
    targets
        .map(|target| Retraction {
            id: RetractionId::new(at),
            target,
            at,
            author: Author::User,
        })
        .collect()
}

/// O item, as relações que o tocam, os itens da outra ponta e o estado de todos.
struct Around {
    claim: Claim,
    relations: Vec<Relation>,
    others: Vec<Claim>,
    retractions: Vec<Retraction>,
    /// Relações com retratação em vigor.
    retracted: HashSet<RelationId>,
    st: HashMap<ClaimId, Standing>,
}

impl Around {
    async fn load<S: Store>(store: &S, id: ClaimId) -> Result<Self, StoreError> {
        let claim = store.claim(id).await?.ok_or(StoreError::NotFound)?;
        let relations = store.relations_touching(&[id]).await?;
        let mut others: Vec<Claim> = Vec::new();
        for r in &relations {
            for end in [r.from, r.to] {
                if end != id && !others.iter().any(|c| c.id == end) {
                    others.extend(store.claim(end).await?);
                }
            }
        }
        let mut all = vec![claim.clone()];
        all.extend(others.iter().cloned());
        let st = standings(store, &all).await?;
        let retractions = store.retractions().await?;
        let retracted = active_retractions(&retractions)
            .into_iter()
            .filter_map(|r| match r.target {
                RetractionTarget::Relation(id) => Some(id),
                _ => None,
            })
            .collect();
        Ok(Self {
            claim,
            relations,
            others,
            retractions,
            retracted,
            st,
        })
    }

    fn standing(&self) -> Standing {
        self.st[&self.claim.id]
    }

    fn claim_of(&self, id: ClaimId) -> Option<&Claim> {
        if id == self.claim.id {
            return Some(&self.claim);
        }
        self.others.iter().find(|c| c.id == id)
    }

    /// As relações do tipo que chegam ao item e contam: sem retratação em vigor e de um item
    /// que não está retratado nem pendente.
    fn live_into(&self, kind: RelationKind) -> impl Iterator<Item = &Relation> {
        self.relations.iter().filter(move |r| {
            r.kind == kind
                && r.to == self.claim.id
                && !self.retracted.contains(&r.id)
                && !matches!(
                    self.st.get(&r.from),
                    None | Some(Standing::Retracted | Standing::Pending(_))
                )
        })
    }
}
