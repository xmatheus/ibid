use crate::history::DayCount;
use crate::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use crate::model::{
    AttachmentRef, Author, Claim, ClaimKind, Entity, EntityKind, ItemOutline, Message,
    MessageState, Question, Relation, RelationKind, Retraction, RetractionTarget, StructureFailure,
};
use crate::ports::{
    AskedQuestion, Resolution, SearchMode, Since, Store, StoreError, StructureBatch,
};
use chrono::{DateTime, Utc};
use pollster::block_on;

mod colors;
mod projects;

/// Every `Store` adapter must pass. Each case starts from a new empty `Store`. Fails by panicking.
pub fn store_contract<S: Store>(make: impl Fn() -> S) {
    message_round_trips_with_accents_and_attachment(make());
    state_log_returns_the_latest(make());
    oldest_waiting_follows_sent_order(make());
    messages_lists_the_most_recent_oldest_first(make());
    messages_before_pages_backwards(make());
    messages_from_pages_forwards(make());
    notes_per_day_counts_each_day_in_the_time_zone(make());
    commit_batch_is_atomic(make());
    commit_batch_twice_is_conflict(make());
    commit_batch_can_replace_pending_claims(make());
    entity_lookup_ignores_case_and_follows_merges(make());
    the_inbox_is_never_merged(make());
    claims_of_entity_includes_merged_ones(make());
    claim_with_two_projects_shows_in_both(make());
    claims_of_entity_before_pages_from_the_newest_message(make());
    outline_of_entity_is_every_item_without_its_text_and_the_relations_touching_them(make());
    retractions_touching_follows_retractions_of_retractions(make());
    search_finds_by_word_and_by_accentless_word(make());
    search_survives_fts_syntax(make());
    search_returns_the_newest_first_and_all_needs_every_word(make());
    purge_removes_message_claims_relations_and_search(make());
    questions_stay_open_until_resolved(make());
    retractions_round_trip(make());
    settings_latest_value_wins(make());
    entity_and_claim_are_found_by_id(make());
    add_entity_rejects_a_reused_id(make());
    supersede_claim_is_atomic(make());
    conclude_claim_relates_an_item_to_itself(make());
    resolve_question_uses_the_given_next_state(make());
    resolve_question_validates_before_writing(make());
    follow_up_may_retract_a_relation_of_its_own_batch(make());
    follow_up_without_pending_items_may_have_no_claims(make());
    add_message_needs_the_bytes_of_a_new_attachment(make());
    commit_batch_rejects_ids_repeated_in_the_batch(make());
    purge_removes_people_and_topics_only_that_message_produced(make());
    purge_removes_issues_and_prs_only_that_message_cited(make());
    purge_re_points_merges_through_a_deleted_person(make());
    purge_promotes_the_oldest_source_of_a_deleted_root(make());
    commit_batch_rejects_a_new_entity_no_claim_cites(make());
    deleted_lists_a_moved_and_deleted_item_once(make());
    colors::run(&make);
    projects::run(&make);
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
        retractions: vec![],
        answers: None,
        next: MessageState::Structured,
        at: m.sent_at,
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

fn question(m: &Message, text: &str) -> Question {
    Question {
        id: QuestionId::new(m.sent_at),
        message: m.id,
        text: text.into(),
        options: vec!["notas".into(), "ibid".into()],
    }
}

fn retraction(target: RetractionTarget) -> Retraction {
    Retraction {
        id: RetractionId::new(t("2026-12-18T14:04:00Z")),
        target,
        at: t("2026-12-18T14:04:00Z"),
        author: Author::User,
    }
}

fn message_round_trips_with_accents_and_attachment<S: Store>(s: S) {
    block_on(async {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(87, 7);
        let a = png("a1b2c3");
        let m = msg(&s, "ação não é só", "2026-12-18T14:02:00Z", vec![a.clone()]);
        s.add_message(&m, &[(a.clone(), bytes.clone())])
            .await
            .unwrap();
        assert_eq!(s.message(m.id).await, Ok(m.clone()));
        assert_eq!(s.attachment(&a.sha256).await, Ok(bytes));
        assert_eq!(
            s.attachment("desconhecido").await,
            Err(StoreError::NotFound)
        );
        assert_eq!(s.add_message(&m, &[]).await, Err(StoreError::Conflict));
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
        // With no state record, the message is waiting.
        assert_eq!(s.message_state(m.id).await, Ok(MessageState::Waiting));
        assert_eq!(s.oldest_waiting().await, Ok(Some(m.clone())));
        let steps = [
            (MessageState::Waiting, "2026-12-18T14:02:00Z"),
            (
                MessageState::Unstructured(StructureFailure::Timeout),
                "2026-12-18T14:03:00Z",
            ),
            (
                MessageState::Unstructured(StructureFailure::ProviderLoggedOut),
                "2026-12-18T14:03:10Z",
            ),
            (
                MessageState::Unstructured(StructureFailure::ProviderOffline),
                "2026-12-18T14:03:20Z",
            ),
            (
                MessageState::Unstructured(StructureFailure::Cancelled),
                "2026-12-18T14:03:30Z",
            ),
            (MessageState::Structured, "2026-12-18T14:04:00Z"),
        ];
        for (state, at) in steps {
            s.set_message_state(m.id, state, t(at)).await.unwrap();
            assert_eq!(s.message_state(m.id).await, Ok(state));
        }
        // Storage order wins, not `at`: on a device, the last one stored is the truth.
        s.set_message_state(m.id, MessageState::Waiting, t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        assert_eq!(s.message_state(m.id).await, Ok(MessageState::Waiting));
        assert_eq!(s.oldest_waiting().await, Ok(Some(m.clone())));
        // Tie on the instant: the last one stored wins.
        let invalid = MessageState::Unstructured(StructureFailure::InvalidResponse);
        s.set_message_state(m.id, invalid, t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        assert_eq!(s.message_state(m.id).await, Ok(invalid));
        assert_eq!(s.oldest_waiting().await, Ok(None));

        let unknown = MessageId::new(t("2026-12-18T15:00:00Z"));
        assert_eq!(
            s.set_message_state(unknown, MessageState::Waiting, t("2026-12-18T15:00:00Z"))
                .await,
            Err(StoreError::NotFound)
        );
        assert_eq!(s.message_state(unknown).await, Err(StoreError::NotFound));
    })
}

fn oldest_waiting_follows_sent_order<S: Store>(s: S) {
    block_on(async {
        assert_eq!(s.oldest_waiting().await, Ok(None));
        // Ids out of send order: the order comes from sent_at, not from the id.
        let mut late = msg(&s, "terceira", "2026-12-18T14:05:00Z", vec![]);
        late.id = MessageId::new(t("2026-12-18T14:00:00Z"));
        let mut early = msg(&s, "primeira", "2026-12-18T14:01:00Z", vec![]);
        early.id = MessageId::new(t("2026-12-18T14:10:00Z"));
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

fn messages_lists_the_most_recent_oldest_first<S: Store>(s: S) {
    block_on(async {
        assert_eq!(s.messages(usize::MAX).await, Ok(vec![]));
        // Ids out of send order: the order comes from sent_at.
        let mut c = msg(&s, "terceira ação", "2026-12-18T14:05:00Z", vec![]);
        c.id = MessageId::new(t("2026-12-18T14:00:00Z"));
        let mut a = msg(&s, "primeira", "2026-12-18T14:01:00Z", vec![png("aa")]);
        a.id = MessageId::new(t("2026-12-18T14:10:00Z"));
        let b = msg(&s, "segunda", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&c, &[]).await.unwrap();
        s.add_message(&a, &[(png("aa"), vec![1, 2])]).await.unwrap();
        s.add_message(&b, &[]).await.unwrap();
        assert_eq!(
            s.messages(usize::MAX).await,
            Ok(vec![a.clone(), b.clone(), c.clone()])
        );
        assert_eq!(s.messages(2).await, Ok(vec![b.clone(), c.clone()]));
        assert_eq!(s.messages(0).await, Ok(vec![]));
        s.purge_message(b.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(s.messages(usize::MAX).await, Ok(vec![a.clone(), c.clone()]));
        // Same sent_at: storage order wins, even with the second one's id smaller.
        let d = msg(&s, "empate um", "2026-12-18T16:00:00Z", vec![]);
        let mut e = msg(&s, "empate dois", "2026-12-18T16:00:00Z", vec![]);
        e.id = MessageId::new(t("2026-12-18T13:00:00Z"));
        s.add_message(&d, &[]).await.unwrap();
        s.add_message(&e, &[]).await.unwrap();
        assert_eq!(s.messages(usize::MAX).await, Ok(vec![a, c, d, e.clone()]));
        assert_eq!(s.messages(1).await, Ok(vec![e]));
    })
}

fn messages_before_pages_backwards<S: Store>(s: S) {
    block_on(async {
        let m: Vec<Message> = (1..=5)
            .map(|i| {
                msg(
                    &s,
                    &format!("nota {i}"),
                    &format!("2026-12-18T14:0{i}:00Z"),
                    vec![],
                )
            })
            .collect();
        for x in &m {
            s.add_message(x, &[]).await.unwrap();
        }
        assert_eq!(s.messages_before(None, 2).await, Ok(m[3..].to_vec()));
        assert_eq!(
            s.messages_before(Some(m[3].id), 2).await,
            Ok(m[1..3].to_vec())
        );
        assert_eq!(s.messages_before(Some(m[0].id), 2).await, Ok(vec![]));
        assert_eq!(s.messages_before(None, 0).await, Ok(vec![]));
        assert_eq!(s.messages_before(Some(m[3].id), 0).await, Ok(vec![]));
        let unknown = MessageId::new(t("2026-12-18T10:00:00Z"));
        assert_eq!(
            s.messages_before(Some(unknown), 2).await,
            Err(StoreError::NotFound)
        );
        // Same sent_at: storage order wins.
        let d = msg(&s, "empate um", "2026-12-18T16:00:00Z", vec![]);
        let mut e = msg(&s, "empate dois", "2026-12-18T16:00:00Z", vec![]);
        e.id = MessageId::new(t("2026-12-18T13:00:00Z"));
        s.add_message(&d, &[]).await.unwrap();
        s.add_message(&e, &[]).await.unwrap();
        assert_eq!(
            s.messages_before(Some(e.id), 2).await,
            Ok(vec![m[4].clone(), d.clone()])
        );
        assert_eq!(
            s.messages_before(Some(d.id), 1).await,
            Ok(vec![m[4].clone()])
        );
    })
}

fn messages_from_pages_forwards<S: Store>(s: S) {
    block_on(async {
        let m: Vec<Message> = (1..=5)
            .map(|i| {
                msg(
                    &s,
                    &format!("nota {i}"),
                    &format!("2026-12-18T14:0{i}:00Z"),
                    vec![],
                )
            })
            .collect();
        for x in &m {
            s.add_message(x, &[]).await.unwrap();
        }
        let at = |x: &str| Since::At(t(x));
        // From an instant: the messages sent then or later, oldest first.
        assert_eq!(
            s.messages_from(at("2026-12-18T14:02:00Z"), 2).await,
            Ok(m[1..3].to_vec())
        );
        assert_eq!(
            s.messages_from(at("2026-12-18T14:02:30Z"), 9).await,
            Ok(m[2..].to_vec())
        );
        assert_eq!(
            s.messages_from(at("2026-12-18T10:00:00Z"), 1).await,
            Ok(m[..1].to_vec())
        );
        assert_eq!(
            s.messages_from(at("2026-12-19T00:00:00Z"), 9).await,
            Ok(vec![])
        );
        // After a message: the newer page below it.
        assert_eq!(
            s.messages_from(Since::After(m[1].id), 2).await,
            Ok(m[2..4].to_vec())
        );
        assert_eq!(s.messages_from(Since::After(m[4].id), 2).await, Ok(vec![]));
        assert_eq!(s.messages_from(Since::After(m[0].id), 0).await, Ok(vec![]));
        let unknown = MessageId::new(t("2026-12-18T10:00:00Z"));
        assert_eq!(
            s.messages_from(Since::After(unknown), 2).await,
            Err(StoreError::NotFound)
        );
        // Same sent_at: storage order wins, as in `messages_before`.
        let d = msg(&s, "empate um", "2026-12-18T16:00:00Z", vec![]);
        let mut e = msg(&s, "empate dois", "2026-12-18T16:00:00Z", vec![]);
        e.id = MessageId::new(t("2026-12-18T13:00:00Z"));
        s.add_message(&d, &[]).await.unwrap();
        s.add_message(&e, &[]).await.unwrap();
        assert_eq!(
            s.messages_from(Since::After(m[4].id), 1).await,
            Ok(vec![d.clone()])
        );
        assert_eq!(
            s.messages_from(Since::After(d.id), 5).await,
            Ok(vec![e.clone()])
        );
        assert_eq!(
            s.messages_from(at("2026-12-18T16:00:00Z"), 5).await,
            Ok(vec![d, e])
        );
    })
}

fn notes_per_day_counts_each_day_in_the_time_zone<S: Store>(s: S) {
    block_on(async {
        let brt = chrono::FixedOffset::west_opt(3 * 3600).unwrap();
        assert_eq!(s.notes_per_day(brt).await, Ok(vec![]));
        for (i, sent) in [
            "2026-12-18T02:00:00Z",
            "2026-12-18T02:59:59.999Z",
            "2026-12-18T03:00:00Z",
            "2026-12-18T15:00:00Z",
            "2026-12-20T09:30:00Z",
        ]
        .iter()
        .enumerate()
        {
            let m = msg(&s, &format!("ação {i}"), sent, vec![]);
            s.add_message(&m, &[]).await.unwrap();
        }
        let day = |x: &str, notes| DayCount {
            day: chrono::NaiveDate::parse_from_str(x, "%Y-%m-%d").unwrap(),
            notes,
        };
        // In São Paulo the first two are still the 17th.
        assert_eq!(
            s.notes_per_day(brt).await,
            Ok(vec![
                day("2026-12-17", 2),
                day("2026-12-18", 2),
                day("2026-12-20", 1)
            ])
        );
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        assert_eq!(
            s.notes_per_day(utc).await,
            Ok(vec![day("2026-12-18", 4), day("2026-12-20", 1)])
        );
        // Tokyo: +9 h moves the last one past midnight.
        let jst = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        assert_eq!(
            s.notes_per_day(jst).await,
            Ok(vec![
                day("2026-12-18", 3),
                day("2026-12-19", 1),
                day("2026-12-20", 1)
            ])
        );
    })
}

fn commit_batch_is_atomic<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração do banco", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let notas = entity(EntityKind::Project, "notas");
        s.add_entity(&notas).await.unwrap();
        let topic = entity(EntityKind::Topic, "banco");
        let c = claim(&s, &m, "migração do banco", vec![topic.id, notas.id]);
        let mut b = batch(&m, vec![c.clone()]);
        b.new_entities = vec![topic.clone()];
        b.question = Some(question(&m, "qual banco?"));
        b.next = MessageState::AwaitingAnswer;
        let before = MessageState::Unstructured(StructureFailure::Timeout);
        s.set_message_state(m.id, before, t("2026-12-18T14:02:30Z"))
            .await
            .unwrap();
        let nothing_written = || async {
            assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
            assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
            assert_eq!(s.open_questions().await, Ok(vec![]));
            assert_eq!(s.message_state(m.id).await, Ok(before));
        };

        // Relation to a nonexistent item.
        let mut bad = b.clone();
        let ghost = ClaimId::new(t("2026-12-18T13:00:00Z"));
        bad.relations = vec![relation(RelationKind::Relates, c.id, ghost, &m)];
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        nothing_written().await;

        // An ordinary batch (without `answers`) brings no retractions, not even of an item of the
        // batch itself.
        let mut bad = b.clone();
        bad.retractions = vec![retraction(RetractionTarget::Claim(c.id))];
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        nothing_written().await;
        assert_eq!(s.retractions().await, Ok(vec![]));

        // Item tagged with a nonexistent entity.
        let mut bad = b.clone();
        bad.claims[0]
            .entities
            .push(EntityId::new(t("2026-12-18T13:00:00Z")));
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        nothing_written().await;

        // Item of another message.
        let other = msg(&s, "outra", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&other, &[]).await.unwrap();
        let mut bad = b.clone();
        bad.claims.push(claim(&s, &other, "outra", vec![]));
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        nothing_written().await;

        // "New" entity that already exists, by id or by kind and name.
        for dup in [notas.clone(), entity(EntityKind::Project, "NOTAS")] {
            let mut bad = b.clone();
            bad.new_entities.push(dup);
            assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
            nothing_written().await;
        }

        // Nonexistent message.
        let ghost_msg = msg(&s, "fantasma", "2026-12-18T14:04:00Z", vec![]);
        assert_eq!(
            s.commit_batch(&batch(&ghost_msg, vec![])).await,
            Err(StoreError::NotFound)
        );

        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![c]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![topic]));
        // The state comes in the same batch.
        assert_eq!(
            s.message_state(m.id).await,
            Ok(MessageState::AwaitingAnswer)
        );
        // A batch refused after an accepted one does not touch the state either.
        let mut again = batch(&m, vec![]);
        again.next = MessageState::Waiting;
        assert_eq!(s.commit_batch(&again).await, Err(StoreError::Conflict));
        assert_eq!(
            s.message_state(m.id).await,
            Ok(MessageState::AwaitingAnswer)
        );
    })
}

fn commit_batch_twice_is_conflict<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let q = question(&m, "qual projeto?");
        let mut b = batch(&m, vec![claim(&s, &m, "ação", vec![])]);
        b.question = Some(q.clone());
        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.question(q.id).await, Ok(q.clone()));

        let again = batch(&m, vec![claim(&s, &m, "não é só", vec![])]);
        assert_eq!(s.commit_batch(&again).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 1);

        // Bringing retractions does not open the door: only the batch that completes an answered
        // question.
        let mut with_retraction = again.clone();
        with_retraction.retractions = vec![retraction(RetractionTarget::Claim(b.claims[0].id))];
        assert_eq!(
            s.commit_batch(&with_retraction).await,
            Err(StoreError::Conflict)
        );
        // A question still open cannot be completed.
        let mut early = with_retraction.clone();
        early.answers = Some(q.id);
        assert_eq!(s.commit_batch(&early).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 1);
        assert_eq!(s.retractions().await, Ok(vec![]));

        // A message that only produced a question has also been structured.
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&m2, &[]).await.unwrap();
        let mut only_question = batch(&m2, vec![]);
        only_question.question = Some(question(&m2, "de qual projeto?"));
        s.commit_batch(&only_question).await.unwrap();
        let again = batch(&m2, vec![claim(&s, &m2, "não é só", vec![])]);
        assert_eq!(s.commit_batch(&again).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m2.id).await, Ok(vec![]));
    })
}

