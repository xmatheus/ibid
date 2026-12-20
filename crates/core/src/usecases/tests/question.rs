use super::*;

#[test]
fn answering_completes_the_pending_claim() {
    let (store, clock) = setup();
    let completed = one_claim("task", "Remarcar a apresentação da migração do banco", None);
    let model = replying(&[Ok(QUESTION), Ok(&completed)]);
    let id = send(
        &store,
        &clock,
        "A reunião mudou, preciso remarcar a apresentação",
    );
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected a question");
    };

    clock.advance(60);
    block_on(answer(&store, &clock, q, "Migração do banco")).unwrap();
    assert_eq!(state(&store, id), MessageState::Waiting);
    assert_eq!(
        block_on(answer(&store, &clock, q, "outra")),
        Err(StoreError::Conflict)
    );

    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(
        matches!(outcome, StructureOutcome::Stored { message, ref claims, question: None } if message == id && claims.len() == 1),
        "{outcome:?}"
    );
    assert!(
        model.calls()[1].ends_with(
            "Pergunta feita: Qual apresentação você quer remarcar?\nResposta do usuário: Migração do banco"
        ),
        "{}",
        model.calls()[1]
    );
    // The model knows what is already saved and what it needs to rewrite.
    assert!(
        model.calls()[1].contains(
            "\n\nItens já gravados desta mensagem (não repita):\n- [fact] A reunião mudou de dia\n\nItens pendentes desta pergunta (reescreva com a resposta):\n- [task] Remarcar a apresentação\n\nPergunta feita:"
        ),
        "{}",
        model.calls()[1]
    );
    assert!(!model.calls()[0].contains("\nItens já gravados desta mensagem (não repita):\n"));
    let st = standing_by_text(&store, id);
    assert_eq!(st.len(), 3);
    assert_eq!(st["A reunião mudou de dia"], Standing::Current);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
    assert_eq!(
        st["Remarcar a apresentação da migração do banco"],
        Standing::Current
    );
    assert_eq!(state(&store, id), MessageState::Structured);
    assert_eq!(block_on(store.open_questions()).unwrap(), vec![]);
    // Whoever completed the answer is the author of the pending item's retraction.
    let rs = block_on(store.retractions()).unwrap();
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].author, fake_author());
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Nothing)
    );
}

#[test]
fn dismissing_drops_only_the_pending_claim() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let id = send(
        &store,
        &clock,
        "A reunião mudou, preciso remarcar a apresentação",
    );
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected a question");
    };

    clock.advance(60);
    block_on(dismiss(&store, &clock, q)).unwrap();
    let st = standing_by_text(&store, id);
    assert_eq!(st["A reunião mudou de dia"], Standing::Current);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
    let rs = block_on(store.retractions()).unwrap();
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].author, Author::User);
    assert_eq!(state(&store, id), MessageState::Structured);
    assert_eq!(block_on(store.open_questions()).unwrap(), vec![]);

    assert_eq!(
        block_on(dismiss(&store, &clock, q)),
        Err(StoreError::Conflict)
    );
    assert_eq!(
        block_on(answer(&store, &clock, q, "tarde demais")),
        Err(StoreError::Conflict)
    );
    let unknown = QuestionId::new(clock.now());
    assert_eq!(
        block_on(dismiss(&store, &clock, unknown)),
        Err(StoreError::NotFound)
    );
    assert_eq!(
        block_on(answer(&store, &clock, unknown, "não é só")),
        Err(StoreError::NotFound)
    );
    assert_eq!(block_on(store.retractions()).unwrap().len(), 1);
}

