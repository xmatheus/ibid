use crate::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use crate::model::{
    AttachmentRef, Author, Claim, ClaimKind, Entity, EntityKind, Message, MessageState, Question,
    Relation, RelationKind, Retraction, RetractionTarget, StructureFailure,
};
use crate::ports::{Store, StoreError, StructureBatch};
use chrono::{DateTime, Utc};
use pollster::block_on;

/// Todo adaptador de `Store` deve passar. Cada caso começa de uma `Store` vazia nova.
/// Falha com pânico.
pub fn store_contract<S: Store>(make: impl Fn() -> S) {
    message_round_trips_with_accents_and_attachment(make());
    state_log_returns_the_latest(make());
    oldest_waiting_follows_sent_order(make());
    commit_batch_is_atomic(make());
    commit_batch_twice_is_conflict(make());
    entity_lookup_ignores_case_and_follows_merges(make());
    claims_of_entity_includes_merged_ones(make());
    claim_with_two_projects_shows_in_both(make());
    search_finds_by_word_and_by_accentless_word(make());
    search_survives_fts_syntax(make());
    purge_removes_message_claims_relations_and_search(make());
    retractions_round_trip(make());
    settings_latest_value_wins(make());
}

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn msg<S: Store>(s: &S, text: &str, sent: &str, attachments: Vec<AttachmentRef>) -> Message {
    Message {
        id: MessageId::new(t(sent)),
        device: s.device(),
        text: text.into(),
        sent_at: t(sent),
        attachments,
    }
}

fn png(sha256: &str) -> AttachmentRef {
    AttachmentRef {
        sha256: sha256.into(),
        mime: "image/png".into(),
    }
}

fn entity(kind: EntityKind, name: &str) -> Entity {
    Entity {
        id: EntityId::new(t("2026-12-18T14:00:00Z")),
        kind,
        name: name.into(),
    }
}

fn claim<S: Store>(s: &S, m: &Message, text: &str, entities: Vec<EntityId>) -> Claim {
    Claim {
        id: ClaimId::new(m.sent_at),
        device: s.device(),
        message: m.id,
        kind: ClaimKind::Decision,
        text: text.into(),
        entities,
        created_at: m.sent_at,
        due: None,
        author: Author::Model {
            provider: "fake".into(),
            model: "fake".into(),
        },
        pending_on: None,
    }
}

fn batch(m: &Message, claims: Vec<Claim>) -> StructureBatch {
    StructureBatch {
        message: m.id,
        claims,
        new_entities: vec![],
        relations: vec![],
        question: None,
    }
}

fn relation(kind: RelationKind, from: ClaimId, to: ClaimId, m: &Message) -> Relation {
    Relation {
        id: RelationId::new(m.sent_at),
        kind,
        from,
        to,
        message: m.id,
        created_at: m.sent_at,
    }
}

fn message_round_trips_with_accents_and_attachment<S: Store>(s: S) {
    block_on(async {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(87, 0);
        let a = png("a1b2c3");
        let m = msg(&s, "ação não é só", "2026-12-18T14:02:00Z", vec![a.clone()]);
        s.add_message(&m, &[(a, bytes)]).await.unwrap();
        assert_eq!(s.message(m.id).await, Ok(m));
        assert_eq!(
            s.message(MessageId::new(t("2026-12-18T15:00:00Z"))).await,
            Err(StoreError::NotFound)
        );
    })
}

fn state_log_returns_the_latest<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let steps = [
            (MessageState::Waiting, "2026-12-18T14:02:00Z"),
            (
                MessageState::Unstructured(StructureFailure::Timeout),
                "2026-12-18T14:03:00Z",
            ),
            (MessageState::Structured, "2026-12-18T14:04:00Z"),
        ];
        for (state, at) in steps {
            s.set_message_state(m.id, state, t(at)).await.unwrap();
            assert_eq!(s.message_state(m.id).await, Ok(state));
        }
    })
}

fn oldest_waiting_follows_sent_order<S: Store>(s: S) {
    block_on(async {
        assert_eq!(s.oldest_waiting().await, Ok(None));
        let late = msg(&s, "terceira", "2026-12-18T14:05:00Z", vec![]);
        let early = msg(&s, "primeira", "2026-12-18T14:01:00Z", vec![]);
        let mid = msg(&s, "segunda", "2026-12-18T14:03:00Z", vec![]);
        for m in [&late, &early, &mid] {
            s.add_message(m, &[]).await.unwrap();
            s.set_message_state(m.id, MessageState::Waiting, m.sent_at)
                .await
                .unwrap();
        }
        for m in [&early, &mid, &late] {
            assert_eq!(s.oldest_waiting().await, Ok(Some(m.clone())));
            s.set_message_state(m.id, MessageState::Structured, t("2026-12-18T15:00:00Z"))
                .await
                .unwrap();
        }
        assert_eq!(s.oldest_waiting().await, Ok(None));
    })
}

