//! Apagar de vez uma mensagem e tudo que saiu dela.

use crate::ids::MessageId;
use crate::ports::{Clock, Store, StoreError};

/// Única exceção ao só-inserir. A Store apaga os bytes dos anexos que ficaram órfãos; os sha256
/// deles voltam só como informação (o core não toca o disco).
pub async fn purge<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    id: MessageId,
) -> Result<Vec<String>, StoreError> {
    store.purge_message(id, clock.now()).await
}
