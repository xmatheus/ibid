//! The message card: what a note became once structured, as pure data.

use crate::ids::{ClaimId, EntityId, MessageId, RetractionId};
use crate::image::cited;
use crate::model::{Claim, Entity, EntityKind, Message, MessageState, Question, Relation};
use crate::model::{RelationKind, Retraction, RetractionTarget};
use crate::ports::{AskedQuestion, Resolution};
use crate::state::{Standing, active_retractions, standing};
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub message: Message,
    pub state: MessageState,
    /// Non-retracted items, in recording order (includes those already superseded or concluded).
    pub lines: Vec<CardLine>,
    /// The still open question.
    pub question: Option<Question>,
    /// Answered questions and the text of the answer.
    pub answered: Vec<(Question, String)>,
    /// All the items of the message were retracted.
    pub undone: bool,
    /// In an undone message, when: the most recent retraction in force on its items.
    pub undone_at: Option<DateTime<Utc>>,
    /// In an undone message, the items as they were (with what they superseded), so the undone card
    /// can show them struck out; empty in the others. Without the items that were waiting on a
    /// question already answered or discarded: those left through the question, not through
    /// undoing.
    pub undone_lines: Vec<CardLine>,
    /// In an undone message, the items it superseded or concluded that are current now; whoever
    /// fills it is `card_of` (the pure `card` does not know their state across the whole database).
    pub holds_again: Vec<Claim>,
    /// The person discarded a question of this message.
    pub dismissed: bool,
    /// Some of its items are out of force only because their project is in «Excluídos»: they do
    /// not make the note undone, and come back with the project.
    pub left_with_project: bool,
}

