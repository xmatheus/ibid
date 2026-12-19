//! Busca por texto nas afirmações.

use super::standings;
use crate::ports::{Hit, SearchMode, Store, StoreError};
use crate::state::Standing;

/// Itens com todas as palavras da consulta, mais novos primeiro. Sem `include_superseded` só volta o que está vigente; com ele voltam
/// também substituídos, concluídos, retratados e pendentes, cada um com seu `Standing`.
pub async fn search<S: Store>(
    store: &S,
    query: &str,
    include_superseded: bool,
    limit: usize,
) -> Result<Vec<Hit>, StoreError> {
    // shortcut: busca tudo e filtra aqui, porque o limite da porta vale antes da vigência; trocar se a base crescer.
    let claims = store
        .search_text(query, SearchMode::All, usize::MAX)
        .await?;
    let st = standings(store, &claims).await?;
    let mut hits: Vec<Hit> = claims
        .into_iter()
        .filter_map(|claim| {
            let standing = st[&claim.id];
            (include_superseded || standing == Standing::Current).then_some(Hit { claim, standing })
        })
        .collect();
    // Estável sobre a ordem da porta (gravado por último primeiro): empate de data fica assim.
    hits.sort_by_key(|h| std::cmp::Reverse(h.claim.created_at));
    hits.truncate(limit);
    Ok(hits)
}
