use crate::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId, RetractionId};
use crate::model::{
    AttachmentRef, Author, Claim, ClaimKind, Entity, EntityKind, Message, MessageState, Question,
    Relation, RelationKind, Retraction, RetractionTarget, StructureFailure,
};
use crate::ports::{AskedQuestion, Resolution, Store, StoreError, StructureBatch};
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
    commit_batch_can_replace_pending_claims(make());
    entity_lookup_ignores_case_and_follows_merges(make());
    claims_of_entity_includes_merged_ones(make());
    claim_with_two_projects_shows_in_both(make());
    search_finds_by_word_and_by_accentless_word(make());
    search_survives_fts_syntax(make());
    purge_removes_message_claims_relations_and_search(make());
    questions_stay_open_until_resolved(make());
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
        retractions: vec![],
        answers: None,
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
        // Sem registro de estado, a mensagem está esperando.
        assert_eq!(s.message_state(m.id).await, Ok(MessageState::Waiting));
        assert_eq!(s.oldest_waiting().await, Ok(Some(m.clone())));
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
        // Instante mais antigo gravado depois não vence.
        s.set_message_state(m.id, MessageState::Waiting, t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        assert_eq!(s.message_state(m.id).await, Ok(MessageState::Structured));
        // Empate no instante: vence o gravado por último.
        let cancelled = MessageState::Unstructured(StructureFailure::Cancelled);
        s.set_message_state(m.id, cancelled, t("2026-12-18T14:04:00Z"))
            .await
            .unwrap();
        assert_eq!(s.message_state(m.id).await, Ok(cancelled));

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
        // Ids fora da ordem de envio: a ordem vem de sent_at, não do id.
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
        let nothing_written = || async {
            assert_eq!(s.claims_of_message(m.id).await, Ok(vec![]));
            assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![]));
            assert_eq!(s.open_questions().await, Ok(vec![]));
        };

        // Relação para item inexistente.
        let mut bad = b.clone();
        let ghost = ClaimId::new(t("2026-12-18T13:00:00Z"));
        bad.relations = vec![relation(RelationKind::Relates, c.id, ghost, &m)];
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        nothing_written().await;

        // Retratação de algo que não existe.
        let mut bad = b.clone();
        bad.retractions = vec![retraction(RetractionTarget::Claim(ghost))];
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        nothing_written().await;
        assert_eq!(s.retractions().await, Ok(vec![]));

        // Item marcado com entidade inexistente.
        let mut bad = b.clone();
        bad.claims[0]
            .entities
            .push(EntityId::new(t("2026-12-18T13:00:00Z")));
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        nothing_written().await;

        // Item de outra mensagem.
        let other = msg(&s, "outra", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&other, &[]).await.unwrap();
        let mut bad = b.clone();
        bad.claims.push(claim(&s, &other, "outra", vec![]));
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        nothing_written().await;

        // Entidade "nova" que já existe, pelo id ou pelo tipo e nome.
        for dup in [notas.clone(), entity(EntityKind::Project, "NOTAS")] {
            let mut bad = b.clone();
            bad.new_entities.push(dup);
            assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
            nothing_written().await;
        }

        // Mensagem inexistente.
        let ghost_msg = msg(&s, "fantasma", "2026-12-18T14:04:00Z", vec![]);
        assert_eq!(
            s.commit_batch(&batch(&ghost_msg, vec![])).await,
            Err(StoreError::NotFound)
        );

        s.commit_batch(&b).await.unwrap();
        assert_eq!(s.claims_of_message(m.id).await, Ok(vec![c]));
        assert_eq!(s.entities(EntityKind::Topic).await, Ok(vec![topic]));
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

        // Trazer retratações não abre a porta: só o lote que completa uma pergunta respondida.
        let mut with_retraction = again.clone();
        with_retraction.retractions = vec![retraction(RetractionTarget::Claim(b.claims[0].id))];
        assert_eq!(
            s.commit_batch(&with_retraction).await,
            Err(StoreError::Conflict)
        );
        // Pergunta ainda aberta não pode ser completada.
        let mut early = with_retraction.clone();
        early.answers = Some(q.id);
        assert_eq!(s.commit_batch(&early).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 1);
        assert_eq!(s.retractions().await, Ok(vec![]));

        // Mensagem que só gerou pergunta também já foi estruturada.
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

        let mut done = claim(&s, &m, "remarcar a apresentação da migração", vec![]);
        done.id = ClaimId::new(t("2026-12-18T14:05:00Z"));
        done.created_at = t("2026-12-18T14:05:00Z");
        let mut follow = batch(&m, vec![done.clone()]);
        follow.retractions = vec![retraction(RetractionTarget::Claim(pending.id))];
        follow.answers = Some(q.id);
        let untouched = || async {
            assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 2);
            assert_eq!(s.retractions().await, Ok(vec![]));
        };

        // Pergunta inexistente.
        let mut bad = follow.clone();
        bad.answers = Some(QuestionId::new(t("2026-12-18T13:00:00Z")));
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::NotFound));
        untouched().await;

        // Pergunta de outra mensagem, mesmo respondida.
        let other = msg(&s, "outra ação", "2026-12-18T14:03:00Z", vec![]);
        s.add_message(&other, &[]).await.unwrap();
        let other_q = question(&other, "de quem?");
        let mut ob = batch(&other, vec![]);
        ob.question = Some(other_q.clone());
        s.commit_batch(&ob).await.unwrap();
        let at = t("2026-12-18T14:04:00Z");
        s.resolve_question(other_q.id, Some("da Maria"), at)
            .await
            .unwrap();
        let mut bad = follow.clone();
        bad.answers = Some(other_q.id);
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        untouched().await;

        // Descartada não se completa.
        let dropped = msg(&s, "não é só isso", "2026-12-18T14:03:30Z", vec![]);
        s.add_message(&dropped, &[]).await.unwrap();
        let dropped_q = question(&dropped, "qual?");
        let mut db = batch(&dropped, vec![]);
        db.question = Some(dropped_q.clone());
        s.commit_batch(&db).await.unwrap();
        s.resolve_question(dropped_q.id, None, at).await.unwrap();
        let mut bad = batch(&dropped, vec![claim(&s, &dropped, "não é só isso", vec![])]);
        bad.answers = Some(dropped_q.id);
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(dropped.id).await, Ok(vec![]));

        s.resolve_question(q.id, Some("a da migração"), at)
            .await
            .unwrap();
        let answered = |followed_up| {
            Ok(vec![AskedQuestion {
                question: q.clone(),
                resolution: Some(Resolution::Answered {
                    text: "a da migração".into(),
                    followed_up,
                }),
            }])
        };
        assert_eq!(s.questions_of_message(m.id).await, answered(false));

        // Id de retratação repetido no lote: tudo ou nada.
        let mut bad = follow.clone();
        bad.retractions.push(bad.retractions[0].clone());
        assert_eq!(s.commit_batch(&bad).await, Err(StoreError::Conflict));
        untouched().await;
        assert_eq!(s.questions_of_message(m.id).await, answered(false));

        s.commit_batch(&follow).await.unwrap();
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
                "remarcar a apresentação",
                "remarcar a apresentação da migração"
            ]
        );
        assert_eq!(s.retractions().await, Ok(follow.retractions.clone()));
        assert_eq!(s.questions_of_message(m.id).await, answered(true));
        assert_eq!(s.questions_of_message(other.id).await.unwrap().len(), 1);

        // A mesma pergunta só se completa uma vez.
        let mut again = batch(&m, vec![claim(&s, &m, "de novo", vec![])]);
        again.answers = Some(q.id);
        assert_eq!(s.commit_batch(&again).await, Err(StoreError::Conflict));
        assert_eq!(s.claims_of_message(m.id).await.unwrap().len(), 3);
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

        // Fusão transitiva.
        let ibid = entity(EntityKind::Project, "ibid");
        s.add_entity(&ibid).await.unwrap();
        s.merge_entities(notas.id, ibid.id, t("2026-12-18T14:06:00Z"))
            .await
            .unwrap();
        assert_eq!(
            s.entity_by_name(EntityKind::Project, "nota").await,
            Ok(Some(ibid.clone()))
        );

        // Fusão que fecharia um ciclo, ou de uma entidade nela mesma: Conflict.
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
        // Entidade fundida em outra sai da lista.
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