fn commit_batch_can_replace_pending_claims<S: Store>(s: S) {
    block_on(async {
        let m = msg(
            &s,
            "remarcar a apresentação",
            "2026-12-18T14:02:00Z",
            vec![],
        );
        s.add_message(&m, &[]).await.unwrap();
        let q = question(&m, "qual apresentação?");
        let fact = claim(&s, &m, "a reunião mudou", vec![]);
        let mut pending = claim(&s, &m, "remarcar a apresentação", vec![]);
        pending.id = ClaimId::new(t("2026-12-18T14:02:01Z"));
        pending.pending_on = Some(q.id);
        let mut first = batch(&m, vec![fact.clone(), pending.clone()]);
        first.question = Some(q.clone());
        s.commit_batch(&first).await.unwrap();
        assert_eq!(
            s.questions_of_message(m.id).await,
            Ok(vec![AskedQuestion {
                question: q.clone(),
                resolution: None
            }])
        );
        // Already stored: serves to test a repeated id.
        let earlier = retraction(RetractionTarget::Claim(fact.id));
        s.add_retractions(std::slice::from_ref(&earlier))
            .await
            .unwrap();

        let model = Author::Model {
            provider: "fake".into(),
            model: "fake".into(),
        };
        let at5 = t("2026-12-18T14:05:00Z");
        let mut done = claim(&s, &m, "remarcar a apresentação da migração", vec![]);
        done.id = ClaimId::new(at5);
        done.created_at = at5;
        let mut draft = claim(&s, &m, "rascunho descartado", vec![]);
        draft.id = ClaimId::new(at5);
        let q2 = Question {
            id: QuestionId::new(at5),
            ..question(&m, "em que dia?")
        };
        let mut follow = batch(&m, vec![done.clone(), draft.clone()]);
        follow.question = Some(q2.clone());
        follow.retractions = vec![
            Retraction {
                author: model.clone(),
                ..retraction(RetractionTarget::Claim(pending.id))
            },
            // Target created in the same batch counts.
            Retraction {
                author: model.clone(),
                ..retraction(RetractionTarget::Claim(draft.id))
            },
        ];
        follow.answers = Some(q.id);
        follow.next = MessageState::AwaitingAnswer;
        let untouched = || async {
            assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 2);
            assert_eq!(s.retractions().await, Ok(vec![earlier.clone()]));
            assert_eq!(s.questions_of_message(m.id).await.unwrap().len(), 1);
            assert_ne!(
                s.message_state(m.id).await,
                Ok(MessageState::AwaitingAnswer)
            );
        };

        // Nonexistent question.
        let mut bad = follow.clone();
        bad.answers = Some(QuestionId::new(t("2026-12-18T13:00:00Z")));
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        untouched().await;

        // Question of another message, even if answered.
        let other = msg(&s, "outra ação", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&other, &[]).await.unwrap();
        let other_q = question(&other, "de quem?");
        let mut ob = batch(&other, vec![]);
        ob.question = Some(other_q.clone());
        s.commit_batch(&ob).await.unwrap();
        let at = t("2026-12-18T14:04:00Z");
        s.resolve_question(other_q.id, Some("da Maria"), &[], MessageState::Waiting, at)
            .await
            .unwrap();
        let mut bad = follow.clone();
        bad.answers = Some(other_q.id);
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        untouched().await;

        // A discarded one cannot be completed.
        let dropped = msg(&s, "não é só isso", "2026-12-18T14:03:30Z", vec![]);
        s.add_message(&dropped, &[]).await.unwrap();
        let dropped_q = question(&dropped, "qual?");
        let mut db = batch(&dropped, vec![]);
        db.question = Some(dropped_q.clone());
        s.commit_batch(&db).await.unwrap();
        s.resolve_question(dropped_q.id, None, &[], MessageState::Structured, at)
            .await
            .unwrap();
        let mut bad = batch(&dropped, vec![claim(&s, &dropped, "não é só isso", vec![])]);
        bad.answers = Some(dropped_q.id);
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(dropped.id).await, Ok(vec![]));

        s.resolve_question(q.id, Some("a da migração"), &[], MessageState::Waiting, at)
            .await
            .unwrap();
        let answered = |followed_up| AskedQuestion {
            question: q.clone(),
            resolution: Some(Resolution::Answered {
                text: "a da migração".into(),
                followed_up,
                at,
            }),
        };
        assert_eq!(
            s.questions_of_message(m.id).await,
            Ok(vec![answered(false)])
        );

        // Nonexistent target: NotFound, nothing stored and the question is still to be completed.
        let ghosts = [
            RetractionTarget::Claim(ClaimId::new(t("2026-12-18T13:00:00Z"))),
            RetractionTarget::Relation(RelationId::new(t("2026-12-18T13:00:00Z"))),
            RetractionTarget::Retraction(RetractionId::new(t("2026-12-18T13:00:00Z"))),
        ];
        for ghost in ghosts {
            let mut bad = follow.clone();
            bad.retractions.push(retraction(ghost));
            assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
            untouched().await;
            assert_eq!(
                s.questions_of_message(m.id).await,
                Ok(vec![answered(false)])
            );
        }

        // Retraction id repeated in the batch or already stored: all or nothing.
        for dup in [follow.retractions[0].clone(), earlier.clone()] {
            let mut bad = follow.clone();
            bad.retractions.push(dup);
            assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
            untouched().await;
            assert_eq!(
                s.questions_of_message(m.id).await,
                Ok(vec![answered(false)])
            );
        }

        // After the failures, the correct batch goes through, with the state along.
        s.commit_batch(&follow).await.unwrap();
        assert_eq!(
            s.message_state(m.id).await,
            Ok(MessageState::AwaitingAnswer)
        );
        let mut texts: Vec<String> = s
            .claims_of_message(m.id)
            .await
            .unwrap()
            .into_iter()
            .map(|c| c.text)
            .collect();
        texts.sort();
        assert_eq!(
            texts,
            [
                "a reunião mudou",
                "rascunho descartado",
                "remarcar a apresentação",
                "remarcar a apresentação da migração"
            ]
        );
        let by_id = |mut v: Vec<Retraction>| {
            v.sort_by_key(|r| r.id);
            v
        };
        let mut expected = follow.retractions.clone();
        expected.push(earlier.clone());
        assert_eq!(by_id(s.retractions().await.unwrap()), by_id(expected));
        // The complement's new question stays open; the answered one, completed.
        assert_eq!(s.open_questions().await, Ok(vec![q2.clone()]));
        let asked = s.questions_of_message(m.id).await.unwrap();
        assert_eq!(asked.len(), 2);
        assert!(asked.contains(&answered(true)));
        assert!(asked.contains(&AskedQuestion {
            question: q2,
            resolution: None
        }));
        assert_eq!(s.questions_of_message(other.id).await.unwrap().len(), 1);

        // The same question can only be completed once.
        let mut again = batch(&m, vec![claim(&s, &m, "de novo", vec![])]);
        again.answers = Some(q.id);
        assert_eq!(s.commit_batch(&again).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 4);
    })
}

