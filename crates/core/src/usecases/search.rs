//! Text search over claims.

use super::standings;
use crate::ports::{Hit, SearchMode, Store, StoreError};
use crate::state::Standing;

/// Items with all the words of the query, newest first. Without `include_superseded` only what is
/// in effect comes back; with it, superseded, completed, retracted and pending ones also come back,
/// each with its `Standing`.
pub async fn search<S: Store>(
    store: &S,
    query: &str,
    include_superseded: bool,
    limit: usize,
) -> Result<Vec<Hit>, StoreError> {
    // shortcut: fetches everything and filters here, because the port's limit applies before
    // standing; change if the base grows.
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
    // Stable over the port's order (stored last first): a date tie stays this way.
    hits.sort_by_key(|h| std::cmp::Reverse(h.claim.created_at));
    hits.truncate(limit);
    Ok(hits)
}
