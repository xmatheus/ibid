//! Responder ou descartar a pergunta que o modelo fez.

use crate::ids::{MessageId, QuestionId, RetractionId};
use crate::model::{Author, MessageState, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, standing};
use chrono::{DateTime, Utc};

/// Resolve a pergunta e devolve a mensagem para Waiting, numa escrita só; a próxima organização recebe (pergunta, resposta) no prompt e só completa os itens pendentes.
pub async fn answer<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    q: QuestionId,
    text: &str,
) -> Result<(), StoreError> {
    store
        .resolve_question(q, Some(text), &[], MessageState::Waiting, clock.now())
        .await
}

/// Descarta a pergunta: os itens pendentes dela são retratados e a mensagem vira Structured, numa escrita só.
pub async fn dismiss<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    q: QuestionId,
) -> Result<(), StoreError> {
    let question = store.question(q).await?;
    let now = clock.now();
    let pending = pending_retractions(store, q, question.message, Author::User, now).await?;
    store
        .resolve_question(q, None, &pending, MessageState::Structured, now)
        .await
}

/// Uma retratação para cada item da mensagem ainda pendente da pergunta `q`.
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
