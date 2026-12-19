//! Answer or discard the question the model asked.

use crate::ids::{MessageId, QuestionId, RetractionId};
use crate::model::{Author, MessageState, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, standing};
use chrono::{DateTime, Utc};

/// Resolves the question and returns the message to Waiting, in a single write; the next
/// organization receives (question, answer) in the prompt and only completes the pending items.
/// Returns the question's message.
pub async fn answer<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    q: QuestionId,
    text: &str,
) -> Result<MessageId, StoreError> {
    let message = store.question(q).await?.message;
    store
        .resolve_question(q, Some(text), &[], MessageState::Waiting, clock.now())
        .await?;
    Ok(message)
}

/// Discards the question: its pending items are retracted and the message becomes Structured, in a
/// single write. Returns the question's message.
pub async fn dismiss<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    q: QuestionId,
) -> Result<MessageId, StoreError> {
    let question = store.question(q).await?;
    let now = clock.now();
    let pending = pending_retractions(store, q, question.message, Author::User, now).await?;
    store
        .resolve_question(q, None, &pending, MessageState::Structured, now)
        .await?;
    Ok(question.message)
}

/// One retraction for each item of the message still pending on question `q`.
pub(super) async fn pending_retractions<S: Store>(
    store: &S,
    q: QuestionId,
    message: MessageId,
    author: Author,
    at: DateTime<Utc>,
) -> Result<Vec<Retraction>, StoreError> {
    let claims = store.claims_of_message(message).await?;
    let st = standing(&claims, &[], &store.retractions().await?);
    Ok(claims
        .iter()
        .filter(|c| st.get(&c.id) == Some(&Standing::Pending(q)))
        .map(|c| Retraction {
            id: RetractionId::new(at),
            target: RetractionTarget::Claim(c.id),
            at,
            author: author.clone(),
        })
        .collect())
}
