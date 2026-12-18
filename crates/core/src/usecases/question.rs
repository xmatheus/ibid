//! Responder ou descartar a pergunta que o modelo fez.

use crate::ids::{MessageId, QuestionId, RetractionId};
use crate::model::{MessageState, Retraction, RetractionTarget};
use crate::ports::{Clock, Store, StoreError};
use crate::state::{Standing, standing};
use chrono::{DateTime, Utc};

/// Resolve a pergunta e devolve a mensagem para Waiting; a próxima organização recebe (pergunta, resposta) no prompt e só completa os itens pendentes.
pub async fn answer<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    q: QuestionId,
    text: &str,
) -> Result<(), StoreError> {
    let question = store.question(q).await?;
    let now = clock.now();
    // Resolve antes: uma organização em curso não vê Waiting sem a resposta gravada.
    store.resolve_question(q, Some(text), now).await?;
    store
        .set_message_state(question.message, MessageState::Waiting, now)
        .await
}

/// Descarta a pergunta: os itens pendentes dela são retratados; a mensagem vira Structured.
pub async fn dismiss<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    q: QuestionId,
) -> Result<(), StoreError> {
    let question = store.question(q).await?;
    let open = store
        .questions_of_message(question.message)
        .await?
        .iter()
        .any(|a| a.question.id == q && a.resolution.is_none());
    if !open {
        return Err(StoreError::Conflict);
    }
    let now = clock.now();
    // Retrata antes de resolver: se cair no meio, repetir o descarte termina o serviço.
    let pending = pending_retractions(store, q, question.message, now).await?;
    store.add_retractions(&pending).await?;
    store.resolve_question(q, None, now).await?;
    store
        .set_message_state(question.message, MessageState::Structured, now)
        .await
}

/// Uma retratação para cada item da mensagem ainda pendente da pergunta `q`.
pub(super) async fn pending_retractions<S: Store>(
    store: &S,
    q: QuestionId,
    message: MessageId,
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
        })
        .collect())
}
