use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Reserved project; the UI shows "Notas sem projeto".
pub const INBOX_NAME: &str = "inbox";

/// The names the window and the command line show for the reserved project, folded: a project
/// created with one of them would sit beside «Notas sem projeto» with the same label.
const INBOX_SHOWN_AS: [&str; 2] = ["notas sem projeto", "notes without a project"];

/// `name` is the reserved project's: its stored name or one of the names it is shown as (ignoring
/// case, accents and surrounding spaces).
pub fn reserved_project_name(name: &str) -> bool {
    let name = crate::fold::fold(name.trim());
    name == INBOX_NAME || INBOX_SHOWN_AS.contains(&name.as_str())
}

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

/// The colour in force of each surviving project that has one; missing means `Default`. `rows` are
/// the colour rows in the order recorded; `chain(id)` is the merge chain from `id` to its survivor,
/// `id` first. A colour is an attribute of the survivor, not a union: a project's own last row wins
/// (an explicit `Default` too). A survivor that never had a row takes the newest last row among the
/// projects merged into it, counting only those whose way up met no other project with a row.
pub fn colors_in_force(
    rows: &[(EntityId, ProjectColor)],
    chain: impl Fn(EntityId) -> Vec<EntityId>,
) -> HashMap<EntityId, ProjectColor> {
    let mut own: HashMap<EntityId, (usize, ProjectColor)> = HashMap::new();
    for (i, (p, c)) in rows.iter().enumerate() {
        own.insert(*p, (i, *c));
    }
    let mut best: HashMap<EntityId, (usize, ProjectColor)> = HashMap::new();
    for (&p, &row) in &own {
        let up = chain(p);
        if up.iter().skip(1).any(|x| own.contains_key(x)) {
            continue;
        }
        let e = best.entry(*up.last().unwrap_or(&p)).or_insert(row);
        if row.0 > e.0 {
            *e = row;
        }
    }
    best.into_iter().map(|(p, (_, c))| (p, c)).collect()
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

impl Entity {
    /// «Notas sem projeto»: the project stored as `INBOX_NAME` (names ignore case).
    pub fn is_inbox(&self) -> bool {
        self.kind == EntityKind::Project && self.name.eq_ignore_ascii_case(INBOX_NAME)
    }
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
    fn a_colour_belongs_to_the_survivor_first() {
        let t0 = DateTime::parse_from_rfc3339("2026-12-18T14:00:00Z")
            .unwrap()
            .to_utc();
        let [a, b, c, d, e] = std::array::from_fn(|_| EntityId::new(t0));
        // c into b, b into a, e into d (latest merge per source).
        let into = [(c, b), (b, a), (e, d)];
        let chain = |mut id: EntityId| {
            let mut v = vec![id];
            while let Some(&(_, to)) = into.iter().find(|(f, _)| *f == id) {
                v.push(to);
                id = to;
            }
            v
        };
        use ProjectColor::*;
        // b has its own (older) row: c's newer one stops at b, and a, with none, takes b's.
        let rows = [(b, Amber), (c, Violet), (d, Default), (e, Plum)];
        let got = colors_in_force(&rows, chain);
        assert_eq!(got.get(&a), Some(&Amber));
        // d reset to Default: its own row wins over the absorbed Plum.
        assert_eq!(got.get(&d), Some(&Default));
        // Only survivors are keys.
        assert_eq!(got.len(), 2);
        // a's own row, even an older one, wins over everything merged into it.
        let rows = [(a, Teal), (b, Amber), (c, Violet)];
        assert_eq!(colors_in_force(&rows, chain).get(&a), Some(&Teal));
        // Without rows of their own on the way, the newest absorbed row wins, and the last row per
        // project counts.
        let rows = [(e, Plum), (c, Violet), (c, Green)];
        assert_eq!(colors_in_force(&rows, chain).get(&a), Some(&Green));
        let rows = [(d, Moss), (c, Violet), (b, Indigo)];
        assert_eq!(colors_in_force(&rows, chain).get(&a), Some(&Indigo));
        assert_eq!(
            colors_in_force(&[(c, Violet), (e, Plum)], chain).get(&a),
            Some(&Violet)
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
