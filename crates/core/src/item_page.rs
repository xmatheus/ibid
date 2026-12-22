//! An item's panel: the item, the note it came from, the history and the actions that fit it.

use crate::card::CardLine;
use crate::host::{HostItem, stale};
use crate::ids::ClaimId;
use crate::model::{Author, Claim, ClaimKind, Entity, EntityKind, Message, Question, Relation};
use crate::model::{RelationKind, Retraction, RetractionTarget};
use crate::ports::{AskedQuestion, Resolution};
use crate::state::Standing;
use chrono::{DateTime, Utc};

/// Who made a step of the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    Person,
    Model {
        provider: String,
        model: String,
    },
    /// The GitHub read, and when its repository was last read (`None`: no read recorded).
    HostRead {
        read_at: Option<DateTime<Utc>>,
    },
}

impl From<&Author> for Who {
    fn from(a: &Author) -> Self {
        match a {
            Author::User => Who::Person,
            Author::Model { provider, model } => Who::Model {
                provider: provider.clone(),
                model: model.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The note was written.
    Written,
    /// The item was saved.
    Stored,
    /// ibid asked (the text of the question).
    Asked(String),
    /// The person answered (the text of the answer).
    Answered(String),
    /// This item superseded that one.
    Replaced(Claim),
    /// That item superseded this one.
    ReplacedBy(Claim),
    /// Concluded by another item; None = by hand.
    Completed {
        by: Option<Claim>,
    },
    /// What took it out of force was undone.
    Reopened,
    Undone,
    Redone,
    /// Moved between projects, by names (the inbox as `INBOX_NAME`).
    Moved {
        from: String,
        to: String,
    },
    /// The person rewrote the text by hand; `before`: the text it had.
    Edited {
        before: String,
    },
    /// A mentioned issue or PR closed after the item.
    HostClosed(HostItem),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryStep {
    pub at: DateTime<Utc>,
    pub what: Step,
    pub who: Who,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemAction {
    Complete,
    Move,
    /// Rewrite the text by hand.
    Edit,
    Undo,
    /// Undo the swap.
    Unreplace,
    /// Undo the conclusion.
    Reopen,
    Redo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPage {
    pub line: CardLine,
    pub origin: Message,
    /// From newest to oldest.
    pub steps: Vec<HistoryStep>,
    /// Cache issues and PRs the item mentions.
    pub cites: Vec<HostItem>,
    /// The mentioned ones that closed after the item, if it is current.
    pub stale: Vec<HostItem>,
    /// The open question the item is waiting on.
    pub waits_on: Option<Question>,
    /// The notes that concluded the item (the one in `Step::Completed { by }` is that of
    /// `by.message`).
    pub notes: Vec<Message>,
    pub actions: Vec<ItemAction>,
}

/// The rows an item's history reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HistoryParts {
    /// The note the item came from.
    pub origin: Message,
    /// The questions of that note.
    pub questions: Vec<AskedQuestion>,
    /// The items of the note and those at the other end of the relations.
    pub claims: Vec<Claim>,
    /// The relations that touch those items.
    pub relations: Vec<Relation>,
    pub retractions: Vec<Retraction>,
    /// The entities the items mention (for the names of the projects of a change).
    pub entities: Vec<Entity>,
    /// Cache issues and PRs the item mentions.
    pub cited: Vec<HostItem>,
    /// The last read of each cited item's repository.
    pub read: Vec<(crate::host::RepoRef, DateTime<Utc>)>,
}

/// Changing project is superseding with a copy by the person, with the same kind and text.
pub(crate) fn is_move(new: &Claim, old: &Claim) -> bool {
    new.author == Author::User && new.kind == old.kind && new.text == old.text
}

/// Editing by hand is superseding with a copy by the person, of the same note and kind, with
/// another text (the entities stay).
pub(crate) fn is_edit(new: &Claim, old: &Claim) -> bool {
    new.author == Author::User
        && new.kind == old.kind
        && new.message == old.message
        && new.entities == old.entities
        && new.text != old.text
}

/// A copy made by hand (moved or edited): the same item, so it counts once and continues its
/// lineage.
pub(crate) fn is_copy(new: &Claim, old: &Claim) -> bool {
    is_move(new, old) || is_edit(new, old)
}

/// The items `id` is a copy of (moved or edited by hand), from the nearest to the first, following
/// the `Supersedes` relations of `claims` whether retracted or not. Empty for an item that is not a
/// copy.
pub(crate) fn lineage(id: ClaimId, claims: &[Claim], relations: &[Relation]) -> Vec<ClaimId> {
    let find = |id: ClaimId| claims.iter().find(|c| c.id == id);
    let mut out = Vec::new();
    let mut cur = find(id);
    while let Some(c) = cur {
        cur = relations
            .iter()
            .filter(|r| r.kind == RelationKind::Supersedes && r.from == c.id)
            .filter_map(|r| find(r.to))
            .find(|old| is_copy(c, old) && old.id != id && !out.contains(&old.id));
        out.extend(cur.map(|o| o.id));
    }
    out
}

/// The item was moved: what superseded it is the moved copy.
pub fn moved_away(line: &CardLine) -> bool {
    line.replaced_by
        .as_ref()
        .is_some_and(|new| is_move(new, &line.claim))
}

/// The moved copy: the item it came from (what «Desfazer» on it brings back).
pub fn moved_from(line: &CardLine) -> Option<&Claim> {
    line.replaces.iter().find(|old| is_move(&line.claim, old))
}

/// The item was edited: what superseded it is the edited copy.
pub fn edited_away(line: &CardLine) -> bool {
    line.replaced_by
        .as_ref()
        .is_some_and(|new| is_edit(new, &line.claim))
}

/// The edited copy: the item it came from (what «Desfazer» on it brings back).
pub fn edited_from(line: &CardLine) -> Option<&Claim> {
    line.replaces.iter().find(|old| is_edit(&line.claim, old))
}

/// Moved or edited: what superseded it is its own copy, so it counts once.
pub fn copied_away(line: &CardLine) -> bool {
    moved_away(line) || edited_away(line)
}

/// The actions the item's state allows.
pub fn actions(line: &CardLine) -> Vec<ItemAction> {
    use ItemAction::*;
    match line.standing {
        Standing::Current if line.claim.kind == ClaimKind::Task => {
            vec![Complete, Move, Edit, Undo]
        }
        Standing::Current => vec![Move, Edit, Undo],
        Standing::SupersededBy(_) => vec![Unreplace],
        Standing::ConcludedBy(_) => vec![Reopen],
        // Left with the question it was waiting on: `redo_message` does not bring it back.
        Standing::Retracted if line.claim.pending_on.is_some() => vec![],
        Standing::Retracted => vec![Redo],
        Standing::Pending(_) => vec![],
    }
}

/// The item's history, from the newest step to the oldest (tie: what happened later first). A moved
/// or edited copy continues through the item it came from.
pub(crate) fn history(claim: &Claim, parts: &HistoryParts) -> Vec<HistoryStep> {
    let mut out = Vec::new();
    steps(claim, parts, None, &mut out);
    for i in &parts.cited {
        if let Some(at) = i.closed_at
            && stale(i, claim.created_at)
        {
            out.push(HistoryStep {
                at,
                what: Step::HostClosed(i.clone()),
                who: Who::HostRead {
                    read_at: parts
                        .read
                        .iter()
                        .find(|(r, _)| *r == i.at.repo)
                        .map(|(_, at)| *at),
                },
            });
        }
    }
    let mut out = one_per_act(out);
    out.sort_by_key(|s| s.at);
    out.reverse();
    out
}

/// Undoing or redoing a note writes, in a single act (same instant, same author), one retraction
/// per item and per relation: the original, the moved copy and the change. Each act counts once; if
/// the item itself was undone, the step says so, not that the change was undone.
fn one_per_act(steps: Vec<HistoryStep>) -> Vec<HistoryStep> {
    let group = |s: &Step| match s {
        Step::Undone | Step::Reopened => Some(false),
        Step::Redone => Some(true),
        _ => None,
    };
    let mut out: Vec<HistoryStep> = Vec::with_capacity(steps.len());
    for s in steps {
        let Some(g) = group(&s.what) else {
            out.push(s);
            continue;
        };
        match out
            .iter_mut()
            .find(|k| k.at == s.at && k.who == s.who && group(&k.what) == Some(g))
        {
            Some(k) if s.what == Step::Undone => k.what = Step::Undone,
            Some(_) => {}
            None => out.push(s),
        }
    }
    out
}

/// The steps of `c` in order of occurrence; `came_to`: the moved copy that already counted the
/// change.
fn steps(c: &Claim, p: &HistoryParts, came_to: Option<ClaimId>, out: &mut Vec<HistoryStep>) {
    let find = |id: ClaimId| p.claims.iter().find(|x| x.id == id);
    let step = |at, what, who| HistoryStep { at, what, who };
    let came_from = p.relations.iter().find_map(|r| {
        let old = find(r.to)?;
        (r.kind == RelationKind::Supersedes && r.from == c.id && is_copy(c, old))
            .then_some((r, old))
    });
    match came_from {
        Some((_, old)) => {
            out.push(step(c.created_at, by_hand(old, c, p), Who::Person));
            steps(old, p, Some(c.id), out);
        }
        None => {
            out.push(step(p.origin.sent_at, Step::Written, Who::Person));
            questions(c, p, out);
            out.push(step(c.created_at, Step::Stored, Who::from(&c.author)));
        }
    }
    for r in &p.relations {
        if r.kind == RelationKind::Relates || came_from.is_some_and(|(m, _)| m.id == r.id) {
            continue;
        }
        if r.from == c.id && r.kind == RelationKind::Supersedes {
            // A pending item was never current: it did not supersede anything (yet).
            if let Some(old) = find(r.to).filter(|_| c.pending_on.is_none()) {
                out.push(step(
                    r.created_at,
                    Step::Replaced(old.clone()),
                    Who::from(&c.author),
                ));
            }
            continue;
        }
        if r.to != c.id || Some(r.from) == came_to {
            continue;
        }
        // Of an item that was waiting on a question (pending, or that left with it): never current.
        let Some(other) = find(r.from).filter(|o| o.pending_on.is_none()) else {
            continue;
        };
        let (what, who) = match r.kind {
            RelationKind::Supersedes if is_copy(other, c) => (by_hand(c, other, p), Who::Person),
            RelationKind::Supersedes => (Step::ReplacedBy(other.clone()), Who::from(&other.author)),
            // By hand: the item's relation with itself.
            _ if r.from == r.to => (Step::Completed { by: None }, Who::Person),
            _ => (
                Step::Completed {
                    by: Some(other.clone()),
                },
                Who::from(&other.author),
            ),
        };
        out.push(step(r.created_at, what, who));
        retracted(RetractionTarget::Relation(r.id), &Step::Reopened, p, out);
    }
    retracted(RetractionTarget::Claim(c.id), &Step::Undone, p, out);
}

/// Each retraction of `target` and those that retract them again, in a chain: those of odd depth
/// remove the effect (`undo`), those of even depth restore it (`Redone`).
fn retracted(target: RetractionTarget, undo: &Step, p: &HistoryParts, out: &mut Vec<HistoryStep>) {
    for r in p.retractions.iter().filter(|r| r.target == target) {
        out.push(HistoryStep {
            at: r.at,
            what: undo.clone(),
            who: Who::from(&r.author),
        });
        for again in p
            .retractions
            .iter()
            .filter(|x| x.target == RetractionTarget::Retraction(r.id))
        {
            out.push(HistoryStep {
                at: again.at,
                what: Step::Redone,
                who: Who::from(&again.author),
            });
            retracted(RetractionTarget::Retraction(again.id), undo, p, out);
        }
    }
}

/// What the person changed by hand from `old` to `new`: the text, or the projects.
fn by_hand(old: &Claim, new: &Claim, p: &HistoryParts) -> Step {
    if is_edit(new, old) {
        Step::Edited {
            before: old.text.clone(),
        }
    } else {
        moved(old, new, p)
    }
}

/// The change from `old` to `new`: the projects that left and those that entered.
fn moved(old: &Claim, new: &Claim, p: &HistoryParts) -> Step {
    let names = |a: &Claim, b: &Claim| -> String {
        a.entities
            .iter()
            .filter(|e| !b.entities.contains(e))
            .filter_map(|e| {
                p.entities
                    .iter()
                    .find(|x| x.id == *e && x.kind == EntityKind::Project)
            })
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut to = names(new, old);
    // For a project the item was already in: the destination is what remained.
    if to.is_empty() {
        to = names(
            new,
            &Claim {
                entities: Vec::new(),
                ..new.clone()
            },
        );
    }
    Step::Moved {
        from: names(old, new),
        to,
    }
}

/// The questions of the note that the item waited on: the one that left it pending, or the one
/// answered before it was saved (only the answer writes new items on an already structured note).
/// The answer comes at the instant recorded with it, even before being structured.
fn questions(c: &Claim, p: &HistoryParts, out: &mut Vec<HistoryStep>) {
    let ms = |t: DateTime<Utc>| t.timestamp_millis();
    for a in &p.questions {
        let q = &a.question;
        let asked = q.id.at();
        let answer = match &a.resolution {
            Some(Resolution::Answered { text, at, .. }) => Some((text, *at)),
            _ => None,
        };
        let after = |x: &Claim| x.message == q.message && ms(x.created_at) > ms(asked);
        if c.pending_on != Some(q.id) && !(answer.is_some() && after(c)) {
            continue;
        }
        let asker = p
            .claims
            .iter()
            .find(|x| x.pending_on == Some(q.id))
            .map_or(&c.author, |x| &x.author);
        out.push(HistoryStep {
            at: asked,
            what: Step::Asked(q.text.clone()),
            who: Who::from(asker),
        });
        if let Some((text, at)) = answer {
            out.push(HistoryStep {
                at,
                what: Step::Answered(text.clone()),
                who: Who::Person,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{HostItemKind, HostState};
    use crate::ids::{
        ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId,
    };
    use crate::model::{ClaimKind, EntityKind, RelationKind, RetractionTarget};
    use crate::ports::Resolution;
    use crate::state::Standing;
    use chrono::Duration;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn sonnet() -> Author {
        Author::Model {
            provider: "claude".into(),
            model: "sonnet".into(),
        }
    }

    fn who_sonnet() -> Who {
        Who::from(&sonnet())
    }

    fn message(at: &str, text: &str) -> Message {
        Message {
            id: MessageId::new(t(at)),
            device: DeviceId::new(t(at)),
            text: text.into(),
            sent_at: t(at),
            attachments: vec![],
        }
    }

    fn claim(m: &Message, kind: ClaimKind, text: &str, at: &str, author: Author) -> Claim {
        Claim {
            id: ClaimId::new(t(at)),
            device: m.device,
            message: m.id,
            kind,
            text: text.into(),
            entities: vec![],
            created_at: t(at),
            due: None,
            author,
            pending_on: None,
        }
    }

    fn relation(kind: RelationKind, from: &Claim, to: &Claim) -> Relation {
        Relation {
            id: RelationId::new(from.created_at),
            kind,
            from: from.id,
            to: to.id,
            message: from.message,
            created_at: from.created_at,
        }
    }

    fn retraction(target: RetractionTarget, at: &str) -> Retraction {
        Retraction {
            id: RetractionId::new(t(at)),
            target,
            at: t(at),
            author: Author::User,
        }
    }

    fn parts(origin: &Message) -> HistoryParts {
        HistoryParts {
            origin: origin.clone(),
            questions: vec![],
            claims: vec![],
            relations: vec![],
            retractions: vec![],
            entities: vec![],
            cited: vec![],
            read: vec![],
        }
    }

    fn steps(v: &[HistoryStep]) -> Vec<(DateTime<Utc>, Step, Who)> {
        v.iter()
            .map(|s| (s.at, s.what.clone(), s.who.clone()))
            .collect()
    }

    fn line(kind: ClaimKind, standing: Standing) -> CardLine {
        let m = message("2026-12-18T14:00:00Z", "migração não é só trocar o banco");
        CardLine {
            claim: claim(&m, kind, "Ação em lote", "2026-12-18T14:00:00Z", sonnet()),
            standing,
            projects: vec![],
            project_ids: vec![],
            people: vec![],
            replaces: vec![],
            concludes: vec![],
            replaced_by: None,
            concluded_by: None,
            ended_at: None,
            images: vec![],
        }
    }

    #[test]
    fn actions_follow_the_standing() {
        use ItemAction::*;
        let other = ClaimId::new(t("2026-12-18T15:00:00Z"));
        let q = QuestionId::new(t("2026-12-18T14:00:00Z"));
        let cases = [
            (
                ClaimKind::Task,
                Standing::Current,
                vec![Complete, Move, Edit, Undo],
            ),
            (
                ClaimKind::Decision,
                Standing::Current,
                vec![Move, Edit, Undo],
            ),
            (
                ClaimKind::Fact,
                Standing::SupersededBy(other),
                vec![Unreplace],
            ),
            (ClaimKind::Task, Standing::ConcludedBy(other), vec![Reopen]),
            (ClaimKind::Idea, Standing::Retracted, vec![Redo]),
            (ClaimKind::Decision, Standing::Pending(q), vec![]),
        ];
        for (kind, standing, want) in cases {
            assert_eq!(
                actions(&line(kind, standing)),
                want,
                "{kind:?} {standing:?}"
            );
        }
        // Retracted because it was waiting on an already resolved question: redo does not bring it
        // back.
        let mut left = line(ClaimKind::Decision, Standing::Retracted);
        left.claim.pending_on = Some(q);
        assert_eq!(actions(&left), []);
    }

    #[test]
    fn a_plain_item_was_written_and_stored() {
        let m = message(
            "2026-12-11T10:05:00Z",
            "o @Rafael tira o script de todas as páginas",
        );
        let c = claim(
            &m,
            ClaimKind::Task,
            "Remover o Google Analytics",
            "2026-12-11T10:06:00Z",
            sonnet(),
        );
        assert_eq!(
            steps(&history(&c, &parts(&m))),
            [
                (t("2026-12-11T10:06:00Z"), Step::Stored, who_sonnet()),
                (t("2026-12-11T10:05:00Z"), Step::Written, Who::Person),
            ]
        );
    }

    #[test]
    fn a_decision_that_replaced_another_after_a_question() {
        let before = message("2026-12-02T16:20:00Z", "auth pelo gh");
        let old = claim(
            &before,
            ClaimKind::Decision,
            "Autenticação via gh CLI",
            "2026-12-02T16:20:00Z",
            sonnet(),
        );
        let m = message(
            "2026-12-19T13:58:00Z",
            "no #api vamos trocar a auth pra oauth device flow",
        );
        let q = Question {
            id: QuestionId::new(t("2026-12-19T13:58:00Z")),
            message: m.id,
            text: "A troca vale para notas também?".into(),
            options: vec![],
        };
        let mut pending = claim(
            &m,
            ClaimKind::Decision,
            "Autenticação por OAuth",
            "2026-12-19T13:58:00Z",
            sonnet(),
        );
        pending.pending_on = Some(q.id);
        let new = claim(
            &m,
            ClaimKind::Decision,
            "Autenticação por OAuth device flow",
            "2026-12-19T14:01:00Z",
            sonnet(),
        );
        let mut p = parts(&m);
        p.questions = vec![AskedQuestion {
            question: q.clone(),
            resolution: Some(Resolution::Answered {
                text: "muda nos dois".into(),
                followed_up: true,
                at: t("2026-12-19T14:00:00Z"),
            }),
        }];
        p.relations = vec![relation(RelationKind::Supersedes, &new, &old)];
        p.claims = vec![pending, new.clone(), old.clone()];
        let at = t("2026-12-19T14:01:00Z");
        assert_eq!(
            steps(&history(&new, &p)),
            [
                (at, Step::Replaced(old), who_sonnet()),
                (at, Step::Stored, who_sonnet()),
                (
                    t("2026-12-19T14:00:00Z"),
                    Step::Answered("muda nos dois".into()),
                    Who::Person
                ),
                (t("2026-12-19T13:58:00Z"), Step::Asked(q.text), who_sonnet()),
                (t("2026-12-19T13:58:00Z"), Step::Written, Who::Person),
            ]
        );
    }

    #[test]
    fn undone_and_redone() {
        let m = message("2026-12-14T21:40:00Z", "a fonte vai mudar? acho que não");
        let c = claim(
            &m,
            ClaimKind::Task,
            "Trocar a fonte",
            "2026-12-14T21:40:00Z",
            sonnet(),
        );
        let undo = retraction(RetractionTarget::Claim(c.id), "2026-12-14T21:43:00Z");
        let redo = retraction(
            RetractionTarget::Retraction(undo.id),
            "2026-12-14T21:44:00Z",
        );
        let mut p = parts(&m);
        p.retractions = vec![undo, redo];
        let got = steps(&history(&c, &p));
        assert_eq!(
            got[..2],
            [
                (t("2026-12-14T21:44:00Z"), Step::Redone, Who::Person),
                (t("2026-12-14T21:43:00Z"), Step::Undone, Who::Person),
            ]
        );
        assert_eq!(got.len(), 4);
    }

    #[test]
    fn completed_by_another_note_and_by_hand() {
        let m = message(
            "2026-12-08T09:12:00Z",
            "a @Maria marca as fotos da assembleia até terça",
        );
        let task = claim(
            &m,
            ClaimKind::Task,
            "Marcar as fotos da assembleia",
            "2026-12-08T09:12:00Z",
            sonnet(),
        );
        let later = message("2026-12-17T11:00:00Z", "fotos feitas, ficaram ótimas");
        let done = claim(
            &later,
            ClaimKind::Fact,
            "As fotos foram feitas",
            "2026-12-17T11:00:00Z",
            sonnet(),
        );
        let mut p = parts(&m);
        p.claims = vec![task.clone(), done.clone()];
        p.relations = vec![relation(RelationKind::Concludes, &done, &task)];
        assert_eq!(
            steps(&history(&task, &p))[0],
            (
                t("2026-12-17T11:00:00Z"),
                Step::Completed { by: Some(done) },
                who_sonnet()
            )
        );
        // A note by the person that concludes the task: concluded by that note, not by hand.
        let by_note = claim(
            &later,
            ClaimKind::Fact,
            "Fotos entregues",
            "2026-12-17T12:00:00Z",
            Author::User,
        );
        p.claims = vec![task.clone(), by_note.clone()];
        p.relations = vec![relation(RelationKind::Concludes, &by_note, &task)];
        assert_eq!(
            steps(&history(&task, &p))[0],
            (
                t("2026-12-17T12:00:00Z"),
                Step::Completed { by: Some(by_note) },
                Who::Person
            )
        );
        // By hand: the item's relation with itself, at its instant, by the person (the item is the
        // model's).
        let by_hand = Relation {
            id: RelationId::new(t("2026-12-17T13:00:00Z")),
            kind: RelationKind::Concludes,
            from: task.id,
            to: task.id,
            message: task.message,
            created_at: t("2026-12-17T13:00:00Z"),
        };
        p.claims = vec![task.clone()];
        p.relations = vec![by_hand.clone()];
        let got = steps(&history(&task, &p));
        assert_eq!(
            got[0],
            (
                t("2026-12-17T13:00:00Z"),
                Step::Completed { by: None },
                Who::Person
            )
        );
        assert_eq!(got.len(), 3, "a single step for the self-relation");
        // Reopened: the relation's retraction.
        p.retractions = vec![retraction(
            RetractionTarget::Relation(by_hand.id),
            "2026-12-17T14:00:00Z",
        )];
        assert_eq!(
            steps(&history(&task, &p))[0],
            (t("2026-12-17T14:00:00Z"), Step::Reopened, Who::Person)
        );
    }

    #[test]
    fn a_replacement_that_never_took_effect_is_not_in_the_history() {
        let before = message("2026-12-02T16:20:00Z", "banco postgres");
        let old = claim(
            &before,
            ClaimKind::Decision,
            "Banco: Postgres",
            "2026-12-02T16:20:00Z",
            sonnet(),
        );
        let m = message("2026-12-19T13:58:00Z", "banco sqlite? não sei");
        let q = Question {
            id: QuestionId::new(t("2026-12-19T13:58:00Z")),
            message: m.id,
            text: "Vale para a migração também?".into(),
            options: vec![],
        };
        let mut pending = claim(
            &m,
            ClaimKind::Decision,
            "Banco: SQLite",
            "2026-12-19T13:58:00Z",
            sonnet(),
        );
        pending.pending_on = Some(q.id);
        let mut p = parts(&before);
        p.claims = vec![old.clone(), pending.clone()];
        p.relations = vec![relation(RelationKind::Supersedes, &pending, &old)];
        let has = |v: &[HistoryStep], f: fn(&Step) -> bool| v.iter().any(|s| f(&s.what));
        let replaced_by = |s: &Step| matches!(s, Step::ReplacedBy(_));
        let replaced = |s: &Step| matches!(s, Step::Replaced(_));
        // Pending behind the question.
        assert!(!has(&history(&old, &p), replaced_by));
        let mut own = parts(&m);
        own.claims = p.claims.clone();
        own.relations = p.relations.clone();
        assert!(!has(&history(&pending, &own), replaced));
        // Discarded: the pending one left without ever having been current.
        p.retractions = vec![retraction(
            RetractionTarget::Claim(pending.id),
            "2026-12-19T14:00:00Z",
        )];
        assert!(!has(&history(&old, &p), replaced_by));
        // Answered and completed: the new item is current, and the swap appears.
        let fresh = claim(
            &m,
            ClaimKind::Decision,
            "Banco: SQLite na migração",
            "2026-12-19T14:01:00Z",
            sonnet(),
        );
        p.claims.push(fresh.clone());
        p.relations
            .push(relation(RelationKind::Supersedes, &fresh, &old));
        assert_eq!(
            steps(&history(&old, &p))[0],
            (
                t("2026-12-19T14:01:00Z"),
                Step::ReplacedBy(fresh),
                who_sonnet()
            )
        );
    }

    #[test]
    fn an_answer_not_followed_up_yet_is_a_step_at_its_own_instant() {
        let m = message("2026-12-19T13:58:00Z", "remarcar a apresentação");
        let q = Question {
            id: QuestionId::new(t("2026-12-19T13:58:00Z")),
            message: m.id,
            text: "Qual apresentação?".into(),
            options: vec![],
        };
        let mut pending = claim(
            &m,
            ClaimKind::Task,
            "Remarcar a apresentação",
            "2026-12-19T13:58:00Z",
            sonnet(),
        );
        pending.pending_on = Some(q.id);
        let mut p = parts(&m);
        p.claims = vec![pending.clone()];
        p.questions = vec![AskedQuestion {
            question: q,
            resolution: Some(Resolution::Answered {
                text: "a da migração".into(),
                followed_up: false,
                at: t("2026-12-19T14:10:00Z"),
            }),
        }];
        assert_eq!(
            steps(&history(&pending, &p))[0],
            (
                t("2026-12-19T14:10:00Z"),
                Step::Answered("a da migração".into()),
                Who::Person
            )
        );
    }

    #[test]
    fn a_move_always_names_where_the_item_went() {
        let m = message("2026-11-25T09:00:00Z", "prazo do jurídico: 10/01");
        let project = |at: &str, name: &str| Entity {
            id: EntityId::new(t(at)),
            kind: EntityKind::Project,
            name: name.into(),
        };
        let notas = project("2026-11-01T00:00:00Z", "notas");
        let api = project("2026-11-02T00:00:00Z", "api");
        let inbox = project("2026-11-03T00:00:00Z", crate::model::INBOX_NAME);
        let mut old = claim(
            &m,
            ClaimKind::Decision,
            "Prazo do jurídico: 10/01",
            "2026-11-25T09:01:00Z",
            sonnet(),
        );
        let moved_to = |old: &Claim, to: Vec<EntityId>| {
            let copy = Claim {
                id: ClaimId::new(t("2026-11-29T10:00:00Z")),
                created_at: t("2026-11-29T10:00:00Z"),
                entities: to,
                author: Author::User,
                ..old.clone()
            };
            let mut p = parts(&m);
            p.claims = vec![old.clone(), copy.clone()];
            p.relations = vec![relation(RelationKind::Supersedes, &copy, old)];
            p.entities = vec![notas.clone(), api.clone(), inbox.clone()];
            history(&copy, &p)[0].what.clone()
        };
        let moved = |from: &str, to: &str| Step::Moved {
            from: from.into(),
            to: to.into(),
        };
        // In two projects, moved from one to the other.
        old.entities = vec![notas.id, api.id];
        assert_eq!(moved_to(&old, vec![api.id]), moved("notas", "api"));
        // To the notes without a project and back.
        old.entities = vec![notas.id];
        assert_eq!(
            moved_to(&old, vec![inbox.id]),
            moved("notas", crate::model::INBOX_NAME)
        );
        old.entities = vec![notas.id, inbox.id];
        assert_eq!(
            moved_to(&old, vec![inbox.id]),
            moved("notas", crate::model::INBOX_NAME)
        );
        old.entities = vec![inbox.id];
        assert_eq!(
            moved_to(&old, vec![notas.id]),
            moved(crate::model::INBOX_NAME, "notas")
        );
    }

    #[test]
    fn moved_from_the_inbox_continues_through_the_original() {
        let m = message("2026-11-25T09:00:00Z", "prazo do jurídico: 10/01");
        let inbox = Entity {
            id: EntityId::new(t("2026-11-01T00:00:00Z")),
            kind: EntityKind::Project,
            name: crate::model::INBOX_NAME.into(),
        };
        let site = Entity {
            id: EntityId::new(t("2026-11-02T00:00:00Z")),
            kind: EntityKind::Project,
            name: "site-institucional".into(),
        };
        let mut old = claim(
            &m,
            ClaimKind::Decision,
            "Prazo do jurídico: 10/01",
            "2026-11-25T09:01:00Z",
            sonnet(),
        );
        old.entities = vec![inbox.id];
        let copy = Claim {
            id: ClaimId::new(t("2026-11-29T10:00:00Z")),
            created_at: t("2026-11-29T10:00:00Z"),
            entities: vec![site.id],
            author: Author::User,
            ..old.clone()
        };
        let mut p = parts(&m);
        p.claims = vec![old.clone(), copy.clone()];
        p.relations = vec![relation(RelationKind::Supersedes, &copy, &old)];
        p.entities = vec![inbox, site];
        let moved = (
            t("2026-11-29T10:00:00Z"),
            Step::Moved {
                from: crate::model::INBOX_NAME.into(),
                to: "site-institucional".into(),
            },
            Who::Person,
        );
        assert_eq!(
            steps(&history(&copy, &p)),
            [
                moved.clone(),
                (t("2026-11-25T09:01:00Z"), Step::Stored, who_sonnet()),
                (t("2026-11-25T09:00:00Z"), Step::Written, Who::Person),
            ]
        );
        // Seen from the original: the same change, not a substitution.
        assert_eq!(steps(&history(&old, &p))[0], moved);
    }

    /// Undoing the note of a moved item writes, in a single act, one retraction for the original,
    /// one for the copy and one for the change; redoing, as many. The history counts each act once,
    /// seen from the copy or from the original.
    #[test]
    fn undoing_and_redoing_the_note_of_a_moved_item_is_one_step_each() {
        let m = message("2026-11-25T09:00:00Z", "prazo do jurídico: 10/01");
        let old = claim(
            &m,
            ClaimKind::Decision,
            "Prazo do jurídico: 10/01",
            "2026-11-25T09:01:00Z",
            sonnet(),
        );
        let copy = Claim {
            id: ClaimId::new(t("2026-11-29T10:00:00Z")),
            created_at: t("2026-11-29T10:00:00Z"),
            author: Author::User,
            ..old.clone()
        };
        let mv = relation(RelationKind::Supersedes, &copy, &old);
        let undo = "2026-12-01T10:00:00Z";
        let redo = "2026-12-02T10:00:00Z";
        let undone: Vec<Retraction> = [
            RetractionTarget::Claim(old.id),
            RetractionTarget::Claim(copy.id),
            RetractionTarget::Relation(mv.id),
        ]
        .into_iter()
        .map(|target| retraction(target, undo))
        .collect();
        // Each retraction with its own id, at the same instant, as `undo_plan` writes.
        let undone: Vec<Retraction> = undone
            .into_iter()
            .enumerate()
            .map(|(i, r)| Retraction {
                id: RetractionId::new(t(undo) + Duration::nanoseconds(i as i64)),
                ..r
            })
            .collect();
        let redone: Vec<Retraction> = undone
            .iter()
            .enumerate()
            .map(|(i, r)| Retraction {
                id: RetractionId::new(t(redo) + Duration::nanoseconds(i as i64)),
                ..retraction(RetractionTarget::Retraction(r.id), redo)
            })
            .collect();
        let mut p = parts(&m);
        p.claims = vec![old.clone(), copy.clone()];
        p.relations = vec![mv];
        p.retractions = undone.into_iter().chain(redone).collect();
        let acts = |c: &Claim| -> Vec<Step> {
            history(c, &p)
                .into_iter()
                .map(|s| s.what)
                .filter(|w| matches!(w, Step::Undone | Step::Redone | Step::Reopened))
                .collect()
        };
        assert_eq!(
            acts(&copy),
            [Step::Redone, Step::Undone],
            "through the copy"
        );
        assert_eq!(
            acts(&old),
            [Step::Redone, Step::Undone],
            "through the original"
        );
        assert_eq!(
            history(&copy, &p).len(),
            5,
            "written, saved, moved, undone, redone"
        );
    }

    #[test]
    fn a_cited_pr_that_merged_later() {
        let m = message("2026-12-11T10:05:00Z", "o GA sai #43");
        let c = claim(
            &m,
            ClaimKind::Task,
            "Remover o Google Analytics",
            "2026-12-11T10:05:00Z",
            sonnet(),
        );
        let merged = t("2026-12-18T19:02:00Z");
        let pr = HostItem {
            at: "cooperativa-sul/site#43".parse().unwrap(),
            kind: HostItemKind::PullRequest,
            title: "Remove o Google Analytics e adota o Plausible".into(),
            state: HostState::Merged,
            url: String::new(),
            updated_at: merged,
            closed_at: Some(merged),
        };
        let before = HostItem {
            closed_at: Some(c.created_at - Duration::days(1)),
            at: "cooperativa-sul/site#40".parse().unwrap(),
            ..pr.clone()
        };
        let mut p = parts(&m);
        p.cited = vec![pr.clone(), before];
        let got = steps(&history(&c, &p));
        assert_eq!(
            got[0],
            (
                merged,
                Step::HostClosed(pr),
                Who::HostRead { read_at: None }
            )
        );
        assert_eq!(got.len(), 3);
    }
}