#[test]
fn resolved_question_without_claims_does_not_leave_the_message_stuck() {
    let (store, clock) = setup();
    let only_question = r#"{"claims":[],"relations":[],"question":{"text":"De qual projeto é a migração?","options":["notas","ibid"]}}"#;
    let completed = one_claim("fact", "Migração adiada", Some("notas"));
    let model = replying(&[
        Ok(only_question),
        Ok(only_question),
        Ok(only_question),
        Ok(&completed),
        Ok(only_question),
    ]);
    let ask = |id| {
        let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
        let StructureOutcome::Stored {
            message,
            claims,
            question: Some(q),
        } = outcome
        else {
            panic!("expected only a question: {outcome:?}");
        };
        assert_eq!((message, claims), (id, vec![]));
        q
    };
    // Goes back to Waiting (e.g. a repeated run after a crash) and organizes again.
    let replay = |id| {
        clock.advance(1);
        block_on(store.set_message_state(id, MessageState::Waiting, clock.now())).unwrap();
        assert_eq!(
            block_on(structure_next(&store, &model, &clock)),
            Ok(StructureOutcome::Nothing)
        );
        assert_eq!(state(&store, id), MessageState::Structured);
        assert_eq!(
            block_on(structure_next(&store, &model, &clock)),
            Ok(StructureOutcome::Nothing)
        );
    };

    // Dropped.
    let dropped = send(&store, &clock, "migração adiada");
    let q = ask(dropped);
    block_on(dismiss(&store, &clock, q)).unwrap();
    replay(dropped);

    // Answered and completed.
    let answered = send(&store, &clock, "migração adiada de novo");
    let q = ask(answered);
    block_on(answer(&store, &clock, q, "notas")).unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { ref claims, .. } if claims.len() == 1));
    assert_eq!(state(&store, answered), MessageState::Structured);
    replay(answered);
    assert_eq!(model.calls().len(), 5);
}

#[test]
fn answer_and_dismiss_move_the_message_in_the_same_write() {
    let (store, clock) = setup();
    let store = SpyStore::over(store);
    let model = replying(&[Ok(QUESTION), Ok(QUESTION)]);
    let (answered, q1) = asked(&store, &clock, &model);
    let (dropped, q2) = asked(&store, &clock, &model);
    // From here on, a separate state write would fail.
    store
        .state_writes_fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    clock.advance(60);
    block_on(answer(&store, &clock, q1, "Migração do banco")).unwrap();
    block_on(dismiss(&store, &clock, q2)).unwrap();
    let state = |id| block_on(store.message_state(id)).unwrap();
    assert_eq!(state(answered), MessageState::Waiting);
    assert_eq!(state(dropped), MessageState::Structured);
    assert_eq!(
        standing_by_text(&store, dropped)["Remarcar a apresentação"],
        Standing::Retracted
    );
}

#[test]
fn follow_up_can_ask_again() {
    let (store, clock) = setup();
    let again = r#"{"claims":[{"label":"c1","kind":"task","text":"Remarcar a apresentação da migração","entities":[],"due":null,"needs_answer":true}],"relations":[],"question":{"text":"Para que dia?","options":["segunda","terça"]}}"#;
    let last = one_claim(
        "task",
        "Remarcar a apresentação da migração para terça",
        None,
    );
    let model = replying(&[Ok(QUESTION), Ok(again), Ok(&last)]);
    let (id, q1) = asked(&store, &clock, &model);

    clock.advance(60);
    block_on(answer(&store, &clock, q1, "Migração do banco")).unwrap();
    let StructureOutcome::Stored {
        question: Some(q2), ..
    } = block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected the second question");
    };
    assert_ne!(q1, q2);
    assert_eq!(state(&store, id), MessageState::AwaitingAnswer);
    let open: Vec<_> = block_on(store.open_questions())
        .unwrap()
        .iter()
        .map(|q| q.id)
        .collect();
    assert_eq!(open, vec![q2]);
    let st = standing_by_text(&store, id);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
    assert_eq!(
        st["Remarcar a apresentação da migração"],
        Standing::Pending(q2)
    );

    clock.advance(60);
    block_on(answer(&store, &clock, q2, "terça")).unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(
        matches!(outcome, StructureOutcome::Stored { question: None, .. }),
        "{outcome:?}"
    );
    assert!(
        model.calls()[2].ends_with("Pergunta feita: Para que dia?\nResposta do usuário: terça")
    );
    let st = standing_by_text(&store, id);
    assert_eq!(st["A reunião mudou de dia"], Standing::Current);
    assert_eq!(
        st["Remarcar a apresentação da migração"],
        Standing::Retracted
    );
    assert_eq!(
        st["Remarcar a apresentação da migração para terça"],
        Standing::Current
    );
    assert_eq!(state(&store, id), MessageState::Structured);
    assert_eq!(block_on(store.open_questions()).unwrap(), vec![]);
}

