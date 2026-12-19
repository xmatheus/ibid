//! As linhas de itens como o cartão as monta, para quaisquer itens: uma regra só para o chat,
//! a página do projeto, o painel do item e a busca.

use crate::card::{CardLine, CardParts, card_lines};
use crate::ids::ClaimId;
use crate::model::{Claim, EntityKind, Retraction};
use crate::ports::{Store, StoreError};
use std::collections::HashSet;

/// As linhas que `card_of` monta, para os itens dados, na mesma ordem.
pub async fn item_lines<S: Store>(
    store: &S,
    claims: &[Claim],
) -> Result<Vec<CardLine>, StoreError> {
    let retractions = store.retractions().await?;
    Ok(card_lines(
        &parts_of(store, claims.to_vec(), retractions).await?,
    ))
}

/// O que `card_lines` precisa para julgar os itens dados (sem as perguntas).
pub(super) async fn parts_of<S: Store>(
    store: &S,
    claims: Vec<Claim>,
    retractions: Vec<Retraction>,
) -> Result<CardParts, StoreError> {
    let ids: HashSet<ClaimId> = claims.iter().map(|c| c.id).collect();
    let mut list: Vec<ClaimId> = claims.iter().map(|c| c.id).collect();
    list.dedup();
    let relations = store.relations_touching(&list).await?;
    let mut entities: Vec<crate::model::Entity> = Vec::new();
    let mut seen = HashSet::new();
    for id in claims.iter().flat_map(|c| &c.entities) {
        if seen.insert(*id) {
            entities.extend(store.entity(*id).await?);
        }
    }
    // O nome de um projeto fundido leva ao que sobrou (como em `move_claim`).
    let mut survivors = Vec::new();
    for e in entities.iter().filter(|e| e.kind == EntityKind::Project) {
        if let Some(alive) = store.entity_by_name(EntityKind::Project, &e.name).await?
            && alive.id != e.id
        {
            survivors.push((e.id, alive.id));
        }
    }
    let mut targets: Vec<Claim> = Vec::new();
    let mut wanted = HashSet::new();
    for r in relations.iter().filter(|r| ids.contains(&r.from)) {
        if wanted.insert(r.to) {
            targets.extend(store.claim(r.to).await?);
        }
    }
    // Quem substitui ou conclui vem de outras mensagens: `standing` ignora relação de origem desconhecida.
    let mut sources: Vec<Claim> = Vec::new();
    let mut loaded = HashSet::new();
    for r in relations.iter().filter(|r| !ids.contains(&r.from)) {
        if loaded.insert(r.message) {
            sources.extend(store.claims_of_message(r.message).await?);
        }
    }
    Ok(CardParts {
        claims,
        relations,
        retractions,
        entities,
        targets,
        sources,
        questions: Vec::new(),
        survivors,
    })
}
