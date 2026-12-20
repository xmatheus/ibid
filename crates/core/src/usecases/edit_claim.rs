//! Rewrite an item's text by hand: like `move_claim`, a new item by the person that supersedes the
//! old one, never an update.

use super::standings;
use crate::ids::{ClaimId, RelationId};
use crate::model::{Author, Claim, Relation, RelationKind};
use crate::ports::{Clock, Store, StoreError};
use crate::state::Standing;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// Superseded, completed, retracted or pending a question: only an item in effect can be edited.
    NotCurrent,
    /// Nothing left after trimming (the model's items are refused the same way).
    Empty,
    /// The same text after trimming: nothing to write.
    Unchanged,
    Store(StoreError),
}

impl From<StoreError> for EditError {
    fn from(e: StoreError) -> Self {
        EditError::Store(e)
    }
}

/// Writes a new item, equal to the old one but from the person and with the trimmed `text`, and a
/// `Supersedes` relation from the new to the old, in a single write. Returns the id of the new item.
pub async fn edit_claim<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    claim: ClaimId,
    text: &str,
) -> Result<ClaimId, EditError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(EditError::Empty);
    }
    let old = store.claim(claim).await?.ok_or(StoreError::NotFound)?;
    if standings(store, std::slice::from_ref(&old))
        .await?
        .get(&old.id)
        != Some(&Standing::Current)
    {
        return Err(EditError::NotCurrent);
    }
    if text == old.text.trim() {
        return Err(EditError::Unchanged);
    }
    let now = clock.now();
    let new = Claim {
        id: ClaimId::new(now),
        device: store.device(),
        created_at: now,
        text: text.to_owned(),
        author: Author::User,
        pending_on: None,
        ..old.clone()
    };
    let relation = Relation {
        id: RelationId::new(now),
        kind: RelationKind::Supersedes,
        from: new.id,
        to: old.id,
        message: old.message,
        created_at: now,
    };
    store.supersede_claim(&new, &relation).await?;
    Ok(new.id)
}