#[test]
fn an_empty_follow_up_fails_and_keeps_the_pending_item() {
    let (store, clock) = setup();
    let completed = one_claim("task", "Remarcar a apresentação da migração do banco", None);
    let model = replying(&[Ok(QUESTION), Ok(EMPTY), Ok(&completed)]);
    let id = send(
        &store,
        &clock,
        "A reunião mudou, preciso remarcar a apresentação",
    );
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected a question");
    };
    clock.advance(60);
    block_on(answer(&store, &clock, q, "Migração do banco")).unwrap();

    // Model reply with no item at all: nothing is retracted, the answer stays saved.
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse,
            detail: None
        })
    );
    assert_eq!(
        state(&store, id),
        MessageState::Unstructured(StructureFailure::InvalidResponse)
    );
    let st = standing_by_text(&store, id);
    assert!(
        matches!(st["Remarcar a apresentação"], Standing::Pending(_)),
        "{st:?}"
    );

    clock.advance(60);
    block_on(retry(&store, &clock, id)).unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(
        matches!(outcome, StructureOutcome::Stored { .. }),
        "{outcome:?}"
    );
    let st = standing_by_text(&store, id);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
    assert_eq!(
        st["Remarcar a apresentação da migração do banco"],
        Standing::Current
    );
}

#[test]
fn a_follow_up_with_only_a_new_question_fails_and_keeps_the_pending_item() {
    let (store, clock) = setup();
    let only_question = r#"{"claims":[],"relations":[],"question":{"text":"Para que dia?","options":["segunda","terça"]}}"#;
    let completed = one_claim("task", "Remarcar a apresentação da migração do banco", None);
    let model = replying(&[Ok(QUESTION), Ok(only_question), Ok(&completed)]);
    let (id, q) = asked(&store, &clock, &model);
    clock.advance(60);
    block_on(answer(&store, &clock, q, "Migração do banco")).unwrap();

    // With no item at all, the new question is not enough: nothing is retracted, nothing is asked.
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse,
            detail: None
        })
    );
    assert!(block_on(store.open_questions()).unwrap().is_empty());
    let st = standing_by_text(&store, id);
    assert_eq!(st["Remarcar a apresentação"], Standing::Pending(q));

    clock.advance(60);
    block_on(retry(&store, &clock, id)).unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(
        matches!(outcome, StructureOutcome::Stored { question: None, .. }),
        "{outcome:?}"
    );
    let st = standing_by_text(&store, id);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
    assert_eq!(state(&store, id), MessageState::Structured);
}

#[test]
fn a_question_with_nothing_pending_ends_organized_after_an_empty_follow_up() {
    let (store, clock) = setup();
    let fact_and_question = r#"{"claims":[{"label":"c1","kind":"fact","text":"A migração começou","entities":[],"due":null,"needs_answer":false}],"relations":[],"question":{"text":"Quer lembrar do prazo?","options":["sim","não"]}}"#;
    let model = replying(&[Ok(fact_and_question), Ok(EMPTY)]);
    let id = send(&store, &clock, "a migração começou");
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected a question");
    };
    clock.advance(60);
    block_on(answer(&store, &clock, q, "não é só migração")).unwrap();

    // Nothing pending: zero items is the right answer, and the note ends up organized.
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(
        outcome,
        StructureOutcome::Stored {
            message: id,
            claims: vec![],
            question: None
        }
    );
    assert!(model.calls()[1].contains("(reescreva com a resposta):\n(nenhum)"));
    assert!(!model.calls()[1].contains("Responda com pelo menos um item."));
    assert_eq!(state(&store, id), MessageState::Structured);
    assert_eq!(
        standing_by_text(&store, id)["A migração começou"],
        Standing::Current
    );
    assert!(block_on(store.open_questions()).unwrap().is_empty());
    assert_eq!(block_on(store.oldest_waiting()).unwrap(), None);
}
