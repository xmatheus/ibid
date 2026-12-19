use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

/// Reserved project; the UI shows "Notas sem projeto".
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

/// The colour of a project's icon, chosen by the person from a closed set. `Default` is the muted
/// text colour: no colour chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ProjectColor {
    #[default]
    Default,
    Amber,
    Olive,
    Moss,
    Green,
    Teal,
    Indigo,
    Violet,
    Plum,
}

impl ProjectColor {
    /// In the order of the swatches: the default first.
    pub const ALL: [ProjectColor; 9] = [
        Self::Default,
        Self::Amber,
        Self::Olive,
        Self::Moss,
        Self::Green,
        Self::Teal,
        Self::Indigo,
        Self::Violet,
        Self::Plum,
    ];

    /// The stable text form, for storage.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Amber => "amber",
            Self::Olive => "olive",
            Self::Moss => "moss",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Indigo => "indigo",
            Self::Violet => "violet",
            Self::Plum => "plum",
        }
    }

    /// Reads `as_str`; a text this version does not know (written by a newer one) is the default.
    pub fn from_text(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|c| c.as_str() == s)
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Author {
    User,
    Model { provider: String, model: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructureFailure {
    /// No model response and no known cause (also those recorded before causes existed).
    ProviderUnavailable,
    Timeout,
    InvalidResponse,
    /// The model program is logged out. Recorded as a new word: an old version of ibid
    /// reads that row as a database error.
    ProviderLoggedOut,
    /// The model program could not reach the model over the network.
    ProviderOffline,
    /// An error in ibid itself interrupted the structuring. It is not retried on its own.
    Internal,
    /// The person cancelled the structuring in the window. Recorded as a new word, like `Internal`.
    /// It is not retried on its own.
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
    /// Who retracted: the user (undo, redo, discard) or the model that completed the answer.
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
    fn every_project_color_reads_back_from_its_text() {
        assert_eq!(ProjectColor::ALL.len(), 9);
        assert_eq!(ProjectColor::ALL[0], ProjectColor::Default);
        for c in ProjectColor::ALL {
            assert_eq!(ProjectColor::from_text(c.as_str()), c, "{c:?}");
        }
        let words: Vec<_> = ProjectColor::ALL.iter().map(|c| c.as_str()).collect();
        assert_eq!(
            words,
            [
                "default", "amber", "olive", "moss", "green", "teal", "indigo", "violet", "plum"
            ]
        );
    }

    #[test]
    fn an_unknown_color_text_is_the_default() {
        for s in ["", "azul", "Amber", "teal ", "ação"] {
            assert_eq!(ProjectColor::from_text(s), ProjectColor::Default, "{s:?}");
        }
    }

    #[test]
    fn ids_sort_by_time() {
        let t = |s| DateTime::parse_from_rfc3339(s).unwrap().to_utc();
        assert!(
            MessageId::new(t("2026-12-18T14:02:00Z")) < MessageId::new(t("2026-12-18T14:03:00Z"))
        );
    }
}