/// Regra da busca para todo adaptador: palavras de letras e dígitos, cada uma
/// como prefixo, unidas por OU, sem caixa e sem acento, só no texto dos itens.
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
            assert_eq!(s.search_text(q, 10).await, Ok(vec![c.clone()]), "{q}");
        }
        assert_eq!(s.search_text("inexistente", 10).await, Ok(vec![]));
        assert_eq!(s.search_text("urgente", 10).await, Ok(vec![]));
        assert_eq!(s.search_text("migração", 0).await, Ok(vec![]));
        assert_eq!(s.search_text("banco", 10).await.unwrap().len(), 2);
        assert_eq!(s.search_text("banco", 1).await.unwrap().len(), 1);
    })
}

fn search_survives_fts_syntax<S: Store>(s: S) {
    block_on(async {
        let m = msg(&s, "c++ e #notas", "2026-12-18T14:02:00Z", vec![]);
        s.add_message(&m, &[]).await.unwrap();
        let cpp = claim(&s, &m, "usar c++ \"sempre\"", vec![]);
        let mut tagged = claim(&s, &m, "#notas do dia", vec![]);
        tagged.id = ClaimId::new(t("2026-12-18T14:02:01Z"));
        s.commit_batch(&batch(&m, vec![cpp.clone(), tagged.clone()]))
            .await
            .unwrap();
        for q in ["\"", "*", "-", "", "   "] {
            assert_eq!(s.search_text(q, 10).await, Ok(vec![]), "{q:?}");
        }
        assert_eq!(s.search_text("#notas", 10).await, Ok(vec![tagged]));
        assert_eq!(s.search_text("c++", 10).await, Ok(vec![cpp]));
        for q in ["NEAR(", "a AND", "ação:", "sempre\"", "OR", "^c"] {
            assert!(s.search_text(q, 10).await.is_ok(), "{q:?}");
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
        s.add_retractions(&[
            of_c1.clone(),
            of_r.clone(),
            undo_of_c1.clone(),
            keep.clone(),
        ])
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
        assert_eq!(s.search_text("migração", 10).await, Ok(vec![c2.clone()]));
        assert_eq!(s.attachment(&own.sha256).await, Err(StoreError::NotFound));
        assert_eq!(s.attachment(&shared.sha256).await, Ok(vec![1]));
        assert_eq!(s.message(m2.id).await, Ok(m2.clone()));
        assert_eq!(s.claims_of_message(m2.id).await, Ok(vec![c2]));

        // Agora o anexo compartilhado ficou órfão.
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
        // Gravadas fora de ordem: a mais antiga vem primeiro.
        for (m, q) in [(&m2, &q2), (&m1, &q1)] {
            s.add_message(m, &[]).await.unwrap();
            let mut b = batch(m, vec![]);
            b.question = Some(q.clone());
            s.commit_batch(&b).await.unwrap();
        }
        assert_eq!(s.open_questions().await, Ok(vec![q1.clone(), q2.clone()]));

        let at = t("2026-12-18T14:05:00Z");
        s.resolve_question(q1.id, Some("muda só em api"), at)
            .await
            .unwrap();
        assert_eq!(s.open_questions().await, Ok(vec![q2.clone()]));
        assert_eq!(
            s.resolve_question(q1.id, None, at).await,
            Err(StoreError::Conflict)
        );
        assert_eq!(
            s.resolve_question(QuestionId::new(at), None, at).await,
            Err(StoreError::NotFound)
        );
        s.resolve_question(q2.id, None, at).await.unwrap();
        assert_eq!(s.open_questions().await, Ok(vec![]));
        assert_eq!(s.question(q1.id).await, Ok(q1.clone()));
        assert_eq!(
            s.questions_of_message(m1.id).await,
            Ok(vec![AskedQuestion {
                question: q1,
                resolution: Some(Resolution::Answered {
                    text: "muda só em api".into(),
                    followed_up: false
                })
            }])
        );
        assert_eq!(
            s.questions_of_message(m2.id).await,
            Ok(vec![AskedQuestion {
                question: q2,
                resolution: Some(Resolution::Dismissed)
            }])
        );
        let unknown = MessageId::new(t("2026-12-18T15:00:00Z"));
        assert_eq!(s.questions_of_message(unknown).await, Ok(vec![]));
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
        s.add_retractions(&[first.clone(), undo.clone()])
            .await
            .unwrap();
        let sorted = |mut v: Vec<Retraction>| {
            v.sort_by_key(|r| r.at);
            v
        };
        assert_eq!(
            sorted(s.retractions().await.unwrap()),
            vec![first.clone(), undo.clone()]
        );

        // Tudo ou nada: um id repetido (já gravado ou dentro do lote) recusa o lote inteiro.
        let fresh = Retraction {
            id: RetractionId::new(t("2026-12-18T14:04:00Z")),
            target: RetractionTarget::Retraction(undo.id),
            at: t("2026-12-18T14:04:00Z"),
        };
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
        // Instante mais antigo gravado depois não vence.
        s.set_setting("provider", "antigo", t("2026-12-18T14:01:00Z"))
            .await
            .unwrap();
        assert_eq!(s.setting("provider").await, Ok(Some("codex".into())));
        // Empate no instante: vence o gravado por último.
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
    })
}
