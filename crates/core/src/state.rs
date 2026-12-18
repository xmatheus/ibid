use crate::ids::{ClaimId, QuestionId, RetractionId};
use crate::model::{Claim, Relation, RelationKind, Retraction, RetractionTarget};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Current,
    SupersededBy(ClaimId),
    ConcludedBy(ClaimId),
    Retracted,
    Pending(QuestionId),
}

/// Estado de cada item. Precedência: Retracted > Pending > SupersededBy > ConcludedBy > Current.
pub fn standing(
    claims: &[Claim],
    relations: &[Relation],
    retractions: &[Retraction],
) -> HashMap<ClaimId, Standing> {
    // Uma retratação só pode mirar outra anterior: decidir da mais nova para a mais antiga.
    let mut order: Vec<&Retraction> = retractions.iter().collect();
    order.sort_by_key(|r| r.at);
    let mut active: Vec<&Retraction> = Vec::new();
    let mut undone: HashSet<RetractionId> = HashSet::new();
    for r in order.into_iter().rev() {
        if undone.contains(&r.id) {
            continue;
        }
        if let RetractionTarget::Retraction(t) = r.target {
            undone.insert(t);
        }
        active.push(r);
    }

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
            let s = if retracted_claims.contains(&c.id) {
                Standing::Retracted
            } else if let Some(q) = c.pending_on {
                Standing::Pending(q)
            } else {
                Standing::Current
            };
            (c.id, s)
        })
        .collect();

    let inert = |id: &ClaimId| {
        matches!(
            out.get(id),
            Some(Standing::Retracted | Standing::Pending(_))
        )
    };
    let live: Vec<&Relation> = relations
        .iter()
        .filter(|r| !retracted_relations.contains(&r.id) && !inert(&r.from))
        .collect();
    // Supersedes antes de Concludes: o primeiro que casa vence.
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

/// Itens vigentes, por `created_at` (ordenação estável: empate mantém a ordem de entrada).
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, MessageId, RelationId};
    use crate::model::{Author, ClaimKind};
    use chrono::{DateTime, Duration, Utc};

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
}
