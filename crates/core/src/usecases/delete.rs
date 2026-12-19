//! Permanently delete a message and everything that came out of it.

use crate::ids::MessageId;
use crate::ports::{Clock, Store, StoreError};

/// The only exception to insert-only. The Store deletes the bytes of attachments left orphaned;
/// their sha256 values come back only as information (the core does not touch the disk).
pub async fn purge<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<Vec<String>, StoreError> {
    store.purge_message(id, clock.now()).await
}
