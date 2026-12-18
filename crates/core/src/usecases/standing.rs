//! O estado de itens soltos do grafo, com quem os substituiu ou concluiu carregado junto.

use crate::ids::ClaimId;
use crate::model::Claim;
use crate::ports::{Store, StoreError};
use crate::state::{Standing, standing};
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