/// «Notas sem projeto» neither absorbs a project nor is absorbed: either way the survivor would be
/// the reserved project. Conflict, and nothing is written.
fn the_inbox_is_never_merged<S: Store>(s: S) {
    block_on(async {
        let inbox = entity(EntityKind::Project, crate::model::INBOX_NAME);
        let p = Entity {
            id: EntityId::new(t("2026-12-18T14:01:00Z")),
            ..entity(EntityKind::Project, "migração")
        };
        s.add_entity(&inbox).await.unwrap();
        s.add_entity(&p).await.unwrap();
        let at = t("2026-12-18T14:05:00Z");
        for (from, into) in [(inbox.id, p.id), (p.id, inbox.id)] {
            assert_eq!(
                s.merge_entities(from, into, at).await,
                Err(StoreError::Conflict)
            );
        }
        assert_eq!(s.entities(EntityKind::Project).await.unwrap().len(), 2);
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "migração").await,
            Ok(Some(p))
        );
    })
}

fn entity_lookup_ignores_case_and_follows_merges<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let nota = entity(EntityKind::Project, "Nota");
        s.add_entity(&notas).await.unwrap();
        s.add_entity(&nota).await.unwrap();
        assert_eq!(s.add_entity(&notas).await, Err(StoreError::Conflict));
        assert_eq!(
            s.add_entity(&entity(EntityKind::Project, "NOTAS")).await,
            Err(StoreError::Conflict)
        );
        s.add_entity(&entity(EntityKind::Topic, "notas"))
            .await
            .unwrap();

        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:05:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "NOTA").await,
            Ok(Some(notas.clone()))
        );
        assert_eq!(s.entity_by_name(EntityKind::Person, "nota").await, Ok(None));
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "inexistente").await,
            Ok(None)
        );

        // Transitive merge.
        let ibid = entity(EntityKind::Project, "ibid");
        s.add_entity(&ibid).await.unwrap();
        s.merge_entities(notas.id, ibid.id, t("2026-12-18T14:06:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "nota").await,
            Ok(Some(ibid.clone()))
        );

        // A merge that would close a cycle, or of an entity into itself: Conflict.
        let at = t("2026-12-18T14:07:00Z");
        assert_eq!(
            s.merge_entities(ibid.id, nota.id, at).await,
            Err(StoreError::Conflict)
        );
        assert_eq!(
            s.merge_entities(ibid.id, ibid.id, at).await,
            Err(StoreError::Conflict)
        );
        assert_eq!(
            s.entities(EntityKind::Project).await,
            Ok(vec![ibid.clone()])
        );
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "nota").await,
            Ok(Some(ibid))
        );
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
        // An entity merged into another leaves the list.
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

/// The items of `claims_of_entity`, in its order, each as an outline that says whether it also
/// mentions another project (a merged one is the same project; a person is not a project), with
/// every relation that touches them, from or to.
fn outline_of_entity_is_every_item_without_its_text_and_the_relations_touching_them<S: Store>(
    s: S,
) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let nota = entity(EntityKind::Project, "Nota");
        let ibid = entity(EntityKind::Project, "ibid");
        let joao = entity(EntityKind::Person, "João");
        for e in [&notas, &nota, &ibid, &joao] {
            s.add_entity(e).await.unwrap();
        }
        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        let m1 = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        let m3 = msg(&s, "migração", "2026-12-18T14:04:00Z", vec![]);
        let c1 = claim(&s, &m1, "ação", vec![notas.id, joao.id]);
        let mut c2 = claim(&s, &m2, "não é só", vec![nota.id, ibid.id]);
        c2.kind = ClaimKind::Task;
        c2.due = Some(chrono::NaiveDate::from_ymd_opt(2027, 1, 15).unwrap());
        c2.author = Author::User;
        let other = claim(&s, &m2, "só do ibid", vec![ibid.id]);
        let other = Claim {
            id: ClaimId::new(t("2026-12-18T14:03:01Z")),
            ..other
        };
        let c3 = claim(&s, &m3, "migração", vec![nota.id, notas.id]);
        let from_ibid = Relation {
            id: RelationId::new(m2.sent_at),
            kind: RelationKind::Supersedes,
            from: other.id,
            to: c1.id,
            message: m2.id,
            created_at: m2.sent_at,
        };
        let inside = Relation {
            id: RelationId::new(m3.sent_at),
            kind: RelationKind::Concludes,
            from: c3.id,
            to: c2.id,
            message: m3.id,
            created_at: m3.sent_at,
        };
        s.add_message(&m1, &[]).await.unwrap();
        s.commit_batch(&batch(&m1, vec![c1.clone()])).await.unwrap();
        s.add_message(&m2, &[]).await.unwrap();
        let mut b2 = batch(&m2, vec![c2.clone(), other.clone()]);
        b2.relations = vec![from_ibid.clone()];
        s.commit_batch(&b2).await.unwrap();
        s.add_message(&m3, &[]).await.unwrap();
        let mut b3 = batch(&m3, vec![c3.clone()]);
        b3.relations = vec![inside.clone()];
        s.commit_batch(&b3).await.unwrap();
        let (outline, relations) = s.outline_of_entity(notas.id).await.unwrap();
        assert_eq!(
            outline,
            [
                ItemOutline::of(&c1, false),
                ItemOutline::of(&c2, true),
                ItemOutline::of(&c3, false),
            ]
        );
        assert!(outline[1].by_person && !outline[0].by_person);
        assert_eq!(relations, [from_ibid.clone(), inside]);
        // From the merged id, the same.
        assert_eq!(s.outline_of_entity(nota.id).await.unwrap().0, outline);
        let (of_ibid, rels) = s.outline_of_entity(ibid.id).await.unwrap();
        assert_eq!(
            of_ibid,
            [ItemOutline::of(&c2, true), ItemOutline::of(&other, false)]
        );
        assert_eq!(rels.len(), 2);
        assert_eq!(
            s.outline_of_entity(EntityId::new(t("2026-12-18T15:00:00Z")))
                .await
                .unwrap(),
            (vec![], vec![])
        );
    })
}