fn commit_batch_is_atomic<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração do banco", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let topic = entity(EntityKind::Topic, "banco");
        let c = claim(&s, &m, "migração do banco", vec![topic.id]);
        let ghost = ClaimId::new(t("2026-12-18T13:00:00Z"));
        let mut b = batch(&m, vec![c.clone()]);
        b.new_entities = vec![topic.clone()];
        b.relations = vec![relation(RelationKind::Relates, c.id, ghost, &m)];
        assert!(s.commit_batch(&b).await.is_err());
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));

        let other = msg(&s, "outra", "2026-12-18T14:03:00Z", vec![]);
        assert!(s.commit_batch(&batch(&other, vec![])).await.is_err());

        b.relations.clear();
        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![c]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![topic]));
    })
}

fn commit_batch_twice_is_conflict<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let q = Question {
            id: QuestionId::new(m.sent_at),
            message: m.id,
            text: "qual projeto?".into(),
            options: vec!["notas".into(), "ibid".into()],
        };
        let mut b = batch(&m, vec![claim(&s, &m, "ação", vec![])]);
        b.question = Some(q.clone());
        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.question(q.id).await, Ok(q));

        let again = batch(&m, vec![claim(&s, &m, "não é só", vec![])]);
        assert_eq!(s.commit_batch(&again).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 1);
    })
}

fn entity_lookup_ignores_case_and_follows_merges<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let nota = entity(EntityKind::Project, "Nota");
        s.add_entity(&notas).await.unwrap();
        s.add_entity(&nota).await.unwrap();
        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:05:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "NOTA").await,
            Ok(Some(notas.clone()))
        );
        assert_eq!(s.entity_by_name(EntityKind::Topic, "nota").await, Ok(None));
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "inexistente").await,
            Ok(None)
        );

        // Fusão transitiva e ciclo: resolve sem laço infinito.
        let ibid = entity(EntityKind::Project, "ibid");
        s.add_entity(&ibid).await.unwrap();
        s.merge_entities(notas.id, ibid.id, t("2026-12-18T14:06:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "nota").await,
            Ok(Some(ibid.clone()))
        );
        s.merge_entities(ibid.id, nota.id, t("2026-12-18T14:07:00Z"))
            .await
            .unwrap();
        assert!(matches!(
            s.entity_by_name(EntityKind::Project, "nota").await,
            Ok(Some(_))
        ));
    })
}

fn claims_of_entity_includes_merged_ones<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let nota = entity(EntityKind::Project, "Nota");
        s.add_entity(&notas).await.unwrap();
        s.add_entity(&nota).await.unwrap();
        let m1 = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        let c1 = claim(&s, &m1, "ação", vec![nota.id]);
        let c2 = claim(&s, &m2, "não é só", vec![notas.id]);
        for (m, c) in [(&m1, &c1), (&m2, &c2)] {
            s.add_message(m, &[]).await.unwrap();
            s.commit_batch(&batch(m, vec![c.clone()])).await.unwrap();
        }
        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:05:00Z"))
            .await
            .unwrap();
        for e in [notas.id, nota.id] {
            let mut ids: Vec<ClaimId> = s
                .claims_of_entity(e)
                .await
                .unwrap()
                .iter()
                .map(|c| c.id)
                .collect();
            ids.sort();
            assert_eq!(ids, vec![c1.id, c2.id]);
        }
        assert_eq!(
            s.entities(EntityKind::Project).await,
            Ok(vec![notas.clone()])
        );
    })
}

fn claim_with_two_projects_shows_in_both<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let ibid = entity(EntityKind::Project, "ibid");
        s.add_entity(&notas).await.unwrap();
        s.add_entity(&ibid).await.unwrap();
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "ação", vec![notas.id, ibid.id]);
        s.commit_batch(&batch(&m, vec![c.clone()])).await.unwrap();
        assert_eq!(s.claims_of_entity(notas.id).await, Ok(vec![c.clone()]));
        assert_eq!(s.claims_of_entity(ibid.id).await, Ok(vec![c]));
    })
}

fn search_finds_by_word_and_by_accentless_word<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "Decidimos a migração do banco", vec![]);
        s.commit_batch(&batch(&m, vec![c.clone()])).await.unwrap();
        for q in ["migração", "migracao", "MIGRAÇÃO"] {
            assert_eq!(s.search_text(q, 10).await, Ok(vec![c.clone()]), "{q}");
        }
        assert_eq!(s.search_text("inexistente", 10).await, Ok(vec![]));
        assert_eq!(s.search_text("migração", 0).await, Ok(vec![]));
    })
}

fn search_survives_fts_syntax<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "c++ e #notas", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "c++ \"aspas\" e #notas", vec![]);
        s.commit_batch(&batch(&m, vec![c])).await.unwrap();
        for q in [
            "\"", "#notas", "c++", "*", "   ", "", "NEAR(", "a AND", "-", "ação:",
        ] {
            assert!(s.search_text(q, 10).await.is_ok(), "{q:?}");
        }
        assert_eq!(s.search_text("   ", 10).await, Ok(vec![]));
    })
}

