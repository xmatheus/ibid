use crate::ids::{ClaimId, EntityId, QuestionId, RetractionId};
use crate::model::{Author, Claim, Relation, RelationKind, Retraction, RetractionTarget};
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Current,
    SupersededBy(ClaimId),
    ConcludedBy(ClaimId),
    Retracted,
    Pending(QuestionId),
}

fn is_active(
    id: RetractionId,
    by_target: &HashMap<RetractionId, Vec<RetractionId>>,
    memo: &mut HashMap<RetractionId, bool>,
) -> bool {
    if let Some(&v) = memo.get(&id) {
        return v;
    }
    // Guard against a malformed cycle: while visited, it counts as inactive.
    memo.insert(id, false);
    let v = !by_target
        .get(&id)
        .is_some_and(|ts| ts.iter().any(|&t| is_active(t, by_target, memo)));
    memo.insert(id, v);
    v
}

/// Retractions in force: no retraction in force targets them; decided by the graph, not the clock.
pub fn active_retractions(retractions: &[Retraction]) -> Vec<&Retraction> {
    let mut by_target: HashMap<RetractionId, Vec<RetractionId>> = HashMap::new();
    for r in retractions {
        if let RetractionTarget::Retraction(t) = r.target {
            by_target.entry(t).or_default().push(r.id);
        }
    }
    let mut memo = HashMap::new();
    retractions
        .iter()
        .filter(|r| is_active(r.id, &by_target, &mut memo))
        .collect()
}

/// What `standing` reads of an item: whole or as an outline.
pub trait Judged {
    fn id(&self) -> ClaimId;
    fn pending_on(&self) -> Option<QuestionId>;
}

impl Judged for Claim {
    fn id(&self) -> ClaimId {
        self.id
    }
    fn pending_on(&self) -> Option<QuestionId> {
        self.pending_on
    }
}

impl Judged for crate::model::ItemOutline {
    fn id(&self) -> ClaimId {
        self.id
    }
    fn pending_on(&self) -> Option<QuestionId> {
        self.pending_on
    }
}

/// State of each item. Precedence: Retracted > Pending > SupersededBy > ConcludedBy > Current.
pub fn standing<C: Judged>(
    claims: &[C],
    relations: &[Relation],
    retractions: &[Retraction],
) -> HashMap<ClaimId, Standing> {
    let active = active_retractions(retractions);

    let mut retracted_claims = HashSet::new();
    let mut retracted_relations = HashSet::new();
    for r in &active {
        match r.target {
            RetractionTarget::Claim(id) => retracted_claims.insert(id),
            RetractionTarget::Relation(id) => retracted_relations.insert(id),
            RetractionTarget::Retraction(_) => continue,
        };
    }

    let mut out: HashMap<ClaimId, Standing> = claims
        .iter()
        .map(|c| {
            let s = if retracted_claims.contains(&c.id()) {
                Standing::Retracted
            } else if let Some(q) = c.pending_on() {
                Standing::Pending(q)
            } else {
                Standing::Current
            };
            (c.id(), s)
        })
        .collect();

    // An unknown `from` is also inert.
    let inert = |id: &ClaimId| {
        matches!(
            out.get(id),
            None | Some(Standing::Retracted | Standing::Pending(_))
        )
    };
    let live: Vec<&Relation> = relations
        .iter()
        .filter(|r| !retracted_relations.contains(&r.id) && !inert(&r.from))
        .collect();
    // Supersedes before Concludes: the first that matches wins.
    for kind in [RelationKind::Supersedes, RelationKind::Concludes] {
        for r in live.iter().filter(|r| r.kind == kind) {
            if let Some(s) = out.get_mut(&r.to).filter(|s| **s == Standing::Current) {
                *s = match kind {
                    RelationKind::Supersedes => Standing::SupersededBy(r.from),
                    _ => Standing::ConcludedBy(r.from),
                };
            }
        }
    }
    out
}

/// Current items, by `created_at` (stable sort: a tie keeps the input order).
pub fn current_claims<'a>(
    claims: &'a [Claim],
    relations: &[Relation],
    retractions: &[Retraction],
) -> Vec<&'a Claim> {
    let st = standing(claims, relations, retractions);
    let mut v: Vec<&Claim> = claims
        .iter()
        .filter(|c| st.get(&c.id) == Some(&Standing::Current))
        .collect();
    v.sort_by_key(|c| c.created_at);
    v
}