/// Merged ones too, only messages sent before the instant, newest message first; a tie keeps the
/// recording order; `skip` and `limit` page.
fn claims_of_entity_before_pages_from_the_newest_message<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let mut nota = entity(EntityKind::Project, "Nota");
        nota.id = EntityId::new(t("2026-12-18T14:00:01Z"));
        let ibid = entity(EntityKind::Project, "ibid");
        for e in [&notas, &nota, &ibid] {
            s.add_entity(e).await.unwrap();
        }
        // Recorded out of sending order: «antes» was sent first but recorded last.
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        let m3 = msg(&s, "migração", "2026-12-18T14:04:00Z", vec![]);
        let m1 = msg(&s, "antes", "2026-12-18T14:02:00Z", vec![]);
        let m4 = msg(&s, "depois", "2026-12-18T14:05:00Z", vec![]);
        let mut made = Vec::new();
        for (m, ents) in [
            (&m2, vec![vec![notas.id], vec![nota.id, notas.id]]),
            (&m3, vec![vec![ibid.id]]),
            (&m1, vec![vec![nota.id]]),
            (&m4, vec![vec![notas.id]]),
        ] {
            s.add_message(m, &[]).await.unwrap();
            let mut cs = Vec::new();
            for (i, e) in ents.into_iter().enumerate() {
                let mut c = claim(&s, m, &format!("ação {i}"), e);
                c.id = ClaimId::new(m.sent_at + chrono::Duration::seconds(i as i64));
                cs.push(c);
            }
            s.commit_batch(&batch(m, cs.clone())).await.unwrap();
            made.push(cs);
        }
        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:06:00Z"))
            .await
            .unwrap();
        let ids = |v: Vec<Claim>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
        let (a, b, early) = (made[0][0].id, made[0][1].id, made[2][0].id);
        // Twice: as a large part of the items, then as a small one (an adapter may read a rare
        // entity another way).
        for round in 0..2 {
            if round == 1 {
                let filler = msg(&s, "outro projeto", "2026-12-18T14:01:00Z", vec![]);
                s.add_message(&filler, &[]).await.unwrap();
                let cs: Vec<Claim> = (0..400)
                    .map(|i| {
                        let mut c = claim(
                            &s,
                            &filler,
                            &format!("ação de outro projeto {i}"),
                            vec![ibid.id],
                        );
                        c.id = ClaimId::new(filler.sent_at + chrono::Duration::milliseconds(i));
                        c
                    })
                    .collect();
                s.commit_batch(&batch(&filler, cs)).await.unwrap();
            }
            // m4 is not before 14:05; m3 and the filler are another project's.
            let before = t("2026-12-18T14:05:00Z");
            for e in [notas.id, nota.id] {
                assert_eq!(
                    ids(s.claims_of_entity_before(e, before, 0, 10).await.unwrap()),
                    vec![a, b, early]
                );
                assert_eq!(
                    ids(s.claims_of_entity_before(e, before, 1, 1).await.unwrap()),
                    vec![b]
                );
                assert_eq!(
                    ids(s.claims_of_entity_before(e, before, 3, 10).await.unwrap()),
                    vec![]
                );
            }
            assert_eq!(
                ids(s
                    .claims_of_entity_before(notas.id, t("2026-12-18T14:02:00Z"), 0, 10)
                    .await
                    .unwrap()),
                vec![]
            );
            assert_eq!(
                ids(s
                    .claims_of_entity_before(notas.id, t("2026-12-18T15:00:00Z"), 0, 1)
                    .await
                    .unwrap()),
                vec![made[3][0].id]
            );
        }
    })
}

/// The retractions of the given items and relations, with every retraction of those, in recording
/// order; nothing of the others.
fn retractions_touching_follows_retractions_of_retractions<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração do banco", "2026-12-18T14:01:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "migração do banco", vec![]);
        let mut other = claim(&s, &m, "não é só", vec![]);
        other.id = ClaimId::new(t("2026-12-18T14:01:01Z"));
        let mut b = batch(&m, vec![c.clone(), other.clone()]);
        let rel = relation(RelationKind::Relates, c.id, other.id, &m);
        b.relations = vec![rel.clone()];
        s.commit_batch(&b).await.unwrap();
        let at = |n: i64| t("2026-12-18T14:02:00Z") + chrono::Duration::seconds(n);
        let r = |n: i64, target| Retraction {
            id: RetractionId::new(at(n)),
            target,
            at: at(n),
            author: Author::User,
        };
        let on_c = r(0, RetractionTarget::Claim(c.id));
        let on_other = r(1, RetractionTarget::Claim(other.id));
        let on_rel = r(2, RetractionTarget::Relation(rel.id));
        let undo = r(3, RetractionTarget::Retraction(on_c.id));
        let redo = r(4, RetractionTarget::Retraction(undo.id));
        for x in [&on_c, &on_other, &on_rel, &undo, &redo] {
            s.add_retractions(std::slice::from_ref(x)).await.unwrap();
        }
        assert_eq!(
            s.retractions_touching(&[c.id], &[]).await,
            Ok(vec![on_c.clone(), undo.clone(), redo.clone()])
        );
        assert_eq!(
            s.retractions_touching(&[], &[rel.id]).await,
            Ok(vec![on_rel.clone()])
        );
        assert_eq!(
            s.retractions_touching(&[other.id, c.id], &[rel.id]).await,
            Ok(vec![on_c, on_other, on_rel, undo, redo])
        );
        assert_eq!(s.retractions_touching(&[], &[]).await, Ok(vec![]));
    })
}

/// Search rule for every adapter: words of letters and digits, each as a prefix, joined by OR,
/// ignoring case and accents, only over the items' text.
fn search_finds_by_word_and_by_accentless_word<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração urgente", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "Decidimos a migração do banco", vec![]);
        let mut other = claim(&s, &m, "banco novo", vec![]);
        other.id = ClaimId::new(t("2026-12-18T14:02:01Z"));
        s.commit_batch(&batch(&m, vec![c.clone(), other]))
            .await
            .unwrap();
        for q in [
            "migração",
            "migracao",
            "MIGRAÇÃO",
            "migra",
            "migração inexistente",
        ] {
            assert_eq!(
                s.search_text(q, SearchMode::Any, 10).await,
                Ok(vec![c.clone()]),
                "{q}"
            );
        }
        assert_eq!(
            s.search_text("inexistente", SearchMode::Any, 10).await,
            Ok(vec![])
        );
        assert_eq!(
            s.search_text("urgente", SearchMode::Any, 10).await,
            Ok(vec![])
        );
        // Word prefix, not infix.
        assert_eq!(
            s.search_text("gração", SearchMode::Any, 10).await,
            Ok(vec![])
        );
        assert_eq!(
            s.search_text("migração", SearchMode::Any, 0).await,
            Ok(vec![])
        );
        assert_eq!(
            s.search_text("banco", SearchMode::Any, 10)
                .await
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            s.search_text("banco", SearchMode::Any, 1)
                .await
                .unwrap()
                .len(),
            1
        );
        // Limit with no cap: the adapter must not break when converting it.
        assert_eq!(
            s.search_text("banco", SearchMode::Any, usize::MAX)
                .await
                .unwrap()
                .len(),
            2
        );
    })
}

/// Newest first (stored last); `All` requires each word as a prefix.
fn search_returns_the_newest_first_and_all_needs_every_word<S: Store>(s: S) {
    block_on(async {
        let texts = [
            "banco de dados antigo",
            "Banco novo de dados da migração",
            "dados do banco, decisão de hoje",
            "decisão do banco",
        ];
        let mut ids = Vec::new();
        for (i, text) in texts.iter().enumerate() {
            let m = msg(&s, text, &format!("2026-12-18T14:0{i}:00Z"), vec![]);
            s.add_message(&m, &[]).await.unwrap();
            let c = claim(&s, &m, text, vec![]);
            ids.push(c.id);
            s.commit_batch(&batch(&m, vec![c])).await.unwrap();
        }
        let found = |q: &'static str, mode, limit| {
            let s = &s;
            async move {
                s.search_text(q, mode, limit)
                    .await
                    .unwrap()
                    .iter()
                    .map(|c| c.id)
                    .collect::<Vec<_>>()
            }
        };
        // Four found, limit 2: the two newest.
        assert_eq!(
            found("banco", SearchMode::Any, 2).await,
            vec![ids[3], ids[2]]
        );
        assert_eq!(
            found("banco", SearchMode::Any, 10).await,
            vec![ids[3], ids[2], ids[1], ids[0]]
        );
        // "de" matches "decisão" (prefix), but the last one has no "dados".
        assert_eq!(
            found("banco de dados", SearchMode::All, 10).await,
            vec![ids[2], ids[1], ids[0]]
        );
        assert_eq!(
            found("BANCO de dados", SearchMode::All, 1).await,
            vec![ids[2]]
        );
        assert_eq!(
            found("migracao dados", SearchMode::All, 10).await,
            vec![ids[1]]
        );
        assert_eq!(found("banco xilofone", SearchMode::All, 10).await, vec![]);
        assert_eq!(found("banco xilofone", SearchMode::Any, 10).await.len(), 4);
        assert_eq!(found(" #* ", SearchMode::All, 10).await, vec![]);
    })
}