fn purge_removes_message_claims_relations_and_search<S: Store>(s: S) {
    block_on(async {
        let (shared, own) = (png("compartilhado"), png("so-da-primeira"));
        let m1 = msg(
            &s,
            "ação",
            "2026-12-18T14:02:00Z",
            vec![shared.clone(), own.clone()],
        );
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![shared.clone()]);
        s.add_message(&m1, &[(shared.clone(), vec![1]), (own.clone(), vec![2])])
            .await
            .unwrap();
        s.add_message(&m2, &[(shared, vec![1])]).await.unwrap();
        s.set_message_state(m1.id, MessageState::Waiting, m1.sent_at)
            .await
            .unwrap();
        s.set_message_state(m2.id, MessageState::Structured, m2.sent_at)
            .await
            .unwrap();

        let c1 = claim(&s, &m1, "migração do banco", vec![]);
        let q = Question {
            id: QuestionId::new(m1.sent_at),
            message: m1.id,
            text: "qual projeto?".into(),
            options: vec![],
        };
        let mut b1 = batch(&m1, vec![c1.clone()]);
        b1.question = Some(q.clone());
        s.commit_batch(&b1).await.unwrap();

        let c2 = claim(&s, &m2, "não é só migração", vec![]);
        let mut b2 = batch(&m2, vec![c2.clone()]);
        let r = relation(RelationKind::Supersedes, c2.id, c1.id, &m2);
        b2.relations = vec![r.clone()];
        s.commit_batch(&b2).await.unwrap();
        let keep = Retraction {
            id: RetractionId::new(t("2026-12-18T14:04:00Z")),
            target: RetractionTarget::Claim(c2.id),
            at: t("2026-12-18T14:04:00Z"),
        };
        for target in [
            RetractionTarget::Claim(c1.id),
            RetractionTarget::Relation(r.id),
        ] {
            s.add_retraction(&Retraction {
                id: RetractionId::new(t("2026-12-18T14:04:00Z")),
                target,
                at: t("2026-12-18T14:04:00Z"),
            })
            .await
            .unwrap();
        }
        s.add_retraction(&keep).await.unwrap();

        let orphans = s
            .purge_message(m1.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(orphans, vec![own.sha256]);
        assert_eq!(s.message(m1.id).await, Err(StoreError::NotFound));
        assert_eq!(s.message_state(m1.id).await, Err(StoreError::NotFound));
        assert_eq!(s.oldest_waiting().await, Ok(None));
        assert_eq!(s.claims_of_message(m1.id).await, Ok(vec![]));
        assert_eq!(s.relations_touching(&[c1.id, c2.id]).await, Ok(vec![]));
        assert_eq!(s.retractions().await, Ok(vec![keep]));
        assert_eq!(s.question(q.id).await, Err(StoreError::NotFound));
        assert_eq!(s.search_text("migração", 10).await, Ok(vec![c2.clone()]));
        assert_eq!(s.message(m2.id).await, Ok(m2));
        assert_eq!(s.claims_of_message(c2.message).await, Ok(vec![c2]));
    })
}

fn retractions_round_trip<S: Store>(s: S) {
    block_on(async {
        assert_eq!(s.retractions().await, Ok(vec![]));
        let first = Retraction {
            id: RetractionId::new(t("2026-12-18T14:02:00Z")),
            target: RetractionTarget::Claim(ClaimId::new(t("2026-12-18T14:01:00Z"))),
            at: t("2026-12-18T14:02:00Z"),
        };
        let undo = Retraction {
            id: RetractionId::new(t("2026-12-18T14:03:00Z")),
            target: RetractionTarget::Retraction(first.id),
            at: t("2026-12-18T14:03:00Z"),
        };
        s.add_retraction(&first).await.unwrap();
        s.add_retraction(&undo).await.unwrap();
        let mut got = s.retractions().await.unwrap();
        got.sort_by_key(|r| r.at);
        assert_eq!(got, vec![first, undo]);
    })
}

fn settings_latest_value_wins<S: Store>(s: S) {
    block_on(async {
        assert_eq!(s.setting("provider").await, Ok(None));
        s.set_setting("provider", "claude", t("2026-12-18T14:02:00Z"))
            .await
            .unwrap();
        s.set_setting("provider", "codex", t("2026-12-18T14:03:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting("provider").await, Ok(Some("codex".into())));

        let key = format!(
            "project_prompt:{}",
            EntityId::new(t("2026-12-18T14:00:00Z")).0
        );
        s.set_setting(&key, "fale de migração", t("2026-12-18T14:04:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting(&key).await, Ok(Some("fale de migração".into())));
        assert_eq!(s.setting("model").await, Ok(None));
    })
}
