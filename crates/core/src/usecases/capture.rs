use crate::ids::MessageId;
use crate::model::{AttachmentRef, Message};
use crate::ports::{Clock, Store, StoreError};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// No text (or only spaces) and no image.
    Empty,
    Store(StoreError),
}

impl From<StoreError> for CaptureError {
    fn from(e: StoreError) -> Self {
        CaptureError::Store(e)
    }
}

/// Stores the message as `Waiting`, before any call to the model. Refuses (`Empty`) only empty text
/// with no image. `images` are (mime, bytes) pairs.
pub async fn capture<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    text: &str,
    images: Vec<(String, Vec<u8>)>,
) -> Result<MessageId, CaptureError> {
    if text.trim().is_empty() && images.is_empty() {
        return Err(CaptureError::Empty);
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
    // A single write: a message with no state record is Waiting by the Store's contract.
    store.add_message(&message, &attachments).await?;
    Ok(message.id)
}