fn search_survives_fts_syntax<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "c++ e #notas", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let cpp = claim(&s, &m, "usar c++ \"sempre\"", vec![]);
        let mut tagged = claim(&s, &m, "#notas do dia", vec![]);
        tagged.id = ClaimId::new(t("2026-12-18T14:02:01Z"));
        // The query's '#' does not need to be in the text: "notas do dia" also answers "#notas".
        let mut plain = claim(&s, &m, "notas do dia", vec![]);
        plain.id = ClaimId::new(t("2026-12-18T14:02:02Z"));
        s.commit_batch(&batch(&m, vec![cpp.clone(), tagged.clone(), plain.clone()]))
            .await
            .unwrap();
        for q in ["\"", "*", "-", "", "   "] {
            assert_eq!(
                s.search_text(q, SearchMode::Any, 10).await,
                Ok(vec![]),
                "{q:?}"
            );
        }
        let mut found = s.search_text("#notas", SearchMode::Any, 10).await.unwrap();
        found.sort_by_key(|c| c.id);
        assert_eq!(found, vec![tagged, plain]);
        assert_eq!(
            s.search_text("c++", SearchMode::Any, 10).await,
            Ok(vec![cpp])
        );
        for q in ["NEAR(", "a AND", "ação:", "sempre\"", "OR", "^c"] {
            assert!(s.search_text(q, SearchMode::Any, 10).await.is_ok(), "{q:?}");
        }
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
        s.add_message(&m2, &[(shared.clone(), vec![1])])
            .await
            .unwrap();
        s.set_message_state(m1.id, MessageState::Waiting, m1.sent_at)
            .await
            .unwrap();
        s.set_message_state(m2.id, MessageState::Structured, m2.sent_at)
            .await
            .unwrap();

        let c1 = claim(&s, &m1, "migração do banco", vec![]);
        let q = question(&m1, "qual projeto?");
        let mut b1 = batch(&m1, vec![c1.clone()]);
        b1.question = Some(q.clone());
        s.commit_batch(&b1).await.unwrap();

        let c2 = claim(&s, &m2, "não é só migração", vec![]);
        let mut b2 = batch(&m2, vec![c2.clone()]);
        let r = relation(RelationKind::Supersedes, c2.id, c1.id, &m2);
        b2.relations = vec![r.clone()];
        s.commit_batch(&b2).await.unwrap();
        assert_eq!(s.relations_touching(&[c1.id]).await, Ok(vec![r.clone()]));
        assert_eq!(s.relations_touching(&[c2.id]).await, Ok(vec![r.clone()]));

        let of_c1 = retraction(RetractionTarget::Claim(c1.id));
        let of_r = retraction(RetractionTarget::Relation(r.id));
        let undo_of_c1 = retraction(RetractionTarget::Retraction(of_c1.id));
        let keep = retraction(RetractionTarget::Claim(c2.id));
        s.add_retractions(&[of_c1.clone(), of_r.clone(), keep.clone()])
            .await
            .unwrap();
        s.add_retractions(std::slice::from_ref(&undo_of_c1))
            .await
            .unwrap();

        let at = t("2026-12-18T15:00:00Z");
        assert_eq!(
            s.purge_message(MessageId::new(at), at).await,
            Err(StoreError::NotFound)
        );
        assert_eq!(
            s.purge_message(m1.id, at).await,
            Ok(vec![own.sha256.clone()])
        );
        assert_eq!(s.message(m1.id).await, Err(StoreError::NotFound));
        assert_eq!(s.message_state(m1.id).await, Err(StoreError::NotFound));
        assert_eq!(s.oldest_waiting().await, Ok(None));
        assert_eq!(s.claims_of_message(m1.id).await, Ok(vec![]));
        assert_eq!(s.relations_touching(&[c1.id, c2.id]).await, Ok(vec![]));
        assert_eq!(s.retractions().await, Ok(vec![keep]));
        assert_eq!(s.question(q.id).await, Err(StoreError::NotFound));
        assert_eq!(s.open_questions().await, Ok(vec![]));
        assert_eq!(s.questions_of_message(m1.id).await, Ok(vec![]));
        assert_eq!(
            s.search_text("migração", SearchMode::Any, 10).await,
            Ok(vec![c2.clone()])
        );
        assert_eq!(s.attachment(&own.sha256).await, Err(StoreError::NotFound));
        assert_eq!(s.attachment(&shared.sha256).await, Ok(vec![1]));
        assert_eq!(s.message(m2.id).await, Ok(m2.clone()));
        assert_eq!(s.claims_of_message(m2.id).await, Ok(vec![c2]));

        // Now the shared attachment became an orphan.
        assert_eq!(
            s.purge_message(m2.id, at).await,
            Ok(vec![shared.sha256.clone()])
        );
        assert_eq!(
            s.attachment(&shared.sha256).await,
            Err(StoreError::NotFound)
        );
    })
}

fn questions_stay_open_until_resolved<S: Store>(s: S) {
    block_on(async {
        let m1 = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        let (q1, q2) = (question(&m1, "qual projeto?"), question(&m2, "de quem?"));
        let mut pending = claim(&s, &m1, "ação pendente", vec![]);
        pending.pending_on = Some(q1.id);
        // Stored out of order: the oldest comes first.
        for (m, q) in [(&m2, &q2), (&m1, &q1)] {
            s.add_message(m, &[]).await.unwrap();
            let claims = if m.id == m1.id {
                vec![pending.clone()]
            } else {
                vec![]
            };
            let mut b = batch(m, claims);
            b.question = Some(q.clone());
            s.commit_batch(&b).await.unwrap();
            s.set_message_state(m.id, MessageState::AwaitingAnswer, m.sent_at)
                .await
                .unwrap();
        }
        assert_eq!(s.open_questions().await, Ok(vec![q1.clone(), q2.clone()]));

        let at = t("2026-12-18T14:05:00Z");
        let drop_pending = retraction(RetractionTarget::Claim(pending.id));
        let nothing_changed = |stored: Vec<Retraction>, open: Vec<Question>| {
            let (s, m1, m2, q1, q2) = (&s, &m1, &m2, &q1, &q2);
            async move {
                assert_eq!(s.retractions().await, Ok(stored));
                assert_eq!(s.open_questions().await, Ok(open.clone()));
                for (m, q) in [(m1, q1), (m2, q2)] {
                    if open.contains(q) {
                        assert_eq!(
                            s.message_state(m.id).await,
                            Ok(MessageState::AwaitingAnswer)
                        );
                    }
                }
            }
        };
        let all_open = vec![q1.clone(), q2.clone()];

        // Nonexistent target (item, relation, retraction): NotFound, nothing changes.
        let ghosts = [
            RetractionTarget::Claim(ClaimId::new(t("2026-12-18T13:00:00Z"))),
            RetractionTarget::Relation(RelationId::new(t("2026-12-18T13:00:00Z"))),
            RetractionTarget::Retraction(RetractionId::new(t("2026-12-18T13:00:00Z"))),
        ];
        for ghost in ghosts {
            let rs = [drop_pending.clone(), retraction(ghost)];
            assert_eq!(
                s.resolve_question(q1.id, None, &rs, MessageState::Structured, at)
                    .await,
                Err(StoreError::NotFound)
            );
            nothing_changed(vec![], all_open.clone()).await;
        }
        // Repeated id in the list: Conflict, nothing changes.
        let rs = [drop_pending.clone(), drop_pending.clone()];
        assert_eq!(
            s.resolve_question(q1.id, None, &rs, MessageState::Structured, at)
                .await,
            Err(StoreError::Conflict)
        );
        nothing_changed(vec![], all_open.clone()).await;
        assert_eq!(
            s.resolve_question(QuestionId::new(at), None, &[], MessageState::Structured, at)
                .await,
            Err(StoreError::NotFound)
        );
        nothing_changed(vec![], all_open.clone()).await;

        // Discard: resolution, retraction and state in a single write.
        s.resolve_question(
            q1.id,
            None,
            std::slice::from_ref(&drop_pending),
            MessageState::Structured,
            at,
        )
        .await
        .unwrap();
        assert_eq!(s.message_state(m1.id).await, Ok(MessageState::Structured));
        nothing_changed(vec![drop_pending.clone()], vec![q2.clone()]).await;

        // Already resolved, or retraction id already stored: Conflict, nothing changes.
        let fresh = Retraction {
            id: RetractionId::new(at),
            ..drop_pending.clone()
        };
        assert_eq!(
            s.resolve_question(q1.id, Some("tarde"), &[fresh], MessageState::Waiting, at)
                .await,
            Err(StoreError::Conflict)
        );
        assert_eq!(s.message_state(m1.id).await, Ok(MessageState::Structured));
        let rs = std::slice::from_ref(&drop_pending);
        assert_eq!(
            s.resolve_question(q2.id, Some("muda só em api"), rs, MessageState::Waiting, at)
                .await,
            Err(StoreError::Conflict)
        );
        nothing_changed(vec![drop_pending.clone()], vec![q2.clone()]).await;

        let answered_at = t("2026-12-18T14:09:00Z");
        s.resolve_question(
            q2.id,
            Some("muda só em api"),
            &[],
            MessageState::Waiting,
            answered_at,
        )
        .await
        .unwrap();
        assert_eq!(s.message_state(m2.id).await, Ok(MessageState::Waiting));
        assert_eq!(s.open_questions().await, Ok(vec![]));
        assert_eq!(s.question(q1.id).await, Ok(q1.clone()));
        assert_eq!(
            s.questions_of_message(m1.id).await,
            Ok(vec![AskedQuestion {
                question: q1,
                resolution: Some(Resolution::Dismissed { at })
            }])
        );
        assert_eq!(
            s.questions_of_message(m2.id).await,
            Ok(vec![AskedQuestion {
                question: q2,
                // With the stored instant, not the question's nor another resolution's.
                resolution: Some(Resolution::Answered {
                    text: "muda só em api".into(),
                    followed_up: false,
                    at: answered_at,
                })
            }])
        );
        let unknown = MessageId::new(t("2026-12-18T15:00:00Z"));
        assert_eq!(s.questions_of_message(unknown).await, Ok(vec![]));
    })
}