/// The holds the exclusions in force stand for on items left in force with every project
/// excluded (a database written before projects were resolved by id, or any other path): one per
/// such item, as its last project's exclusion would have written it, so every read judges it gone
/// with that exclusion and back when any of its projects is restored. Nothing is stored.
///
/// `excluded`: each excluded project with its exclusion instant and its items; `survivor`: the
/// survivor of each project entity those items mention (non-projects are absent); `active`: the
/// retractions in force. Skips items already retracted or pending, like the exclusion itself. A
/// hold's id is the item's own UUID (one per item, never stored).
pub fn orphan_holds(
    excluded: &[(EntityId, DateTime<Utc>, Vec<Claim>)],
    survivor: &HashMap<EntityId, EntityId>,
    active: &[&Retraction],
) -> Vec<Retraction> {
    let gone: HashSet<ClaimId> = active
        .iter()
        .filter_map(|r| match r.target {
            RetractionTarget::Claim(c) => Some(c),
            _ => None,
        })
        .collect();
    let at: HashMap<EntityId, DateTime<Utc>> =
        excluded.iter().map(|(p, at, _)| (*p, *at)).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for c in excluded.iter().flat_map(|(_, _, cs)| cs) {
        if !seen.insert(c.id) || gone.contains(&c.id) || c.pending_on.is_some() {
            continue;
        }
        let instants: Option<Vec<DateTime<Utc>>> = c
            .entities
            .iter()
            .filter_map(|e| survivor.get(e))
            .map(|s| at.get(s).copied())
            .collect();
        // Some project of it is live (None), or it has no project at all (empty).
        if let Some(last) = instants.and_then(|v| v.into_iter().max()) {
            out.push(Retraction {
                id: RetractionId(c.id.0),
                target: RetractionTarget::Claim(c.id),
                at: last,
                author: Author::User,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, MessageId, RelationId};
    use crate::model::{Author, ClaimKind};
    use chrono::Duration;

    fn t0() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T14:00:00Z")
            .unwrap()
            .to_utc()
    }

    fn claim(n: i64) -> Claim {
        let at = t0() + Duration::minutes(n);
        Claim {
            id: ClaimId::new(at),
            device: DeviceId::new(at),
            message: MessageId::new(at),
            kind: ClaimKind::Task,
            text: format!("ação {n}: não é só migração"),
            entities: vec![],
            created_at: at,
            due: None,
            author: Author::User,
            pending_on: None,
        }
    }

    fn rel(kind: RelationKind, from: &Claim, to: &Claim) -> Relation {
        Relation {
            id: RelationId::new(from.created_at),
            kind,
            from: from.id,
            to: to.id,
            message: from.message,
            created_at: from.created_at,
        }
    }

    fn retract(target: RetractionTarget, minute: i64) -> Retraction {
        let at = t0() + Duration::hours(1) + Duration::minutes(minute);
        Retraction {
            id: RetractionId::new(at),
            target,
            at,
            author: Author::User,
        }
    }

    fn ids(v: Vec<&Claim>) -> Vec<ClaimId> {
        v.into_iter().map(|c| c.id).collect()
    }

    #[test]
    fn superseded_claim_is_not_current() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let cs = [a, b.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &[])), [b.id]);
    }

    #[test]
    fn concluded_task_is_not_current() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Concludes, &b, &a)];
        let cs = [a, b.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &[])), [b.id]);
    }

    #[test]
    fn relates_changes_nothing() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Relates, &b, &a)];
        let cs = [a.clone(), b.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &[])), [a.id, b.id]);
    }

    #[test]
    fn undoing_a_claim_restores_what_it_superseded() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let x = [retract(RetractionTarget::Claim(b.id), 0)];
        let cs = [a.clone(), b];
        assert_eq!(ids(current_claims(&cs, &r, &x)), [a.id]);
    }

    #[test]
    fn undoing_a_relation_keeps_both_claims() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let x = [retract(RetractionTarget::Relation(r[0].id), 0)];
        let cs = [a.clone(), b.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &x)), [a.id, b.id]);
    }

    #[test]
    fn redo_is_retracting_the_retraction() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let x = retract(RetractionTarget::Claim(b.id), 0);
        let redo = retract(RetractionTarget::Retraction(x.id), 1);
        let cs = [a, b.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &[x, redo])), [b.id]);
    }

    #[test]
    fn pending_claim_supersedes_nothing_yet() {
        let (a, mut b) = (claim(1), claim(2));
        let q = QuestionId::new(t0());
        b.pending_on = Some(q);
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let cs = [a.clone(), b.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &[])), [a.id]);
        assert_eq!(standing(&cs, &r, &[])[&b.id], Standing::Pending(q));
    }

    #[test]
    fn chain_keeps_only_the_last() {
        let (a, b, c) = (claim(1), claim(2), claim(3));
        let r = [
            rel(RelationKind::Supersedes, &b, &a),
            rel(RelationKind::Supersedes, &c, &b),
        ];
        let cs = [a, b, c.clone()];
        assert_eq!(ids(current_claims(&cs, &r, &[])), [c.id]);
    }

    #[test]
    fn redo_holds_regardless_of_order_or_clock() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let x = retract(RetractionTarget::Claim(b.id), 5);
        let mut redo = retract(RetractionTarget::Retraction(x.id), 5);
        let cs = [a, b.clone()];
        assert_eq!(
            ids(current_claims(&cs, &r, &[redo.clone(), x.clone()])),
            [b.id]
        );
        redo.at = x.at - Duration::minutes(3);
        assert_eq!(
            ids(current_claims(&cs, &r, &[x.clone(), redo.clone()])),
            [b.id]
        );
        assert_eq!(ids(current_claims(&cs, &r, &[redo, x])), [b.id]);
    }

    #[test]
    fn undo_redo_undo_again_is_retracted() {
        let (a, b) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &b, &a)];
        let x = retract(RetractionTarget::Claim(b.id), 0);
        let y = retract(RetractionTarget::Retraction(x.id), 1);
        let z = retract(RetractionTarget::Retraction(y.id), 2);
        let cs = [a.clone(), b];
        assert_eq!(ids(current_claims(&cs, &r, &[x, y, z])), [a.id]);
    }

    #[test]
    fn precedence_is_pinned() {
        let (a, b, c) = (claim(1), claim(2), claim(3));
        let r = [
            rel(RelationKind::Concludes, &c, &a),
            rel(RelationKind::Supersedes, &b, &a),
            rel(RelationKind::Supersedes, &b, &c),
        ];
        let x = [retract(RetractionTarget::Claim(c.id), 0)];
        let cs = [a.clone(), b.clone(), c.clone()];
        // c retracted: its relation does not count, a is superseded (not concluded); c: Retracted.
        let st = standing(&cs, &r, &x);
        assert_eq!(st[&a.id], Standing::SupersededBy(b.id));
        assert_eq!(st[&c.id], Standing::Retracted);
        // without retraction: a is superseded even with Concludes listed first.
        assert_eq!(standing(&cs, &r, &[])[&a.id], Standing::SupersededBy(b.id));
    }

    #[test]
    fn an_item_whose_projects_are_all_excluded_is_held_by_the_last_exclusion() {
        let e = |n: i64| EntityId::new(t0() + Duration::minutes(n));
        let (a, b, live, merged) = (e(1), e(2), e(3), e(4));
        let with = |n: i64, entities: Vec<EntityId>| Claim {
            entities,
            ..claim(n)
        };
        let both = with(10, vec![a, merged]);
        let shared = with(11, vec![a, live]);
        let pending = Claim {
            pending_on: Some(QuestionId::new(t0())),
            ..with(12, vec![a])
        };
        let gone = with(13, vec![a]);
        let (ta, tb) = (t0() + Duration::hours(1), t0() + Duration::hours(2));
        let excluded = vec![
            (a, ta, vec![both.clone(), shared, pending, gone.clone()]),
            (b, tb, vec![both.clone()]),
        ];
        // `merged` was merged into `b`; `live` is its own live survivor.
        let survivor = HashMap::from([(a, a), (b, b), (merged, b), (live, live)]);
        let x = Retraction {
            id: RetractionId::new(t0()),
            target: RetractionTarget::Claim(gone.id),
            at: t0(),
            author: Author::User,
        };
        let holds = orphan_holds(&excluded, &survivor, &[&x]);
        assert_eq!(
            holds,
            [Retraction {
                id: RetractionId(both.id.0),
                target: RetractionTarget::Claim(both.id),
                at: tb,
                author: Author::User,
            }],
            "only the item with no live project, held at its last project's exclusion"
        );
        assert!(orphan_holds(&[], &survivor, &[]).is_empty());
    }

    #[test]
    fn current_claims_sorts_by_created_at_stably() {
        let (a, b, c) = (claim(1), claim(2), claim(3));
        let mut b2 = claim(9);
        b2.created_at = b.created_at;
        let cs = [c.clone(), b2.clone(), a.clone(), b.clone()];
        assert_eq!(
            ids(current_claims(&cs, &[], &[])),
            [a.id, b2.id, b.id, c.id]
        );
    }

    #[test]
    fn a_task_completed_by_itself_is_concluded_by_itself_once() {
        let (a, b) = (claim(1), claim(2));
        let by_hand = rel(RelationKind::Concludes, &a, &a);
        let cs = [a.clone(), b.clone()];
        let st = standing(&cs, std::slice::from_ref(&by_hand), &[]);
        assert_eq!(st[&a.id], Standing::ConcludedBy(a.id));
        // Superseded as well: superseding wins, as with any conclusion.
        let r = [by_hand.clone(), rel(RelationKind::Supersedes, &b, &a)];
        assert_eq!(standing(&cs, &r, &[])[&a.id], Standing::SupersededBy(b.id));
        // Retracted: the self-relation does not count and the item is retracted.
        let x = [retract(RetractionTarget::Claim(a.id), 0)];
        assert_eq!(
            standing(&cs, std::slice::from_ref(&by_hand), &x)[&a.id],
            Standing::Retracted
        );
    }

    #[test]
    fn relation_from_unknown_claim_is_inert() {
        let (a, ghost) = (claim(1), claim(2));
        let r = [rel(RelationKind::Supersedes, &ghost, &a)];
        let cs = [a.clone()];
        assert_eq!(standing(&cs, &r, &[])[&a.id], Standing::Current);
    }
}
