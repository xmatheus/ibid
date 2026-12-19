//! A linha do tempo de cartões e a prévia do que apagar uma mensagem faz.

use super::standings;
use crate::card::{Card, CardParts, card};
use crate::ids::{ClaimId, MessageId};
use crate::model::{Claim, Message, Retraction, RetractionTarget};
use crate::ports::{Store, StoreError};
use crate::state::{Standing, standing};
use std::collections::HashSet;

/// Os `limit` cartões mais recentes anteriores a `before`, do mais antigo para o mais novo.
pub async fn timeline<S: Store>(
    store: &S,
    before: Option<MessageId>,
    limit: usize,
) -> Result<Vec<Card>, StoreError> {
    let retractions = store.retractions().await?;
    let mut out = Vec::new();
    for m in store.messages_before(before, limit).await? {
        out.push(build(store, m, &retractions).await?);
    }
    Ok(out)
}

/// O cartão de uma mensagem; None se ela não existe.
pub async fn card_of<S: Store>(store: &S, id: MessageId) -> Result<Option<Card>, StoreError> {
    let message = match store.message(id).await {
        Ok(m) => m,
        Err(StoreError::NotFound) => return Ok(None),
        Err(e) => return Err(e),
    };
    let retractions = store.retractions().await?;
    build(store, message, &retractions).await.map(Some)
}

async fn build<S: Store>(
    store: &S,
    message: Message,
    retractions: &[Retraction],
) -> Result<Card, StoreError> {
    let state = store.message_state(message.id).await?;
    let claims = store.claims_of_message(message.id).await?;
    let ids: Vec<ClaimId> = claims.iter().map(|c| c.id).collect();
    let relations = store.relations_touching(&ids).await?;
    let mut entities = Vec::new();
    let mut seen = HashSet::new();
    for id in claims.iter().flat_map(|c| &c.entities) {
        if seen.insert(*id) {
            entities.extend(store.entity(*id).await?);
        }
    }
    let mut targets = Vec::new();
    for r in relations.iter().filter(|r| ids.contains(&r.from)) {
        targets.extend(store.claim(r.to).await?);
    }
    // Quem substitui ou conclui vem de outras mensagens: `standing` ignora relação de origem desconhecida.
    let mut sources: Vec<Claim> = Vec::new();
    let mut loaded = HashSet::new();
    for r in relations.iter().filter(|r| !ids.contains(&r.from)) {
        if loaded.insert(r.message) {
            sources.extend(store.claims_of_message(r.message).await?);
        }
    }
    let questions = store.questions_of_message(message.id).await?;
    let parts = CardParts {
        claims,
        relations,
        retractions: retractions.to_vec(),
        entities,
        targets,
        sources,
        questions,
    };
    let mut c = card(message, state, parts);
    if c.undone {
        let back: Vec<Claim> = c
            .undone_lines
            .iter()
            .flat_map(|l| l.replaces.iter().chain(&l.concludes))
            .cloned()
            .collect();
        let now = standings(store, &back).await?;
        c.holds_again = back
            .into_iter()
            .filter(|b| now.get(&b.id) == Some(&Standing::Current))
            .collect();
    }
    Ok(c)
}

/// O que apagar de vez uma mensagem leva e devolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgePreview {
    /// Os itens que o cartão mostra, os desfeitos (apagados) também; sem os que saíram com a
    /// pergunta que esperavam.
    pub items: usize,
    pub images: usize,
    /// Itens de outras mensagens que voltam a valer (substituídos ou concluídos só por itens desta).
    pub comes_back: Vec<Claim>,
}

pub async fn purge_preview<S: Store>(store: &S, id: MessageId) -> Result<PurgePreview, StoreError> {
    let message = store.message(id).await?;
    let own = store.claims_of_message(id).await?;
    let retractions = store.retractions().await?;
    let ids: Vec<ClaimId> = own.iter().map(|c| c.id).collect();
    let own_ids: HashSet<ClaimId> = ids.iter().copied().collect();
    // O que o cartão mostra (uma retratação desfeita não conta).
    let active = crate::state::active_retractions(&retractions);
    let questions = store.questions_of_message(id).await?;
    let shown = own
        .iter()
        .filter(|c| {
            let retracted = active
                .iter()
                .any(|r| r.target == RetractionTarget::Claim(c.id));
            !crate::card::left_with_its_question(c, retracted, &questions)
        })
        .count();
    let mut targets: Vec<Claim> = Vec::new();
    for r in store.relations_touching(&ids).await? {
        if own_ids.contains(&r.from)
            && !own_ids.contains(&r.to)
            && !targets.iter().any(|t| t.id == r.to)
        {
            targets.extend(store.claim(r.to).await?);
        }
    }
    let now = standings(store, &targets).await?;
    // Sem as relações desta mensagem: quem sobra decide se o alvo volta.
    let target_ids: Vec<ClaimId> = targets.iter().map(|c| c.id).collect();
    let relations: Vec<_> = store
        .relations_touching(&target_ids)
        .await?
        .into_iter()
        .filter(|r| !own_ids.contains(&r.from))
        .collect();
    let mut pool = targets.clone();
    let mut loaded = HashSet::new();
    for r in &relations {
        if !pool.iter().any(|c| c.id == r.from) && loaded.insert(r.message) {
            pool.extend(store.claims_of_message(r.message).await?);
        }
    }
    let after = standing(&pool, &relations, &retractions);
    let comes_back = targets
        .into_iter()
        .filter(|c| now[&c.id] != Standing::Current && after[&c.id] == Standing::Current)
        .collect();
    Ok(PurgePreview {
        items: shown,
        images: message.attachments.len(),
        comes_back,
    })
}