fn retractions_round_trip<S: Store>(s: S) {
    block_on(async {
        assert_eq!(s.retractions().await, Ok(vec![]));
        let m = msg(&s, "migração do banco", "2026-12-18T14:01:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "migração do banco", vec![]);
        s.commit_batch(&batch(&m, vec![c.clone()])).await.unwrap();

        let first = Retraction {
            id: RetractionId::new(t("2026-12-18T14:02:00Z")),
            target: RetractionTarget::Claim(c.id),
            at: t("2026-12-18T14:02:00Z"),
            author: Author::Model {
                provider: "claude".into(),
                model: "sonnet".into(),
            },
        };
        let undo = Retraction {
            id: RetractionId::new(t("2026-12-18T14:03:00Z")),
            target: RetractionTarget::Retraction(first.id),
            at: t("2026-12-18T14:03:00Z"),
            author: Author::User,
        };
        // The target must be stored: not even a retraction in the same list counts.
        assert_eq!(
            s.add_retractions(&[first.clone(), undo.clone()]).await,
            Err(StoreError::NotFound)
        );
        assert_eq!(s.retractions().await, Ok(vec![]));
        s.add_retractions(std::slice::from_ref(&first))
            .await
            .unwrap();
        s.add_retractions(std::slice::from_ref(&undo))
            .await
            .unwrap();
        let sorted = |mut v: Vec<Retraction>| {
            v.sort_by_key(|r| r.at);
            v
        };
        // With each one's author.
        assert_eq!(
            sorted(s.retractions().await.unwrap()),
            vec![first.clone(), undo.clone()]
        );

        let fresh = Retraction {
            id: RetractionId::new(t("2026-12-18T14:04:00Z")),
            target: RetractionTarget::Retraction(undo.id),
            at: t("2026-12-18T14:04:00Z"),
            author: Author::User,
        };
        // Nonexistent target (item, relation, retraction): the whole batch is refused.
        let ghosts = [
            RetractionTarget::Claim(ClaimId::new(t("2026-12-18T13:00:00Z"))),
            RetractionTarget::Relation(RelationId::new(t("2026-12-18T13:00:00Z"))),
            RetractionTarget::Retraction(RetractionId::new(t("2026-12-18T13:00:00Z"))),
        ];
        for ghost in ghosts {
            assert_eq!(
                s.add_retractions(&[fresh.clone(), retraction(ghost)]).await,
                Err(StoreError::NotFound)
            );
        }
        // All or nothing: a repeated id (already stored or within the batch) refuses the whole
        // batch.
        assert_eq!(
            s.add_retractions(&[fresh.clone(), first.clone()]).await,
            Err(StoreError::Conflict)
        );
        assert_eq!(
            s.add_retractions(&[fresh.clone(), fresh.clone()]).await,
            Err(StoreError::Conflict)
        );
        assert_eq!(
            sorted(s.retractions().await.unwrap()),
            vec![first.clone(), undo.clone()]
        );
        s.add_retractions(&[]).await.unwrap();
        s.add_retractions(std::slice::from_ref(&fresh))
            .await
            .unwrap();
        assert_eq!(
            sorted(s.retractions().await.unwrap()),
            vec![first, undo, fresh]
        );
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
        // An older instant stored later does not win.
        s.set_setting("provider", "antigo", t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting("provider").await, Ok(Some("codex".into())));
        // Tie on the instant: the last one stored wins.
        s.set_setting("provider", "gemini", t("2026-12-18T14:03:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting("provider").await, Ok(Some("gemini".into())));

        let key = format!(
            "project_prompt:{}",
            EntityId::new(t("2026-12-18T14:00:00Z")).0
        );
        s.set_setting(&key, "fale de migração", t("2026-12-18T14:04:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting(&key).await, Ok(Some("fale de migração".into())));
        assert_eq!(s.setting("model").await, Ok(None));
        // The window's layout keys: a flag per page group, the last one written wins.
        s.set_setting("collapsed:idea", "1", t("2026-12-18T14:05:00Z"))
            .await
            .unwrap();
        s.set_setting("collapsed:idea", "0", t("2026-12-18T14:06:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting("collapsed:idea").await, Ok(Some("0".into())));
    })
}

fn entity_and_claim_are_found_by_id<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        let mut nota = entity(EntityKind::Project, "Nota");
        nota.id = EntityId::new(t("2026-12-18T14:00:01Z"));
        s.add_entity(&notas).await.unwrap();
        s.add_entity(&nota).await.unwrap();
        s.merge_entities(nota.id, notas.id, t("2026-12-18T14:05:00Z"))
            .await
            .unwrap();
        // Without following the merge: the merged entity is still itself.
        assert_eq!(s.entity(nota.id).await, Ok(Some(nota)));
        assert_eq!(s.entity(notas.id).await, Ok(Some(notas.clone())));
        let ghost = EntityId::new(t("2026-12-18T13:00:00Z"));
        assert_eq!(s.entity(ghost).await, Ok(None));

        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let c = claim(&s, &m, "não é só ação", vec![notas.id]);
        s.commit_batch(&batch(&m, vec![c.clone()])).await.unwrap();
        assert_eq!(s.claim(c.id).await, Ok(Some(c)));
        assert_eq!(
            s.claim(ClaimId::new(t("2026-12-18T13:00:00Z"))).await,
            Ok(None)
        );
    })
}

fn add_entity_rejects_a_reused_id<S: Store>(s: S) {
    block_on(async {
        let notas = entity(EntityKind::Project, "notas");
        s.add_entity(&notas).await.unwrap();
        let reused = Entity {
            name: "outro nome".into(),
            ..notas.clone()
        };
        assert_eq!(s.add_entity(&reused).await, Err(StoreError::Conflict));
        assert_eq!(s.entities(EntityKind::Project).await, Ok(vec![notas]));
    })
}

fn supersede_claim_is_atomic<S: Store>(s: S) {
    block_on(async {
        let inbox = entity(EntityKind::Project, "inbox");
        let mut notas = entity(EntityKind::Project, "notas");
        notas.id = EntityId::new(t("2026-12-18T14:00:01Z"));
        s.add_entity(&inbox).await.unwrap();
        s.add_entity(&notas).await.unwrap();
        let m = msg(&s, "migração da ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let old = claim(&s, &m, "decidir a migração", vec![inbox.id]);
        s.commit_batch(&batch(&m, vec![old.clone()])).await.unwrap();

        let at = t("2026-12-18T14:10:00Z");
        let new = Claim {
            id: ClaimId::new(at),
            created_at: at,
            entities: vec![notas.id],
            author: Author::User,
            text: "decidir a transferência".into(),
            ..old.clone()
        };
        let rel = Relation {
            id: RelationId::new(at),
            kind: RelationKind::Supersedes,
            from: new.id,
            to: old.id,
            message: m.id,
            created_at: at,
        };
        let ghost_claim = ClaimId::new(t("2026-12-18T13:00:00Z"));
        let ghost_message = MessageId::new(t("2026-12-18T13:00:00Z"));
        let ghost_entity = EntityId::new(t("2026-12-18T13:00:00Z"));
        // Nothing was stored: items and relations equal to the expected, and the new text is not
        // found.
        let only = |claims: Vec<Claim>, relations: Vec<Relation>| {
            let (s, m, old, new) = (&s, &m, &old, &new);
            async move {
                assert_eq!(s.claims_of_message(m.id).await, Ok(claims.clone()));
                assert_eq!(s.relations_touching(&[old.id, new.id]).await, Ok(relations));
                let found = s
                    .search_text("transferência", SearchMode::Any, 10)
                    .await
                    .unwrap();
                assert_eq!(found.len(), claims.len() - 1);
            }
        };

        // NotFound, each cause alone.
        let mut to_nowhere = rel.clone();
        to_nowhere.to = ghost_claim;
        assert_eq!(
            s.supersede_claim(&new, &to_nowhere).await,
            Err(StoreError::NotFound)
        );
        only(vec![old.clone()], vec![]).await;
        let lost = Claim {
            message: ghost_message,
            ..new.clone()
        };
        assert_eq!(
            s.supersede_claim(&lost, &rel).await,
            Err(StoreError::NotFound)
        );
        only(vec![old.clone()], vec![]).await;
        let unknown_entity = Claim {
            entities: vec![notas.id, ghost_entity],
            ..new.clone()
        };
        assert_eq!(
            s.supersede_claim(&unknown_entity, &rel).await,
            Err(StoreError::NotFound)
        );
        only(vec![old.clone()], vec![]).await;

        // NotFound and Conflict causes together: NotFound wins.
        let mut both = to_nowhere.clone();
        both.kind = RelationKind::Relates;
        assert_eq!(
            s.supersede_claim(
                &Claim {
                    id: old.id,
                    ..new.clone()
                },
                &both
            )
            .await,
            Err(StoreError::NotFound)
        );
        only(vec![old.clone()], vec![]).await;

        // Conflict, each cause alone.
        let same_id = Claim {
            id: old.id,
            ..new.clone()
        };
        let mut from_same = rel.clone();
        from_same.from = old.id;
        assert_eq!(
            s.supersede_claim(&same_id, &from_same).await,
            Err(StoreError::Conflict)
        );
        only(vec![old.clone()], vec![]).await;
        let mut wrong_from = rel.clone();
        wrong_from.from = ghost_claim;
        assert_eq!(
            s.supersede_claim(&new, &wrong_from).await,
            Err(StoreError::Conflict)
        );
        only(vec![old.clone()], vec![]).await;
        for kind in [RelationKind::Concludes, RelationKind::Relates] {
            let wrong_kind = Relation {
                kind,
                ..rel.clone()
            };
            assert_eq!(
                s.supersede_claim(&new, &wrong_kind).await,
                Err(StoreError::Conflict)
            );
            only(vec![old.clone()], vec![]).await;
        }

        // Success: both rows readable, and the new item is found by the search.
        s.supersede_claim(&new, &rel).await.unwrap();
        let mut both = s.claims_of_message(m.id).await.unwrap();
        both.sort_by_key(|c| c.id);
        assert_eq!(both, vec![old.clone(), new.clone()]);
        for id in [old.id, new.id] {
            assert_eq!(s.relations_touching(&[id]).await, Ok(vec![rel.clone()]));
        }
        assert_eq!(
            s.search_text("transferência", SearchMode::Any, 10).await,
            Ok(vec![new.clone()])
        );
        assert_eq!(s.claim(new.id).await, Ok(Some(new.clone())));
        assert_eq!(s.claims_of_entity(notas.id).await, Ok(vec![new.clone()]));

        // Repeat: item id and relation id already exist; nothing changes.
        let after = |claims: Vec<Claim>| {
            let (s, m) = (&s, &m);
            async move {
                let mut got = s.claims_of_message(m.id).await.unwrap();
                got.sort_by_key(|c| c.id);
                assert_eq!(got, claims);
            }
        };
        assert_eq!(
            s.supersede_claim(&new, &rel).await,
            Err(StoreError::Conflict)
        );
        let at2 = t("2026-12-18T14:11:00Z");
        let again = Claim {
            id: ClaimId::new(at2),
            ..new.clone()
        };
        let reused_relation = Relation {
            from: again.id,
            ..rel.clone()
        };
        assert_eq!(
            s.supersede_claim(&again, &reused_relation).await,
            Err(StoreError::Conflict)
        );
        after(vec![old.clone(), new.clone()]).await;
        assert_eq!(s.relations_touching(&[again.id]).await, Ok(vec![]));

        // Moving the same original again is allowed.
        let second_relation = Relation {
            id: RelationId::new(at2),
            from: again.id,
            ..rel.clone()
        };
        s.supersede_claim(&again, &second_relation).await.unwrap();
        after(vec![old.clone(), new.clone(), again.clone()]).await;

        // Deleting the message takes the new item and its relations with it.
        let at = t("2026-12-18T15:00:00Z");
        s.purge_message(m.id, at).await.unwrap();
        assert_eq!(s.claim(new.id).await, Ok(None));
        assert_eq!(s.claim(old.id).await, Ok(None));
        assert_eq!(
            s.search_text("transferência", SearchMode::Any, 10).await,
            Ok(vec![])
        );
        assert_eq!(
            s.relations_touching(&[old.id, new.id, again.id]).await,
            Ok(vec![])
        );
    })
}

fn conclude_claim_relates_an_item_to_itself<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração da ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let task = claim(&s, &m, "fazer a migração", vec![]);
        let other = Claim {
            id: ClaimId::new(t("2026-12-18T14:02:01Z")),
            text: "não é só migração".into(),
            ..task.clone()
        };
        s.commit_batch(&batch(&m, vec![task.clone(), other.clone()]))
            .await
            .unwrap();
        let at = t("2026-12-18T14:10:00Z");
        let rel = Relation {
            id: RelationId::new(at),
            kind: RelationKind::Concludes,
            from: task.id,
            to: task.id,
            message: m.id,
            created_at: at,
        };
        let ghost = ClaimId::new(t("2026-12-18T13:00:00Z"));
        let nothing = || async {
            assert_eq!(s.relations_touching(&[task.id, other.id]).await, Ok(vec![]));
        };

        // Unknown item: NotFound, even with Conflict causes together.
        let unknown = Relation {
            from: ghost,
            to: ghost,
            ..rel.clone()
        };
        assert_eq!(s.conclude_claim(&unknown).await, Err(StoreError::NotFound));
        let unknown_and_wrong = Relation {
            kind: RelationKind::Supersedes,
            from: task.id,
            to: ghost,
            ..rel.clone()
        };
        assert_eq!(
            s.conclude_claim(&unknown_and_wrong).await,
            Err(StoreError::NotFound)
        );
        nothing().await;

        // Conflict, each cause alone.
        for kind in [RelationKind::Supersedes, RelationKind::Relates] {
            let wrong_kind = Relation {
                kind,
                ..rel.clone()
            };
            assert_eq!(
                s.conclude_claim(&wrong_kind).await,
                Err(StoreError::Conflict)
            );
        }
        let two_items = Relation {
            from: other.id,
            ..rel.clone()
        };
        assert_eq!(
            s.conclude_claim(&two_items).await,
            Err(StoreError::Conflict)
        );
        nothing().await;

        // Stored and read back.
        s.conclude_claim(&rel).await.unwrap();
        assert_eq!(
            s.relations_touching(&[task.id]).await,
            Ok(vec![rel.clone()])
        );
        assert_eq!(s.relations_touching(&[other.id]).await, Ok(vec![]));

        // The same id twice: Conflict, nothing changes.
        assert_eq!(s.conclude_claim(&rel).await, Err(StoreError::Conflict));
        let reused = Relation {
            from: other.id,
            to: other.id,
            ..rel.clone()
        };
        assert_eq!(s.conclude_claim(&reused).await, Err(StoreError::Conflict));
        assert_eq!(
            s.relations_touching(&[task.id, other.id]).await,
            Ok(vec![rel.clone()])
        );

        // Deleting the note takes the relation with it.
        s.purge_message(m.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(s.relations_touching(&[task.id]).await, Ok(vec![]));
    })
}

/// Question `q` of a message with a pending item.
async fn asked_with_pending<S: Store>(s: &S) -> (Message, Question, Claim) {
    let m = msg(s, "remarcar a apresentação", "2026-12-18T14:02:00Z", vec![]);
    s.add_message(&m, &[]).await.unwrap();
    let q = question(&m, "qual apresentação?");
    let mut pending = claim(s, &m, "remarcar a apresentação", vec![]);
    pending.pending_on = Some(q.id);
    let mut b = batch(&m, vec![pending.clone()]);
    b.question = Some(q.clone());
    s.commit_batch(&b).await.unwrap();
    s.set_message_state(m.id, MessageState::AwaitingAnswer, m.sent_at)
        .await
        .unwrap();
    (m, q, pending)
}

fn resolve_question_uses_the_given_next_state<S: Store>(s: S) {
    block_on(async {
        let (m, q, _) = asked_with_pending(&s).await;
        // Answer with text and `next` = Structured: the adapter uses `next`, does not deduce it.
        s.resolve_question(
            q.id,
            Some("a da migração"),
            &[],
            MessageState::Structured,
            t("2026-12-18T14:05:00Z"),
        )
        .await
        .unwrap();
        assert_eq!(s.message_state(m.id).await, Ok(MessageState::Structured));
    })
}

fn resolve_question_validates_before_writing<S: Store>(s: S) {
    block_on(async {
        let (m, q, pending) = asked_with_pending(&s).await;
        let at = t("2026-12-18T14:05:00Z");
        let valid = [retraction(RetractionTarget::Claim(pending.id))];
        let unknown = QuestionId::new(t("2026-12-18T13:00:00Z"));
        assert_eq!(
            s.resolve_question(unknown, None, &valid, MessageState::Structured, at)
                .await,
            Err(StoreError::NotFound)
        );
        assert_eq!(s.retractions().await, Ok(vec![]));
        assert_eq!(s.open_questions().await, Ok(vec![q]));
        assert_eq!(
            s.message_state(m.id).await,
            Ok(MessageState::AwaitingAnswer)
        );
    })
}

fn follow_up_may_retract_a_relation_of_its_own_batch<S: Store>(s: S) {
    block_on(async {
        let (m, q, pending) = asked_with_pending(&s).await;
        s.resolve_question(
            q.id,
            Some("a da migração"),
            &[],
            MessageState::Waiting,
            t("2026-12-18T14:05:00Z"),
        )
        .await
        .unwrap();
        let at = t("2026-12-18T14:06:00Z");
        let mut done = claim(&s, &m, "remarcar a apresentação da migração", vec![]);
        done.id = ClaimId::new(at);
        let rel = Relation {
            id: RelationId::new(at),
            ..relation(RelationKind::Supersedes, done.id, pending.id, &m)
        };
        let mut follow = batch(&m, vec![done]);
        follow.relations = vec![rel.clone()];
        follow.retractions = vec![retraction(RetractionTarget::Relation(rel.id))];
        follow.answers = Some(q.id);
        assert_eq!(s.commit_batch(&follow).await, Ok(()));
        assert_eq!(s.retractions().await, Ok(follow.retractions));
        assert_eq!(s.relations_touching(&[pending.id]).await, Ok(vec![rel]));
    })
}

fn follow_up_without_pending_items_may_have_no_claims<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "a migração começou", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let q = question(&m, "quer lembrar do prazo?");
        let fact = claim(&s, &m, "a migração começou", vec![]);
        let mut first = batch(&m, vec![fact.clone()]);
        first.question = Some(q.clone());
        first.next = MessageState::AwaitingAnswer;
        s.commit_batch(&first).await.unwrap();
        s.resolve_question(
            q.id,
            Some("não é só migração"),
            &[],
            MessageState::Waiting,
            t("2026-12-18T14:05:00Z"),
        )
        .await
        .unwrap();
        let mut follow = batch(&m, vec![]);
        follow.answers = Some(q.id);
        follow.at = t("2026-12-18T14:06:00Z");
        assert_eq!(s.commit_batch(&follow).await, Ok(()));
        assert_eq!(s.message_state(m.id).await, Ok(MessageState::Structured));
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![fact]));
        let asked = s.questions_of_message(m.id).await.unwrap();
        assert_eq!(
            asked[0].resolution,
            Some(Resolution::Answered {
                text: "não é só migração".into(),
                followed_up: true,
                at: t("2026-12-18T14:05:00Z"),
            })
        );
        assert_eq!(s.oldest_waiting().await, Ok(None));
    })
}

