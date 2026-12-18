//! Escolha pura das afirmações antigas oferecidas ao modelo como candidatas.

use crate::ids::MessageId;
use crate::model::Claim;
use chrono::{DateTime, Utc};
use std::collections::{HashMap, HashSet};

pub const CANDIDATE_CAP: usize = 40;

/// by_entity primeiro, depois by_text, sem repetir; só itens de mensagens anteriores a `before`; no máximo `cap`.
pub fn pick_candidates(
    by_entity: Vec<Claim>,
    by_text: Vec<Claim>,
    sent_at_of: &HashMap<MessageId, DateTime<Utc>>,
    before: DateTime<Utc>,
    cap: usize,
) -> Vec<Claim> {
    let mut seen = HashSet::new();
    by_entity
        .into_iter()
        .chain(by_text)
        .filter(|c| sent_at_of.get(&c.message).is_some_and(|at| *at < before))
        .filter(|c| seen.insert(c.id))
        .take(cap)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ClaimId, DeviceId};
    use crate::model::{Author, ClaimKind};

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn claim(message: MessageId, text: &str) -> Claim {
        let at = t("2026-12-01T10:00:00Z");
        Claim {
            id: ClaimId::new(at),
            device: DeviceId::new(at),
            message,
            kind: ClaimKind::Fact,
            text: text.into(),
            entities: vec![],
            created_at: at,
            due: None,
            author: Author::User,
            pending_on: None,
        }
    }

    fn old_message(sent: &mut HashMap<MessageId, DateTime<Utc>>) -> MessageId {
        let m = MessageId::new(t("2026-12-01T10:00:00Z"));
        sent.insert(m, t("2026-12-01T10:00:00Z"));
        m
    }

    #[test]
    fn entity_matches_come_before_text_matches_without_duplicates() {
        let mut sent = HashMap::new();
        let m = old_message(&mut sent);
        let (a, b, c) = (
            claim(m, "ação a"),
            claim(m, "não b"),
            claim(m, "migração c"),
        );
        let got = pick_candidates(
            vec![a.clone(), b.clone()],
            vec![c.clone(), a.clone()],
            &sent,
            t("2026-12-18T10:00:00Z"),
            CANDIDATE_CAP,
        );
        let ids: Vec<_> = got.iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![a.id, b.id, c.id]);
    }

    #[test]
    fn never_offers_claims_from_newer_messages() {
        let mut sent = HashMap::new();
        let old = old_message(&mut sent);
        let newer = MessageId::new(t("2026-12-19T10:00:00Z"));
        sent.insert(newer, t("2026-12-19T10:00:00Z"));
        let unknown = MessageId::new(t("2026-12-02T10:00:00Z"));
        let keep = claim(old, "antiga");
        let got = pick_candidates(
            vec![
                claim(newer, "nova"),
                keep.clone(),
                claim(unknown, "sem data"),
            ],
            vec![],
            &sent,
            t("2026-12-18T10:00:00Z"),
            CANDIDATE_CAP,
        );
        assert_eq!(got, vec![keep]);
    }

    #[test]
    fn claim_sent_exactly_at_before_is_excluded() {
        let mut sent = HashMap::new();
        let m = old_message(&mut sent);
        let got = pick_candidates(
            vec![claim(m, "x")],
            vec![],
            &sent,
            t("2026-12-01T10:00:00Z"),
            5,
        );
        assert!(got.is_empty());
    }

    #[test]
    fn respects_the_cap() {
        let mut sent = HashMap::new();
        let m = old_message(&mut sent);
        let many: Vec<_> = (0..60).map(|i| claim(m, &format!("item {i}"))).collect();
        let got = pick_candidates(
            many.clone(),
            vec![],
            &sent,
            t("2026-12-18T10:00:00Z"),
            CANDIDATE_CAP,
        );
        assert_eq!(got.len(), 40);
        assert_eq!(got[0].id, many[0].id);
    }
}
