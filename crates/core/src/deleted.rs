//! «Excluídos»: the notes and the single items the person deleted, each once, newest first.

use crate::card::CardLine;
use crate::ids::ClaimId;
use crate::item_page::is_copy;
use crate::model::{
    Author, Claim, Entity, Message, Relation, RelationKind, Retraction, RetractionTarget,
};
use crate::state::active_retractions;
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

/// A note deleted whole (`undo_message`, or all its items one by one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedNote {
    pub message: Message,
    /// When: the most recent retraction in force on its items (the card's `undone_at`).
    pub at: DateTime<Utc>,
    /// The projects its items were in, as recorded, each once.
    pub projects: Vec<String>,
}

/// An item deleted alone (`delete_item`) from a note that still has items in effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedItem {
    pub line: CardLine,
    pub at: DateTime<Utc>,
}

/// A project the person excluded («Excluir projeto»), with its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedProject {
    pub project: Entity,
    /// Its items that were in force when it was excluded.
    pub items: usize,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Deleted {
    Note(DeletedNote),
    Item(Box<DeletedItem>),
    Project(DeletedProject),
}

impl Deleted {
    pub fn at(&self) -> DateTime<Utc> {
        match self {
            Deleted::Note(n) => n.at,
            Deleted::Item(i) => i.at,
            Deleted::Project(p) => p.at,
        }
    }
}

/// Of `claims` (a note's items, copies included), those the person deleted one by one, with when,
/// newest first. Each item counts once: an item copied away (moved or edited) is carried by its
/// copy, and a copy whose move or edit was undone (its relation retracted, or its item back in
/// effect) is not a deletion. Items that left with their question are not either.
pub fn deleted_items(
    claims: &[Claim],
    relations: &[Relation],
    retractions: &[Retraction],
) -> Vec<(ClaimId, DateTime<Utc>)> {
    let active = active_retractions(retractions);
    let mut gone: HashSet<ClaimId> = HashSet::new();
    let mut by_user: HashMap<ClaimId, DateTime<Utc>> = HashMap::new();
    let mut dead_relations = HashSet::new();
    for r in &active {
        match r.target {
            RetractionTarget::Claim(id) => {
                gone.insert(id);
                if r.author == Author::User {
                    let at = by_user.entry(id).or_insert(r.at);
                    *at = (*at).max(r.at);
                }
            }
            RetractionTarget::Relation(id) => {
                dead_relations.insert(id);
            }
            RetractionTarget::Retraction(_) => {}
        }
    }
    let find = |id: ClaimId| claims.iter().find(|c| c.id == id);
    // (relation, copy, the item it copies)
    let copies: Vec<(&Relation, ClaimId, ClaimId)> = relations
        .iter()
        .filter(|r| r.kind == RelationKind::Supersedes)
        .filter_map(|r| Some((r, find(r.from)?, find(r.to)?)))
        .filter(|(_, new, old)| is_copy(new, old))
        .map(|(r, new, old)| (r, new.id, old.id))
        .collect();
    let mut out: Vec<(ClaimId, DateTime<Utc>)> = claims
        .iter()
        .filter(|c| c.pending_on.is_none())
        .filter_map(|c| Some((c, *by_user.get(&c.id)?)))
        .filter(|(c, _)| {
            !copies.iter().any(|&(r, new, old)| {
                let live = !dead_relations.contains(&r.id);
                // Carried by its copy.
                (old == c.id && live)
                    // The copy of an undone move or edit.
                    || (new == c.id && (!live || !gone.contains(&old)))
            })
        })
        .map(|(c, at)| (c.id, at))
        .collect();
    out.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, EntityId, MessageId, RelationId, RetractionId};
    use crate::model::ClaimKind;
    use chrono::Duration;

    fn t(min: i64) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-20T14:00:00Z")
            .unwrap()
            .to_utc()
            + Duration::minutes(min)
    }

    fn claim(min: i64, text: &str, author: Author) -> Claim {
        Claim {
            id: ClaimId::new(t(min)),
            device: DeviceId::new(t(0)),
            message: MessageId::new(t(0)),
            kind: ClaimKind::Task,
            text: text.into(),
            entities: vec![EntityId::new(t(0))],
            created_at: t(min),
            due: None,
            author,
            pending_on: None,
        }
    }

    fn model() -> Author {
        Author::Model {
            provider: "claude".into(),
            model: "sonnet".into(),
        }
    }

    /// `new` moved to another project: same text, by the person, another project.
    fn moved(new_min: i64, old: &Claim) -> (Claim, Relation) {
        let mut new = claim(new_min, &old.text, Author::User);
        new.entities = vec![EntityId::new(t(new_min))];
        let r = Relation {
            id: RelationId::new(t(new_min)),
            kind: RelationKind::Supersedes,
            from: new.id,
            to: old.id,
            message: old.message,
            created_at: t(new_min),
        };
        (new, r)
    }

    fn gone(target: RetractionTarget, min: i64, author: Author) -> Retraction {
        Retraction {
            id: RetractionId::new(t(min)),
            target,
            at: t(min),
            author,
        }
    }

    #[test]
    fn a_deleted_item_is_listed_with_when_newest_first() {
        let a = claim(1, "Revisar a migração", model());
        let b = claim(2, "Não é só a ação em lote", model());
        let c = claim(3, "Água viva no relatório", model());
        let rs = [
            gone(RetractionTarget::Claim(a.id), 10, Author::User),
            gone(RetractionTarget::Claim(b.id), 20, Author::User),
        ];
        assert_eq!(
            deleted_items(&[a.clone(), b.clone(), c], &[], &rs),
            [(b.id, t(20)), (a.id, t(10))]
        );
    }

    #[test]
    fn restored_items_and_items_that_left_with_their_question_are_not_listed() {
        let a = claim(1, "Revisar a migração", model());
        let mut pending = claim(2, "Qual ação?", model());
        pending.pending_on = Some(crate::ids::QuestionId::new(t(2)));
        let first = gone(RetractionTarget::Claim(a.id), 10, Author::User);
        let back = gone(RetractionTarget::Retraction(first.id), 11, Author::User);
        let left = gone(RetractionTarget::Claim(pending.id), 12, Author::User);
        assert_eq!(deleted_items(&[a, pending], &[], &[first, back, left]), []);
    }

    #[test]
    fn a_moved_and_deleted_item_counts_once_through_its_copy() {
        let a = claim(1, "Revisar a migração", model());
        let (copy, r) = moved(5, &a);
        // `delete_item` on the copy: the copy and its item, the relation stays.
        let rs = [
            gone(RetractionTarget::Claim(copy.id), 10, Author::User),
            gone(RetractionTarget::Claim(a.id), 10, Author::User),
        ];
        assert_eq!(
            deleted_items(&[a, copy.clone()], &[r], &rs),
            [(copy.id, t(10))]
        );
    }

    #[test]
    fn an_undone_move_is_not_a_deletion_and_its_item_deleted_later_counts_once() {
        let a = claim(1, "Revisar a migração", model());
        let (copy, r) = moved(5, &a);
        // The 8 s «Desfazer» of the move: the copy and its relation.
        let mut rs = vec![
            gone(RetractionTarget::Claim(copy.id), 6, Author::User),
            gone(RetractionTarget::Relation(r.id), 6, Author::User),
        ];
        let claims = [a.clone(), copy.clone()];
        assert_eq!(deleted_items(&claims, std::slice::from_ref(&r), &rs), []);
        rs.push(gone(RetractionTarget::Claim(a.id), 20, Author::User));
        assert_eq!(deleted_items(&claims, &[r], &rs), [(a.id, t(20))]);
    }
}
