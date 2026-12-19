//! O cartão da mensagem: o que uma nota virou depois de organizada, como dado puro.

use crate::ids::ClaimId;
use crate::model::{Claim, Entity, EntityKind, Message, MessageState, Question, Relation};
use crate::model::{RelationKind, Retraction};
use crate::ports::{AskedQuestion, Resolution};
use crate::state::{Standing, standing};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub message: Message,
    pub state: MessageState,
    /// Itens vivos (atuais ou pendentes), na ordem de gravação.
    pub lines: Vec<CardLine>,
    /// A pergunta ainda aberta.
    pub question: Option<Question>,
    /// Perguntas respondidas e o texto da resposta.
    pub answered: Vec<(Question, String)>,
    /// Todos os itens da mensagem foram retratados.
    pub undone: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLine {
    pub claim: Claim,
    /// `Current` ou `Pending`.
    pub standing: Standing,
    /// Nomes como gravados (o projeto reservado vem como `INBOX_NAME`).
    pub projects: Vec<String>,
    pub people: Vec<String>,
    /// O item que este substitui.
    pub replaces: Option<Claim>,
    /// A tarefa que este conclui.
    pub concludes: Option<Claim>,
}

/// As linhas que a `Store` devolve para montar um cartão.
#[derive(Debug, Clone, Default)]
pub struct CardParts {
    /// Itens da mensagem.
    pub claims: Vec<Claim>,
    /// Relações que tocam esses itens.
    pub relations: Vec<Relation>,
    pub retractions: Vec<Retraction>,
    /// Entidades citadas pelos itens (as que não existem ficam de fora).
    pub entities: Vec<Entity>,
    /// Itens que as relações acima apontam (`to`), para o texto de quem foi substituído ou concluído.
    pub targets: Vec<Claim>,
    pub questions: Vec<AskedQuestion>,
}

