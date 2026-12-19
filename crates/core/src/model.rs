use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// Projeto reservado; a UI mostra "Notas sem projeto".
pub const INBOX_NAME: &str = "inbox";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaimKind {
    Decision,
    Task,
    Question,
    Fact,
    Idea,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RelationKind {
    Supersedes,
    Concludes,
    Relates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Project,
    Issue,
    PullRequest,
    Person,
    Topic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Author {
    User,
    Model { provider: String, model: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructureFailure {
    /// Sem resposta do modelo, sem causa conhecida (também as gravadas antes de haver causa).
    ProviderUnavailable,
    Timeout,
    InvalidResponse,
    /// O programa do modelo está sem login. Gravada como palavra nova: uma versão antiga do ibid
    /// lê essa linha como erro do banco.
    ProviderLoggedOut,
    /// O programa do modelo não conseguiu falar com ele pela rede.
    ProviderOffline,
    /// Um erro do próprio ibid interrompeu a organização. Não é tentada de novo sozinha.
    Internal,
    /// A pessoa cancelou a organização na janela. Gravada como palavra nova, como `Internal`.
    /// Não é tentada de novo sozinha.
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageState {
    Waiting,
    Structured,
    Unstructured(StructureFailure),
    AwaitingAnswer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentRef {
    pub sha256: String,
    pub mime: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub device: DeviceId,
    pub text: String,
    pub sent_at: DateTime<Utc>,
    pub attachments: Vec<AttachmentRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub kind: EntityKind,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub id: ClaimId,
    pub device: DeviceId,
    pub message: MessageId,
    pub kind: ClaimKind,
    pub text: String,
    pub entities: Vec<EntityId>,
    pub created_at: DateTime<Utc>,
    pub due: Option<NaiveDate>,
    pub author: Author,
    pub pending_on: Option<QuestionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relation {
    pub id: RelationId,
    pub kind: RelationKind,
    pub from: ClaimId,
    pub to: ClaimId,
    pub message: MessageId,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetractionTarget {
    Claim(ClaimId),
    Relation(RelationId),
    Retraction(RetractionId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Retraction {
    pub id: RetractionId,
    pub target: RetractionTarget,
    pub at: DateTime<Utc>,
    /// Quem retratou: o usuário (desfazer, refazer, descartar) ou o modelo que completou a resposta.
    pub author: Author,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Question {
    pub id: QuestionId,
    pub message: MessageId,
    pub text: String,
    pub options: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_serialize_as_lowercase_words() {
        assert_eq!(
            serde_json::to_string(&ClaimKind::Decision).unwrap(),
            "\"decision\""
        );
        assert_eq!(
            serde_json::from_str::<RelationKind>("\"supersedes\"").unwrap(),
            RelationKind::Supersedes
        );
        assert!(serde_json::from_str::<ClaimKind>("\"opinion\"").is_err());
    }

    #[test]
    fn ids_sort_by_time() {
        let t = |s| DateTime::parse_from_rfc3339(s).unwrap().to_utc();
        assert!(
            MessageId::new(t("2026-12-18T14:02:00Z")) < MessageId::new(t("2026-12-18T14:03:00Z"))
        );
    }
}
