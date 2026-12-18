use crate::ids::MessageId;
use crate::model::{AttachmentRef, Message, MessageState};
use crate::ports::{Clock, Store, StoreError};
use sha2::{Digest, Sha256};

/// Grava a mensagem como `Waiting`, antes de qualquer chamada ao modelo.
/// Recusa (`Conflict`) só texto vazio sem imagem. `images` são pares (mime, bytes).
pub async fn capture<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    text: &str,
    images: Vec<(String, Vec<u8>)>,
) -> Result<MessageId, StoreError> {
    if text.trim().is_empty() && images.is_empty() {
        return Err(StoreError::Conflict);
    }
    let now = clock.now();
    let attachments: Vec<(AttachmentRef, Vec<u8>)> = images
        .into_iter()
        .map(|(mime, bytes)| {
            let sha256 = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            (AttachmentRef { sha256, mime }, bytes)
        })
        .collect();
    let message = Message {
        id: MessageId::new(now),
        device: store.device(),
        text: text.to_owned(),
        sent_at: now,
        attachments: attachments.iter().map(|(a, _)| a.clone()).collect(),
    };
    store.add_message(&message, &attachments).await?;
    store
        .set_message_state(message.id, MessageState::Waiting, now)
        .await?;
    Ok(message.id)
}
