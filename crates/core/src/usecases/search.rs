//! Text search over claims.

use super::standings;
use crate::ids::ClaimId;
use crate::item_page::is_copy;
use crate::model::Claim;
use crate::ports::{Hit, SearchMode, Store, StoreError};
use crate::state::Standing;
use std::collections::{HashMap, HashSet};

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
    // A moved or edited item appears through its copy when the copy is among the hits too (a moved
    // copy always is: it has its item's text); an edited one whose old text alone matches stays.
    let by_id: HashMap<ClaimId, &Claim> = claims.iter().map(|c| (c.id, c)).collect();
    let moved: HashSet<ClaimId> = claims
        .iter()
        .filter(|c| match st[&c.id] {
            Standing::SupersededBy(n) => by_id.get(&n).is_some_and(|new| is_copy(new, c)),
            _ => false,
        })
        .map(|c| c.id)
        .collect();
    let mut hits: Vec<Hit> = claims
        .into_iter()
        .filter(|c| !moved.contains(&c.id))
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