/// Retracted because it was waiting on an already resolved question (answered or discarded): it
/// disappears from the card without the message having been undone.
pub fn left_with_its_question(c: &Claim, retracted: bool, questions: &[AskedQuestion]) -> bool {
    retracted
        && c.pending_on.is_some_and(|q| {
            questions
                .iter()
                .any(|a| a.question.id == q && a.resolution.is_some())
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLine {
    pub claim: Claim,
    /// The item's state across the whole database, with relations and retractions of any message.
    pub standing: Standing,
    /// Names as recorded (the reserved project comes as `INBOX_NAME`).
    pub projects: Vec<String>,
    /// The project ids, in the order of `projects`: where an item leaves from when moved.
    pub project_ids: Vec<EntityId>,
    pub people: Vec<String>,
    /// The items this one supersedes.
    pub replaces: Vec<Claim>,
    /// The items this one concludes.
    pub concludes: Vec<Claim>,
    /// Filled when `standing` is `SupersededBy`.
    pub replaced_by: Option<Claim>,
    /// Filled when `standing` is `ConcludedBy`.
    pub concluded_by: Option<Claim>,
    /// When it stopped being current: the relation that superseded or concluded it (by hand too),
    /// or the retraction in force that undid it. `None` while it is current or waiting.
    pub ended_at: Option<DateTime<Utc>>,
    /// The sha256 of every image of the item's note, in order, when its text cites one
    /// (`[imagem N]` is the N-th); empty otherwise.
    pub images: Vec<String>,
}

impl CardLine {
    /// Concluded by hand: whoever concluded it is itself.
    pub fn completed_by_hand(&self) -> bool {
        self.concluded_by
            .as_ref()
            .is_some_and(|c| c.id == self.claim.id)
    }
}

/// The rows the `Store` returns to build a card.
#[derive(Debug, Clone, Default)]
pub struct CardParts {
    /// Items of the message.
    pub claims: Vec<Claim>,
    /// Relations that touch those items.
    pub relations: Vec<Relation>,
    pub retractions: Vec<Retraction>,
    /// Entities mentioned by the items (those that do not exist are left out).
    pub entities: Vec<Entity>,
    /// Items the relations above point to (`to`), for the text of whoever was superseded or
    /// concluded.
    pub targets: Vec<Claim>,
    /// Items from other messages that supersede or conclude the items above (the origin of the
    /// relations).
    pub sources: Vec<Claim>,
    pub questions: Vec<AskedQuestion>,
    /// Projects merged into another: (the merged one, the survivor).
    pub survivors: Vec<(EntityId, EntityId)>,
    /// Retractions written by a project exclusion still in force (`held_by_exclusions`).
    pub held: std::collections::HashSet<RetractionId>,
    /// The sha256 of the images of each note whose items cite one.
    pub images: std::collections::HashMap<MessageId, Vec<String>>,
}

/// One row for each item of `parts.claims`, in the same order, retracted ones too: the state of
/// each across the whole database, the names it mentions and what it supersedes, concludes or was
/// superseded by.
pub fn card_lines(parts: &CardParts) -> Vec<CardLine> {
    let mut pool = parts.claims.clone();
    pool.extend(parts.sources.iter().cloned());
    let st = standing(&pool, &parts.relations, &parts.retractions);
    let of_kind = |c: &Claim, kind: EntityKind| -> Vec<&Entity> {
        c.entities
            .iter()
            .filter_map(|id| {
                parts
                    .entities
                    .iter()
                    .find(|e| e.id == *id && e.kind == kind)
            })
            .collect()
    };
    let names = |c: &Claim, kind: EntityKind| -> Vec<String> {
        of_kind(c, kind).iter().map(|e| e.name.clone()).collect()
    };
    let targets = |c: &Claim, kind: RelationKind| -> Vec<Claim> {
        parts
            .relations
            .iter()
            // A manual conclusion is a relation of the item with itself: it does not «conclude»
            // itself.
            .filter(|r| r.kind == kind && r.from == c.id && r.to != c.id)
            .filter_map(|r| parts.targets.iter().find(|t| t.id == r.to).cloned())
            .collect()
    };
    let by = |id: ClaimId| pool.iter().find(|c| c.id == id).cloned();
    let active = active_retractions(&parts.retractions);
    let ended = |c: &Claim| -> Option<DateTime<Utc>> {
        let (kind, from) = match st[&c.id] {
            Standing::SupersededBy(from) => (RelationKind::Supersedes, from),
            Standing::ConcludedBy(from) => (RelationKind::Concludes, from),
            Standing::Retracted => {
                return active
                    .iter()
                    .filter(|r| r.target == RetractionTarget::Claim(c.id))
                    .map(|r| r.at)
                    .max();
            }
            Standing::Current | Standing::Pending(_) => return None,
        };
        parts
            .relations
            .iter()
            .filter(|r| r.kind == kind && r.from == from && r.to == c.id)
            .map(|r| r.created_at)
            .max()
    };
    parts
        .claims
        .iter()
        .map(|c| CardLine {
            claim: c.clone(),
            standing: st[&c.id],
            projects: names(c, EntityKind::Project),
            project_ids: of_kind(c, EntityKind::Project)
                .iter()
                .map(|e| {
                    let alive = parts.survivors.iter().find(|(merged, _)| *merged == e.id);
                    alive.map_or(e.id, |(_, into)| *into)
                })
                .collect(),
            people: names(c, EntityKind::Person),
            replaces: targets(c, RelationKind::Supersedes),
            concludes: targets(c, RelationKind::Concludes),
            replaced_by: match st[&c.id] {
                Standing::SupersededBy(id) => by(id),
                _ => None,
            },
            concluded_by: match st[&c.id] {
                Standing::ConcludedBy(id) => by(id),
                _ => None,
            },
            ended_at: ended(c),
            images: match parts.images.get(&c.message) {
                Some(all) if !cited(&c.text, all.len()).is_empty() => all.clone(),
                _ => Vec::new(),
            },
        })
        .collect()
}

pub fn card(message: Message, state: MessageState, parts: CardParts) -> Card {
    let all = card_lines(&parts);
    let st: std::collections::HashMap<ClaimId, Standing> =
        all.iter().map(|l| (l.claim.id, l.standing)).collect();
    // Only retracted items disappear; superseded or concluded stays on the card, with whoever
    // superseded it.
    let lines = all
        .iter()
        .filter(|l| l.standing != Standing::Retracted)
        .cloned()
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
    let own: Vec<&Claim> = parts
        .claims
        .iter()
        .filter(|c| !left_with_its_question(c, st[&c.id] == Standing::Retracted, &parts.questions))
        .collect();
    let active = active_retractions(&parts.retractions);
    let held = |c: &Claim| {
        active
            .iter()
            .any(|r| r.target == RetractionTarget::Claim(c.id) && parts.held.contains(&r.id))
    };
    let left_with_project = own.iter().any(|c| held(c));
    // An item that left with its project is not undone: the note is undone only by the person.
    let undone = !own.is_empty()
        && !left_with_project
        && own.iter().all(|c| st[&c.id] == Standing::Retracted);
    let dismissed = parts
        .questions
        .iter()
        .any(|a| matches!(a.resolution, Some(Resolution::Dismissed { .. })));
    let undone_at = undone
        .then(|| {
            active_retractions(&parts.retractions)
                .into_iter()
                .filter(|r| {
                    own.iter()
                        .any(|c| r.target == RetractionTarget::Claim(c.id))
                })
                .map(|r| r.at)
                .max()
        })
        .flatten();
    let undone_lines = if undone {
        all.iter()
            .filter(|l| own.iter().any(|c| c.id == l.claim.id))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    Card {
        message,
        state,
        lines,
        question,
        answered,
        undone,
        undone_at,
        undone_lines,
        holds_again: Vec::new(),
        dismissed,
        left_with_project,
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
        let proj_id = proj.id;
        let c = build(CardParts {
            relations: vec![relation(RelationKind::Supersedes, &new, &old)],
            claims: vec![new.clone()],
            entities: vec![proj],
            targets: vec![old.clone()],
            ..Default::default()
        });
        assert_eq!(c.lines.len(), 1);
        assert_eq!(c.lines[0].replaces, vec![old]);
        assert_eq!(c.lines[0].projects, ["notas"]);
        assert_eq!(c.lines[0].project_ids, [proj_id]);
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
        assert_eq!(c.lines[0].concludes, vec![task]);
        assert!(c.lines[0].replaces.is_empty());
    }

    #[test]
    fn one_item_can_replace_two() {
        let m = message();
        let a = claim(&m, ClaimKind::Decision, "Banco: Postgres", vec![]);
        let b = claim(&m, ClaimKind::Decision, "Banco: MySQL", vec![]);
        let new = claim(&m, ClaimKind::Decision, "Banco: SQLite", vec![]);
        let c = build(CardParts {
            relations: vec![
                relation(RelationKind::Supersedes, &new, &a),
                relation(RelationKind::Supersedes, &new, &b),
            ],
            claims: vec![new],
            targets: vec![a.clone(), b.clone()],
            ..Default::default()
        });
        assert_eq!(c.lines[0].replaces, vec![a, b]);
    }

    #[test]
    fn standing_counts_claims_of_other_messages() {
        let m = message();
        let mut later = message();
        later.id = MessageId::new(t() + chrono::Duration::minutes(5));
        let old = claim(&m, ClaimKind::Decision, "Banco: Postgres", vec![]);
        let new = claim(&later, ClaimKind::Decision, "Banco: SQLite", vec![]);
        let task = claim(&m, ClaimKind::Task, "Escrever a ação", vec![]);
        let done = claim(&later, ClaimKind::Fact, "Ação pronta", vec![]);
        let c = build(CardParts {
            relations: vec![
                relation(RelationKind::Supersedes, &new, &old),
                relation(RelationKind::Concludes, &done, &task),
            ],
            claims: vec![old.clone(), task.clone()],
            sources: vec![new.clone(), done.clone()],
            ..Default::default()
        });
        assert_eq!(c.lines.len(), 2);
        assert_eq!(c.lines[0].standing, Standing::SupersededBy(new.id));
        assert_eq!(c.lines[0].replaced_by, Some(new));
        assert_eq!(c.lines[0].concluded_by, None);
        assert_eq!(c.lines[1].standing, Standing::ConcludedBy(done.id));
        assert_eq!(c.lines[1].concluded_by, Some(done));
        assert!(!c.undone);
    }

    #[test]
    fn a_line_says_when_it_was_concluded_and_when_it_was_undone() {
        let m = message();
        let at = |min| t() + chrono::Duration::minutes(min);
        let by_hand = claim(&m, ClaimKind::Task, "Revisar a migração", vec![]);
        let mut by_note = claim(&m, ClaimKind::Task, "Trocar o certificado", vec![]);
        by_note.id = ClaimId::new(at(1));
        let mut done = claim(&m, ClaimKind::Fact, "O certificado foi trocado", vec![]);
        done.id = ClaimId::new(at(2));
        let mut undone = claim(&m, ClaimKind::Idea, "Ação em lote", vec![]);
        undone.id = ClaimId::new(at(3));
        let mut hand = relation(RelationKind::Concludes, &by_hand, &by_hand);
        hand.created_at = at(60);
        let mut note = relation(RelationKind::Concludes, &done, &by_note);
        note.id = RelationId::new(at(4));
        note.created_at = at(90);
        let retract = |target, min| Retraction {
            id: RetractionId::new(at(min)),
            target,
            at: at(min),
            author: Author::User,
        };
        // Undone, redone and undone again: the retraction in force wins.
        let first = retract(RetractionTarget::Claim(undone.id), 100);
        let redo = retract(RetractionTarget::Retraction(first.id), 110);
        let again = retract(RetractionTarget::Claim(undone.id), 120);
        let lines = card_lines(&CardParts {
            claims: vec![by_hand.clone(), by_note.clone(), undone.clone()],
            sources: vec![done],
            relations: vec![hand, note],
            retractions: vec![first, redo, again],
            ..Default::default()
        });
        let of = |c: &Claim| lines.iter().find(|l| l.claim.id == c.id).unwrap();
        assert_eq!(of(&by_hand).ended_at, Some(at(60)));
        assert_eq!(of(&by_note).ended_at, Some(at(90)));
        assert_eq!(of(&undone).ended_at, Some(at(120)));
        assert_eq!(of(&by_hand).standing, Standing::ConcludedBy(by_hand.id));
        let current = card_lines(&CardParts {
            claims: vec![claim(
                &m,
                ClaimKind::Fact,
                "Não é só trocar o banco",
                vec![],
            )],
            ..Default::default()
        });
        assert_eq!(current[0].ended_at, None);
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
    fn a_dismissed_question_is_not_an_undo() {
        let m = message();
        let q = question(&m, "Vale para notas também?");
        let mut pending = claim(&m, ClaimKind::Decision, "Auth via device flow", vec![]);
        pending.pending_on = Some(q.id);
        let kept = claim(&m, ClaimKind::Fact, "O login voltou", vec![]);
        let retract = |c: &Claim| Retraction {
            id: RetractionId::new(t()),
            target: RetractionTarget::Claim(c.id),
            at: t(),
            author: Author::User,
        };
        let dismissed = || AskedQuestion {
            question: q.clone(),
            resolution: Some(Resolution::Dismissed { at: t() }),
        };
        let c = build(CardParts {
            claims: vec![pending.clone()],
            retractions: vec![retract(&pending)],
            questions: vec![dismissed()],
            ..Default::default()
        });
        assert!(!c.undone && c.dismissed, "discarded, not undone");
        assert!(c.lines.is_empty() && c.undone_lines.is_empty());
        assert_eq!(c.undone_at, None);
        // Undone after discarding: only the item that was not waiting on the question comes back,
        // struck out.
        let c = build(CardParts {
            claims: vec![pending.clone(), kept.clone()],
            retractions: vec![retract(&pending), retract(&kept)],
            questions: vec![dismissed()],
            ..Default::default()
        });
        assert!(c.undone && c.dismissed);
        let undone: Vec<_> = c
            .undone_lines
            .iter()
            .map(|l| l.claim.text.as_str())
            .collect();
        assert_eq!(undone, ["O login voltou"]);
        let live = build(CardParts {
            claims: vec![kept],
            ..Default::default()
        });
        assert!(!live.dismissed);
    }

    #[test]
    fn an_undone_card_keeps_what_it_undid_and_when() {
        let m = message();
        let old = claim(&m, ClaimKind::Decision, "Banco: Postgres", vec![]);
        let new = claim(&m, ClaimKind::Decision, "Banco: SQLite", vec![]);
        let rel = relation(RelationKind::Supersedes, &new, &old);
        let at = |min| t() + chrono::Duration::minutes(min);
        let retract = |target, min| Retraction {
            id: RetractionId::new(at(min)),
            target,
            at: at(min),
            author: Author::User,
        };
        let c = build(CardParts {
            claims: vec![new.clone()],
            retractions: vec![
                retract(RetractionTarget::Relation(rel.id), 4),
                retract(RetractionTarget::Claim(new.id), 4),
            ],
            relations: vec![rel],
            targets: vec![old.clone()],
            ..Default::default()
        });
        assert!(c.undone && c.lines.is_empty());
        assert_eq!(c.undone_at, Some(at(4)));
        assert_eq!(c.undone_lines.len(), 1);
        assert_eq!(c.undone_lines[0].claim.text, "Banco: SQLite");
        assert_eq!(c.undone_lines[0].standing, Standing::Retracted);
        assert_eq!(c.undone_lines[0].replaces, vec![old]);
        let live = build(CardParts {
            claims: vec![new],
            ..Default::default()
        });
        assert_eq!((live.undone_at, live.undone_lines.len()), (None, 0));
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
                        at: t(),
                    }),
                },
                AskedQuestion {
                    question: d,
                    resolution: Some(Resolution::Dismissed { at: t() }),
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