fn add_message_needs_the_bytes_of_a_new_attachment<S: Store>(s: S) {
    block_on(async {
        // Cited attachment with no bytes and never stored: NotFound, nothing stored.
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![png("sem-bytes")]);
        assert_eq!(s.add_message(&m, &[]).await, Err(StoreError::NotFound));
        assert_eq!(s.message(m.id).await, Err(StoreError::NotFound));
        assert_eq!(s.attachment("sem-bytes").await, Err(StoreError::NotFound));
        assert_eq!(s.oldest_waiting().await, Ok(None));

        // Already stored by another message: it does not need to come again.
        let first = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![png("ab12")]);
        s.add_message(&first, &[(png("ab12"), vec![7])])
            .await
            .unwrap();
        let second = msg(&s, "migração", "2026-12-18T14:04:00Z", vec![png("ab12")]);
        s.add_message(&second, &[]).await.unwrap();
        assert_eq!(s.message(second.id).await, Ok(second));
    })
}

fn commit_batch_rejects_ids_repeated_in_the_batch<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "migração do banco", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let topic = entity(EntityKind::Topic, "banco");
        let c = claim(&s, &m, "migração do banco", vec![topic.id]);
        let twin = Claim {
            text: "ação repetida".into(),
            ..c.clone()
        };
        let mut other = claim(&s, &m, "não é só", vec![]);
        other.id = ClaimId::new(t("2026-12-18T14:02:01Z"));
        let nothing_written = || async {
            assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
            assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
            assert_eq!(s.relations_touching(&[c.id, other.id]).await, Ok(vec![]));
            assert_eq!(
                s.search_text("migração", SearchMode::Any, 10).await,
                Ok(vec![])
            );
        };

        let mut b = batch(&m, vec![c.clone(), twin]);
        b.new_entities = vec![topic.clone()];
        assert_eq!(s.commit_batch(&b).await, Err(StoreError::Conflict));
        nothing_written().await;

        let r = relation(RelationKind::Relates, c.id, other.id, &m);
        let mut b = batch(&m, vec![c.clone(), other.clone()]);
        b.new_entities = vec![topic.clone()];
        b.relations = vec![r.clone(), r.clone()];
        assert_eq!(s.commit_batch(&b).await, Err(StoreError::Conflict));
        nothing_written().await;

        b.relations = vec![r];
        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 2);
    })
}