pub fn card(message: Message, state: MessageState, parts: CardParts) -> Card {
    let st = standing(&parts.claims, &parts.relations, &parts.retractions);
    let names = |c: &Claim, kind: EntityKind| -> Vec<String> {
        c.entities
            .iter()
            .filter_map(|id| {
                parts
                    .entities
                    .iter()
                    .find(|e| e.id == *id && e.kind == kind)
            })
            .map(|e| e.name.clone())
            .collect()
    };
    let target = |c: &Claim, kind: RelationKind| -> Option<Claim> {
        let id: ClaimId = parts
            .relations
            .iter()
            .find(|r| r.kind == kind && r.from == c.id)?
            .to;
        parts.targets.iter().find(|t| t.id == id).cloned()
    };
    // Itens desfeitos (por exemplo os pendentes que a resposta completou) não aparecem.
    let lines = parts
        .claims
        .iter()
        .filter(|c| matches!(st[&c.id], Standing::Current | Standing::Pending(_)))
        .map(|c| CardLine {
            claim: c.clone(),
            standing: st[&c.id],
            projects: names(c, EntityKind::Project),
            people: names(c, EntityKind::Person),
            replaces: target(c, RelationKind::Supersedes),
            concludes: target(c, RelationKind::Concludes),
        })
        .collect();
    let question = parts
        .questions
        .iter()
        .find(|a| a.resolution.is_none())
        .map(|a| a.question.clone());
    let answered = parts
        .questions
        .iter()
        .filter_map(|a| match &a.resolution {
            Some(Resolution::Answered { text, .. }) => Some((a.question.clone(), text.clone())),
            _ => None,
        })
        .collect();
    let undone = !parts.claims.is_empty()
        && parts
            .claims
            .iter()
            .all(|c| st[&c.id] == Standing::Retracted);
    Card {
        message,
        state,
        lines,
        question,
        answered,
        undone,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
    use crate::model::{Author, ClaimKind, RetractionTarget};
    use chrono::{DateTime, Utc};

    fn t() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T14:02:00Z")
            .unwrap()
            .to_utc()
    }

    fn message() -> Message {
        Message {
            id: MessageId::new(t()),
            device: DeviceId::new(t()),
            text: "migração não é só trocar o banco".into(),
            sent_at: t(),
            attachments: vec![],
        }
    }

    fn claim(m: &Message, kind: ClaimKind, text: &str, entities: Vec<EntityId>) -> Claim {
        Claim {
            id: ClaimId::new(t()),
            device: m.device,
            message: m.id,
            kind,
            text: text.into(),
            entities,
            created_at: t(),
            due: None,
            author: Author::User,
            pending_on: None,
        }
    }

    fn relation(kind: RelationKind, from: &Claim, to: &Claim) -> Relation {
        Relation {
            id: RelationId::new(t()),
            kind,
            from: from.id,
            to: to.id,
            message: from.message,
            created_at: t(),
        }
    }

    fn question(m: &Message, text: &str) -> Question {
        Question {
            id: QuestionId::new(t()),
            message: m.id,
            text: text.into(),
            options: vec![],
        }
    }

    fn build(parts: CardParts) -> Card {
        card(message(), MessageState::Structured, parts)
    }

    #[test]
    fn a_decision_that_supersedes_shows_the_old_one() {
        let m = message();
        let old = claim(&m, ClaimKind::Decision, "Banco: Postgres", vec![]);
        let proj = Entity {
            id: EntityId::new(t()),
            kind: EntityKind::Project,
            name: "notas".into(),
        };
        let new = claim(&m, ClaimKind::Decision, "Banco: SQLite", vec![proj.id]);
        let c = build(CardParts {
            relations: vec![relation(RelationKind::Supersedes, &new, &old)],
            claims: vec![new.clone()],
            entities: vec![proj],
            targets: vec![old.clone()],
            ..Default::default()
        });
        assert_eq!(c.lines.len(), 1);
        assert_eq!(c.lines[0].replaces, Some(old));
        assert_eq!(c.lines[0].projects, ["notas"]);
        assert_eq!(c.lines[0].standing, Standing::Current);
        assert!(!c.undone);
    }

    #[test]
    fn a_task_concluded_by_the_message_shows_the_task() {
        let m = message();
        let task = claim(&m, ClaimKind::Task, "Escrever a ação", vec![]);
        let done = claim(&m, ClaimKind::Fact, "A ação ficou pronta", vec![]);
        let c = build(CardParts {
            relations: vec![relation(RelationKind::Concludes, &done, &task)],
            claims: vec![done],
            targets: vec![task.clone()],
            ..Default::default()
        });
        assert_eq!(c.lines[0].concludes, Some(task));
        assert_eq!(c.lines[0].replaces, None);
    }

    #[test]
    fn all_claims_retracted_is_undone_with_no_lines() {
        let m = message();
        let a = claim(&m, ClaimKind::Idea, "Ideia", vec![]);
        let r = Retraction {
            id: RetractionId::new(t()),
            target: RetractionTarget::Claim(a.id),
            at: t(),
            author: Author::User,
        };
        let c = build(CardParts {
            claims: vec![a],
            retractions: vec![r],
            ..Default::default()
        });
        assert!(c.undone);
        assert!(c.lines.is_empty());
    }

    #[test]
    fn a_pending_item_is_pending() {
        let m = message();
        let q = question(&m, "Qual banco?");
        let mut a = claim(&m, ClaimKind::Task, "Migrar o banco", vec![]);
        a.pending_on = Some(q.id);
        let c = build(CardParts {
            claims: vec![a],
            questions: vec![AskedQuestion {
                question: q.clone(),
                resolution: None,
            }],
            ..Default::default()
        });
        assert_eq!(c.lines[0].standing, Standing::Pending(q.id));
        assert_eq!(c.question, Some(q));
    }

    #[test]
    fn an_answered_question_carries_the_answer_text() {
        let m = message();
        let q = question(&m, "Qual banco?");
        let d = question(&m, "Outra?");
        let c = build(CardParts {
            questions: vec![
                AskedQuestion {
                    question: q.clone(),
                    resolution: Some(Resolution::Answered {
                        text: "o da água viva".into(),
                        followed_up: true,
                    }),
                },
                AskedQuestion {
                    question: d,
                    resolution: Some(Resolution::Dismissed),
                },
            ],
            ..Default::default()
        });
        assert_eq!(c.answered, vec![(q, "o da água viva".to_owned())]);
        assert_eq!(c.question, None);
    }

    #[test]
    fn a_structured_note_with_no_items_has_no_lines() {
        let c = build(CardParts::default());
        assert!(c.lines.is_empty());
        assert!(!c.undone);
        assert_eq!(c.state, MessageState::Structured);
    }
}
