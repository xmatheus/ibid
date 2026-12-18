//! Busca por texto nas afirmações.

use crate::ports::{Hit, Store, StoreError};
use crate::project_view::standings;
use crate::state::Standing;

/// Mais novos primeiro. Sem `include_superseded` só volta o que está vigente; com ele voltam
/// também substituídos, concluídos, retratados e pendentes, cada um com seu `Standing`.
pub async fn search<S: Store>(
    store: &S,
    query: &str,
    include_superseded: bool,
    limit: usize,
) -> Result<Vec<Hit>, StoreError> {
    // shortcut: busca tudo e filtra aqui, porque o limite da porta vale antes da vigência; trocar se a base crescer.
    let claims = store.search_text(query, usize::MAX).await?;
    let st = standings(store, &claims).await?;
    let mut hits: Vec<Hit> = claims
        .into_iter()
        .filter_map(|claim| {
            let standing = st[&claim.id];
            (include_superseded || standing == Standing::Current).then_some(Hit { claim, standing })
        })
        .collect();
    // Estável e depois invertido: empate de data fica com o gravado por último na frente.
    hits.sort_by_key(|h| h.claim.created_at);
    hits.reverse();
    hits.truncate(limit);
    Ok(hits)
}