/// People and topics that only the deleted message cited go away with it; projects stay.
fn purge_removes_people_and_topics_only_that_message_produced<S: Store>(s: S) {
    block_on(async {
        let maria = entity(EntityKind::Person, "Maria");
        let joao = entity(EntityKind::Person, "João");
        let ana = entity(EntityKind::Person, "Ana");
        let topic = entity(EntityKind::Topic, "migração");
        let notas = entity(EntityKind::Project, "notas");
        for e in [&maria, &joao, &ana, &topic, &notas] {
            s.add_entity(e).await.unwrap();
        }
        // Ana was merged into João; only the deleted message cites Ana.
        s.merge_entities(ana.id, joao.id, t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        let m1 = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        let c1 = claim(
            &s,
            &m1,
            "ação da Maria",
            vec![maria.id, joao.id, ana.id, topic.id, notas.id],
        );
        let c2 = claim(&s, &m2, "não é só do João", vec![joao.id]);
        for (m, c) in [(&m1, &c1), (&m2, &c2)] {
            s.add_message(m, &[]).await.unwrap();
            s.commit_batch(&batch(m, vec![c.clone()])).await.unwrap();
        }

        s.purge_message(m1.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(s.entities(EntityKind::Person).await, Ok(vec![joao.clone()]));
        assert_eq!(
            s.entity_by_name(EntityKind::Person, "maria").await,
            Ok(None)
        );
        assert_eq!(s.entity_by_name(EntityKind::Person, "ana").await, Ok(None));
        assert_eq!(s.entity(maria.id).await, Ok(None));
        assert_eq!(s.entity(ana.id).await, Ok(None));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
        assert_eq!(s.entities(EntityKind::Project).await, Ok(vec![notas]));
        assert_eq!(
            s.entity_by_name(EntityKind::Person, "JOÃO").await,
            Ok(Some(joao.clone()))
        );
        assert_eq!(s.claims_of_entity(joao.id).await, Ok(vec![c2]));
        // The freed name can be used again.
        let again = Entity {
            id: EntityId::new(t("2026-12-18T15:01:00Z")),
            ..maria
        };
        s.add_entity(&again).await.unwrap();
    })
}

fn purge_removes_issues_and_prs_only_that_message_cited<S: Store>(s: S) {
    block_on(async {
        let issue = entity(EntityKind::Issue, "acme/site#12");
        let pr = entity(EntityKind::PullRequest, "acme/site#15");
        let kept = entity(EntityKind::Issue, "acme/api-de-notas#3");
        for e in [&issue, &pr, &kept] {
            s.add_entity(e).await.unwrap();
        }
        let m1 = msg(&s, "migração da ação", "2026-12-18T14:02:00Z", vec![]);
        let m2 = msg(&s, "não é só", "2026-12-18T14:03:00Z", vec![]);
        let c1 = claim(&s, &m1, "migração da ação", vec![issue.id, pr.id, kept.id]);
        let c2 = claim(&s, &m2, "não é só a #3", vec![kept.id]);
        for (m, c) in [(&m1, &c1), (&m2, &c2)] {
            s.add_message(m, &[]).await.unwrap();
            s.commit_batch(&batch(m, vec![c.clone()])).await.unwrap();
        }

        s.purge_message(m1.id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(s.entity(issue.id).await, Ok(None));
        assert_eq!(s.entity(pr.id).await, Ok(None));
        assert_eq!(s.entities(EntityKind::Issue).await, Ok(vec![kept]));
        assert_eq!(s.entities(EntityKind::PullRequest).await, Ok(vec![]));
        // The freed name can be cited again.
        let again = Entity {
            id: EntityId::new(t("2026-12-18T15:01:00Z")),
            ..issue
        };
        s.add_entity(&again).await.unwrap();
    })
}

/// For each person, a message that cites only them; returns (messages, items) in the given order.
async fn cited_once<S: Store>(s: &S, people: &[&Entity]) -> (Vec<Message>, Vec<Claim>) {
    let (mut ms, mut cs) = (vec![], vec![]);
    for (i, p) in people.iter().enumerate() {
        let sent = format!("2026-12-18T14:1{i}:00Z");
        let m = msg(s, &format!("ação {i}"), &sent, vec![]);
        let c = claim(s, &m, &format!("não é só {}", p.name), vec![p.id]);
        s.add_message(&m, &[]).await.unwrap();
        s.commit_batch(&batch(&m, vec![c.clone()])).await.unwrap();
        ms.push(m);
        cs.push(c);
    }
    (ms, cs)
}

fn sorted_ids(v: Vec<Claim>) -> Vec<ClaimId> {
    let mut ids: Vec<ClaimId> = v.into_iter().map(|c| c.id).collect();
    ids.sort();
    ids
}

/// Mari→Maria, Mah→Maria, Maria→Chefe; deleting Maria's only message does not undo the merge: Mari
/// and Mah now point to Chefe.
fn purge_re_points_merges_through_a_deleted_person<S: Store>(s: S) {
    block_on(async {
        let [maria, mari, mah, chefe] =
            ["Maria", "Mari", "Mah", "Chefe"].map(|n| entity(EntityKind::Person, n));
        for e in [&maria, &mari, &mah, &chefe] {
            s.add_entity(e).await.unwrap();
        }
        for (from, into, at) in [
            (&mari, &maria, "2026-12-18T14:01:00Z"),
            (&mah, &maria, "2026-12-18T14:02:00Z"),
            (&maria, &chefe, "2026-12-18T14:03:00Z"),
        ] {
            s.merge_entities(from.id, into.id, t(at)).await.unwrap();
        }
        let (ms, cs) = cited_once(&s, &[&maria, &mari, &mah, &chefe]).await;
        assert_eq!(s.claims_of_entity(chefe.id).await.unwrap().len(), 4);

        s.purge_message(ms[0].id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.entities(EntityKind::Person).await,
            Ok(vec![chefe.clone()])
        );
        assert_eq!(
            sorted_ids(s.claims_of_entity(chefe.id).await.unwrap()),
            sorted_ids(cs[1..].to_vec())
        );
        assert_eq!(
            s.entity_by_name(EntityKind::Person, "Maria").await,
            Ok(None)
        );
        for name in ["mari", "MAH", "chefe"] {
            assert_eq!(
                s.entity_by_name(EntityKind::Person, name).await,
                Ok(Some(chefe.clone())),
                "{name}"
            );
        }
    })
}

/// Mari→Maria (oldest), Mah→Maria; the deleted Maria was the root: Mari becomes the root and Mah
/// now points to it.
fn purge_promotes_the_oldest_source_of_a_deleted_root<S: Store>(s: S) {
    block_on(async {
        let [maria, mari, mah] = ["Maria", "Mari", "Mah"].map(|n| entity(EntityKind::Person, n));
        for e in [&maria, &mari, &mah] {
            s.add_entity(e).await.unwrap();
        }
        s.merge_entities(mari.id, maria.id, t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        s.merge_entities(mah.id, maria.id, t("2026-12-18T14:02:00Z"))
            .await
            .unwrap();
        let (ms, cs) = cited_once(&s, &[&maria, &mari, &mah]).await;

        s.purge_message(ms[0].id, t("2026-12-18T15:00:00Z"))
            .await
            .unwrap();
        assert_eq!(s.entities(EntityKind::Person).await, Ok(vec![mari.clone()]));
        assert_eq!(
            sorted_ids(s.claims_of_entity(mari.id).await.unwrap()),
            sorted_ids(cs[1..].to_vec())
        );
        assert_eq!(
            s.entity_by_name(EntityKind::Person, "Maria").await,
            Ok(None)
        );
        assert_eq!(
            s.entity_by_name(EntityKind::Person, "mah").await,
            Ok(Some(mari))
        );
    })
}

/// New entity that no item of the batch cites: Conflict, nothing stored.
fn commit_batch_rejects_a_new_entity_no_claim_cites<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "ação", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let cited = entity(EntityKind::Topic, "migração");
        let loose = entity(EntityKind::Person, "Joana");
        let mut b = batch(&m, vec![claim(&s, &m, "migração", vec![cited.id])]);
        b.new_entities = vec![cited.clone(), loose];
        assert_eq!(s.commit_batch(&b).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
        assert_eq!(s.entities(EntityKind::Person).await, Ok(vec![]));
        b.new_entities = vec![cited.clone()];
        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![cited]));
    })
}

/// «Excluídos» reads only existing ports: a note with two items, one moved by hand and deleted
/// (`delete_item`), is listed as that single item, once, and `restore_item` empties the list.
fn deleted_lists_a_moved_and_deleted_item_once<S: Store>(s: S) {
    use crate::deleted::Deleted;
    use crate::ports::Clock;
    use crate::testing::FixedClock;
    use crate::usecases::{delete_item, deleted, move_claim, restore_item};
    block_on(async {
        let clock = FixedClock::at("2026-12-18T14:05:00Z");
        let from = entity(EntityKind::Project, "migração");
        let to = Entity {
            id: EntityId::new(t("2026-12-18T14:00:01Z")),
            ..entity(EntityKind::Project, "água viva")
        };
        s.add_entity(&from).await.unwrap();
        s.add_entity(&to).await.unwrap();
        let m = msg(&s, "ação e relatório", "2026-12-18T14:01:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let a = claim(&s, &m, "não é só a ação", vec![from.id]);
        let b = Claim {
            id: ClaimId::new(t("2026-12-18T14:01:01Z")),
            ..claim(&s, &m, "relatório da migração", vec![from.id])
        };
        s.commit_batch(&batch(&m, vec![a.clone(), b]))
            .await
            .unwrap();
        let copy = move_claim(&s, &clock, a.id, from.id, to.id).await.unwrap();
        clock.advance(60);
        delete_item(&s, &clock, copy).await.unwrap();
        let listed = deleted(&s).await.unwrap();
        assert_eq!(listed.len(), 1, "{listed:?}");
        let Deleted::Item(item) = &listed[0] else {
            panic!("a single item: {listed:?}");
        };
        assert_eq!(item.line.claim.id, copy);
        assert_eq!(item.line.projects, ["água viva"]);
        assert_eq!(item.at, clock.now());
        clock.advance(60);
        restore_item(&s, &clock, copy).await.unwrap();
        assert_eq!(deleted(&s).await.unwrap(), vec![]);
    });
}
