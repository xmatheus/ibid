use super::*;

#[test]
fn stores_claims_and_supersedes_the_old_decision() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    send(&store, &clock, "Banco do #notas: Postgres.");
    send(
        &store,
        &clock,
        "#notas. Postgres era exagero, vamos de SQLite na migração",
    );

    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { ref claims, .. } if claims.len() == 1));
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    assert!(model.calls()[1].contains("k1 [decision] (notas) Banco: Postgres"));

    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let claims = block_on(store.claims_of_entity(notas.id)).unwrap();
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = block_on(store.relations_touching(&ids)).unwrap();
    let retractions = block_on(store.retractions()).unwrap();
    let current: Vec<_> = current_claims(&claims, &relations, &retractions)
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(
        current,
        vec!["Banco: SQLite (Postgres era exagero para a migração)"]
    );
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Nothing)
    );
}

#[test]
fn a_provider_down_keeps_its_cause_in_the_stored_failure() {
    for (err, why) in [
        (
            StructurerError::LoggedOut,
            StructureFailure::ProviderLoggedOut,
        ),
        (StructurerError::Offline, StructureFailure::ProviderOffline),
        (
            StructurerError::Unavailable,
            StructureFailure::ProviderUnavailable,
        ),
    ] {
        let (store, clock) = setup();
        let model = replying(&[Err(err.clone())]);
        let id = send(&store, &clock, "Revisar a ação de deploy");
        assert_eq!(
            block_on(structure_next(&store, &model, &clock)),
            Ok(StructureOutcome::Failed {
                message: id,
                why,
                detail: None
            }),
            "{err:?}"
        );
        assert_eq!(state(&store, id), MessageState::Unstructured(why));
    }
}

#[test]
fn provider_down_keeps_message_as_unstructured() {
    let (store, clock) = setup();
    let model = replying(&[Err(StructurerError::Unavailable)]);
    let id = send(&store, &clock, "Revisar a ação de deploy");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::ProviderUnavailable,
            detail: None
        })
    );
    assert_eq!(
        block_on(store.message(id)).unwrap().text,
        "Revisar a ação de deploy"
    );
    assert_eq!(
        state(&store, id),
        MessageState::Unstructured(StructureFailure::ProviderUnavailable)
    );
    // Failed: it does not loop.
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Nothing)
    );
    clock.advance(1);
    block_on(retry(&store, &clock, id)).unwrap();
    assert_eq!(state(&store, id), MessageState::Waiting);
    assert_eq!(
        block_on(retry(&store, &clock, id)),
        Err(StoreError::Conflict)
    );
}

#[test]
fn invalid_json_keeps_message_as_unstructured() {
    let (store, clock) = setup();
    let model = replying(&[Ok(NOT_JSON)]);
    let id = send(&store, &clock, "Não é só isso");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse,
            detail: Some(FailureDetail::Response(
                crate::response::ResponseError::NotJson
            ))
        })
    );
    assert!(block_on(store.claims_of_message(id)).unwrap().is_empty());
    assert_eq!(
        state(&store, id),
        MessageState::Unstructured(StructureFailure::InvalidResponse)
    );
}

#[test]
fn messages_are_structured_in_sent_order() {
    let (store, clock) = setup();
    let texts = [
        "primeira ação",
        "segunda migração",
        "terceira: não é só isso",
    ];
    let replies: Vec<String> = texts.iter().map(|t| one_claim("fact", t, None)).collect();
    let model = FakeStructurer::replying(replies.iter().map(|r| Ok(r.as_str())).collect());
    for t in texts {
        send(&store, &clock, t);
    }
    for _ in texts {
        let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
        assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    }
    let calls = model.calls();
    for (call, text) in calls.iter().zip(texts) {
        assert!(call.ends_with(&format!("Mensagem:\n{text}")), "{call}");
    }
}

#[test]
fn late_message_cannot_supersede_newer_claims() {
    let (store, clock) = setup();
    let b_reply = one_claim("decision", "SQLite escolhido para o banco", Some("notas"));
    let a_reply = one_claim("decision", "Postgres para o banco", Some("notas"));
    let model = replying(&[Err(StructurerError::Timeout), Ok(&b_reply), Ok(&a_reply)]);
    let a = send(&store, &clock, "#notas banco: Postgres");
    send(&store, &clock, "#notas banco: SQLite");

    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: a,
            why: StructureFailure::Timeout,
            detail: None
        })
    );
    let b = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(b, StructureOutcome::Stored { .. }));
    // Did B see A? No: A had no items yet.
    clock.advance(1);
    block_on(retry(&store, &clock, a)).unwrap();
    let again = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(again, StructureOutcome::Stored { message, .. } if message == a));
    let prompt = &model.calls()[2];
    assert!(prompt.contains("Candidatas:\n\nMensagem:"), "{prompt}");
    assert!(!prompt.contains("SQLite escolhido"));
}

#[test]
fn resumes_waiting_messages_after_restart() {
    let (store, clock) = setup();
    let id = block_on(capture(
        &store,
        &clock,
        "Foto da lousa da migração",
        vec![("image/png".into(), vec![1, 2, 3])],
    ))
    .unwrap();

    // Restart: new use cases, new clock, same store.
    let clock = FixedClock::at("2026-12-18T15:00:00Z");
    let reply = one_claim("fact", "Lousa da migração fotografada", None);
    let model = replying(&[Ok(&reply)]).accepting_images();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { message, .. } if message == id));
    assert_eq!(model.images_received(), vec![1]);
    assert_eq!(state(&store, id), MessageState::Structured);
}

#[test]
fn structuring_twice_stores_once() {
    let (store, clock) = setup();
    let model = replying(&[Ok(TWO), Ok(TWO)]);
    let id = send(
        &store,
        &clock,
        "Enviar a proposta de ação ao @João até sexta",
    );
    let first = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(first, StructureOutcome::Stored { ref claims, .. } if claims.len() == 2));

    clock.advance(1);
    block_on(store.set_message_state(id, MessageState::Waiting, clock.now())).unwrap();
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Nothing)
    );
    assert_eq!(model.calls().len(), 2);
    assert_eq!(block_on(store.claims_of_message(id)).unwrap().len(), 2);
    assert_eq!(
        block_on(store.entities(EntityKind::Person)).unwrap().len(),
        1
    );
    assert_eq!(state(&store, id), MessageState::Structured);
}

#[test]
fn untagged_message_can_land_in_inbox() {
    let (store, clock) = setup();
    let reply = one_claim("task", "Comprar pão", Some("inbox"));
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "comprar pão");
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    assert!(model.calls()[0].contains("Projetos: notas, inbox"));

    let inbox = block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
        .unwrap()
        .expect("inbox criado sob demanda");
    let claims = block_on(store.claims_of_entity(inbox.id)).unwrap();
    assert_eq!(claims.len(), 1);
    assert_eq!(claims[0].text, "Comprar pão");
}

#[test]
fn question_leaves_dependent_claim_pending() {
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
        panic!("expected items with a question");
    };
    assert_eq!(state(&store, id), MessageState::AwaitingAnswer);
    assert_eq!(
        block_on(store.question(q)).unwrap().text,
        "Qual apresentação você quer remarcar?"
    );

    let claims = block_on(store.claims_of_message(id)).unwrap();
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = block_on(store.relations_touching(&ids)).unwrap();
    let st = standing(&claims, &relations, &block_on(store.retractions()).unwrap());
    let by_text = |t: &str| st[&claims.iter().find(|c| c.text == t).unwrap().id];
    assert_eq!(by_text("A reunião mudou de dia"), Standing::Current);
    assert_eq!(by_text("Remarcar a apresentação"), Standing::Pending(q));
}

#[test]
fn images_go_only_to_models_that_accept_them() {
    let (store, clock) = setup();
    let reply = one_claim("idea", "Usar a lousa na migração", None);
    let images = || {
        vec![
            ("image/png".to_owned(), b"abc".to_vec()),
            ("image/jpeg".to_owned(), vec![9; 10]),
        ]
    };
    let id = block_on(capture(&store, &clock, "", images())).unwrap();
    let m = block_on(store.message(id)).unwrap();
    assert_eq!(
        m.attachments[0].sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(m.attachments[1].mime, "image/jpeg");

    // No text and no image the model accepts: nothing to hand over, organized with no items.
    let text_only = replying(&[Ok(&reply)]);
    assert_eq!(
        block_on(structure_next(&store, &text_only, &clock)),
        Ok(StructureOutcome::Stored {
            message: id,
            claims: vec![],
            question: None
        })
    );
    assert!(text_only.calls().is_empty());
    assert_eq!(state(&store, id), MessageState::Structured);

    clock.advance(60);
    block_on(capture(&store, &clock, "lousa de novo", images())).unwrap();
    let seeing = replying(&[Ok(&reply)]).accepting_images();
    block_on(structure_next(&store, &seeing, &clock)).unwrap();
    assert_eq!(seeing.images_received(), vec![2]);
}

/// Another writer (the window beside the command line) creates «Notas sem projeto» between building
/// the batch and writing it: the batch is built again over it and written, not discarded.
#[test]
fn an_inbox_created_by_another_writer_meanwhile_does_not_discard_the_response() {
    let (store, clock) = setup();
    let theirs = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: INBOX_NAME.into(),
    };
    let store = SpyStore::over(store).sneaking_in(theirs.clone());
    let reply = r#"{"claims":[{"label":"c1","kind":"idea","text":"Água viva na migração","entities":[],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(reply)]);
    let id = block_on(capture(&store, &clock, "água viva na migração", vec![])).unwrap();
    let out = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(
        matches!(out, StructureOutcome::Stored { ref claims, .. } if claims.len() == 1),
        "{out:?}"
    );
    assert_eq!(model.calls().len(), 1, "the model is not asked again");
    let stored = block_on(store.claims_of_message(id)).unwrap();
    assert_eq!(stored[0].entities, [theirs.id]);
    let inboxes = block_on(store.entities(EntityKind::Project))
        .unwrap()
        .into_iter()
        .filter(|e| e.is_inbox())
        .count();
    assert_eq!(inboxes, 1);
}

#[test]
fn conflict_from_another_cause_keeps_message_retryable() {
    let (store, clock) = setup();
    let maria = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Person,
        name: "Maria".into(),
    };
    // Another run creates "Maria" between the entity resolution and the commit.
    let store = SpyStore::over(store).sneaking_in(maria);
    let reply = r#"{"claims":[{"label":"c1","kind":"task","text":"Pedir a ação à Maria","entities":[{"kind":"person","name":"Maria"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(reply), Ok(reply)]);
    let id = block_on(capture(&store, &clock, "pedir a ação à Maria", vec![])).unwrap();

    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse,
            detail: None
        })
    );
    assert!(block_on(store.claims_of_message(id)).unwrap().is_empty());
    clock.advance(1);
    block_on(retry(&store, &clock, id)).unwrap();
    let again = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(again, StructureOutcome::Stored { ref claims, .. } if claims.len() == 1));
    assert_eq!(
        block_on(store.entities(EntityKind::Person)).unwrap().len(),
        1
    );
}

#[test]
fn today_is_the_users_local_date() {
    let (store, _) = setup();
    // 22:30 on Friday in Brasília (UTC-3) is already Saturday in UTC.
    let clock = FixedClock::at("2026-12-19T01:30:00Z").with_offset(-3 * 3600);
    let reply = one_claim("task", "Remarcar a migração", None);
    let model = replying(&[Ok(&reply)]);
    block_on(capture(
        &store,
        &clock,
        "remarcar a migração para sexta",
        vec![],
    ))
    .unwrap();
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(model.calls()[0].contains("Hoje: 2026-12-18 (sexta-feira)"));
}

#[test]
fn image_only_message_skips_text_search() {
    let (store, clock) = setup();
    let store = SpyStore::over(store);
    let reply = one_claim("fact", "Lousa da migração", None);
    let model = replying(&[Ok(&reply)]);
    block_on(capture(
        &store,
        &clock,
        "",
        vec![("image/png".into(), vec![7; 4])],
    ))
    .unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    assert!(store.searches().is_empty(), "{:?}", store.searches());
}

#[test]
fn missing_attachment_does_not_block_the_queue() {
    let (store, clock) = setup();
    let mut store = SpyStore::over(store);
    store.lose_blobs = true;
    let reply = one_claim("fact", "Lousa da migração", None);
    let model = replying(&[Ok(&reply)]).accepting_images();
    let id = block_on(capture(
        &store,
        &clock,
        "foto da lousa",
        vec![("image/png".into(), vec![7; 4])],
    ))
    .unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { message, .. } if message == id));
    assert_eq!(model.images_received(), vec![0]);
}

#[test]
fn tags_need_a_boundary_and_skip_numbers() {
    use crate::usecases::structure::tags;
    let got = tags("#notas, fala com @joão.silva. e-mail a@b.com, issue #123, (#ação-2) x#y");
    assert_eq!(
        got,
        vec![
            (EntityKind::Project, "notas".to_owned()),
            (EntityKind::Person, "joão.silva".to_owned()),
            (EntityKind::Project, "ação-2".to_owned()),
        ]
    );
}

#[test]
fn superseded_candidate_stays_hidden_when_its_successor_is_not_found() {
    let (store, clock) = setup();
    let old = one_claim("decision", "Banco: Postgres", Some("notas"));
    // Successor with no entity and with words the 3rd message does not use.
    let successor = r#"{"claims":[{"label":"c1","kind":"decision","text":"Usar SQLite","entities":[],"due":null,"needs_answer":false}],"relations":[{"kind":"supersedes","from":"c1","to":"k1"}],"question":null}"#;
    let third = one_claim("task", "Revisar a ação", Some("notas"));
    let model = replying(&[Ok(&old), Ok(successor), Ok(&third)]);
    send(&store, &clock, "#notas banco: Postgres");
    send(&store, &clock, "banco agora é SQLite");
    send(&store, &clock, "#notas revisar a ação");
    for _ in 0..3 {
        let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
        assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    }
    let calls = model.calls();
    assert!(calls[1].contains("k1 [decision] (notas) Banco: Postgres"));
    assert!(
        calls[2].contains("Candidatas:\n\nMensagem:"),
        "{}",
        calls[2]
    );
}

#[test]
fn default_prompt_setting_overrides_the_builtin() {
    let (store, clock) = setup();
    block_on(store.set_setting(
        "default_prompt",
        "Organize a nota; não é só listar.",
        clock.now(),
    ))
    .unwrap();
    let reply = one_claim("fact", "Migração adiada", None);
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "migração adiada");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let prompt = &model.calls()[0];
    // The guidance changes; the reply contract stays.
    assert!(
        prompt.starts_with(&format!(
            "Organize a nota; não é só listar.\n\n{}\n\nHoje:",
            crate::prompt::CONTRACT
        )),
        "{prompt}"
    );
}

#[test]
fn project_prompt_is_appended_for_tagged_projects() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let key = format!("project_prompt:{}", notas.id.0.hyphenated());
    block_on(store.set_setting(&key, "Use termos de migração.", clock.now())).unwrap();
    let reply = one_claim("fact", "Migração adiada", Some("notas"));
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "#notas migração adiada");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(model.calls()[0].contains("\n\nProjeto notas: Use termos de migração.\n\nHoje:"));
}

#[test]
fn failed_model_call_is_invalid_response() {
    let (store, clock) = setup();
    let long = "é".repeat(600);
    let model = replying(&[
        Err(StructurerError::Failed(
            "Error: You have hit your usage limit".into(),
        )),
        Err(StructurerError::Failed(long.clone())),
    ]);
    let id = send(&store, &clock, "não é só isso");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse,
            detail: Some(FailureDetail::Provider(
                "Error: You have hit your usage limit".into()
            ))
        })
    );
    // The detail is not saved: the state is the usual one.
    assert_eq!(
        state(&store, id),
        MessageState::Unstructured(StructureFailure::InvalidResponse)
    );
    clock.advance(1);
    block_on(retry(&store, &clock, id)).unwrap();
    let Ok(StructureOutcome::Failed {
        detail: Some(FailureDetail::Provider(cut)),
        ..
    }) = block_on(structure_next(&store, &model, &clock))
    else {
        panic!("expected a failure with detail");
    };
    assert_eq!(cut.chars().count(), DETAIL_CAP);
    assert!(long.starts_with(&cut));
}

#[test]
fn claim_without_a_project_goes_to_the_inbox_view() {
    let (store, clock) = setup();
    let reply = one_claim("task", "Comprar pão", None);
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "comprar pão, não é só ação");
    assert!(matches!(
        block_on(structure_next(&store, &model, &clock)).unwrap(),
        StructureOutcome::Stored { .. }
    ));
    let inbox = block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
        .unwrap()
        .expect("inbox criado sob demanda");
    let view = block_on(crate::project_view::load_project(&store, inbox.id)).unwrap();
    assert_eq!(view.open_tasks.len(), 1);
    assert_eq!(view.open_tasks[0].text, "Comprar pão");
}

#[test]
fn claim_with_only_a_person_also_goes_to_the_inbox() {
    let (store, clock) = setup();
    let reply = r#"{"claims":[{"label":"c1","kind":"task","text":"Ligar para o João","entities":[{"kind":"person","name":"João"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(reply)]);
    send(&store, &clock, "ligar para o @João");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let inbox = block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
        .unwrap()
        .unwrap();
    assert_eq!(block_on(store.claims_of_entity(inbox.id)).unwrap().len(), 1);
}

#[test]
fn an_empty_claims_list_is_organized_with_zero_items() {
    let (store, clock) = setup();
    let model = replying(&[Ok(EMPTY)]);
    let id = send(&store, &clock, "só um oi");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Stored {
            message: id,
            claims: vec![],
            question: None
        })
    );
    assert_eq!(state(&store, id), MessageState::Structured);
    assert!(block_on(store.claims_of_message(id)).unwrap().is_empty());
}

#[test]
fn a_blank_stored_prompt_means_the_built_in_one() {
    let (store, clock) = setup();
    block_on(store.set_setting("default_prompt", "  \n ", clock.now())).unwrap();
    let reply = one_claim("task", "Comprar pão", Some("notas"));
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "comprar pão #notas");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(model.calls()[0].contains(crate::prompt::DEFAULT_GUIDANCE));
    assert!(model.calls()[0].contains(crate::prompt::CONTRACT));
}

#[test]
fn the_newest_of_many_current_items_is_a_candidate_and_can_be_superseded() {
    let (store, clock) = setup();
    let replies: Vec<String> = (0..41)
        .map(|i| {
            one_claim(
                "decision",
                &format!("Decisão {i} da migração"),
                Some("notas"),
            )
        })
        .collect();
    let model = FakeStructurer::replying(replies.iter().map(|r| Ok(r.as_str())).collect());
    for i in 0..41 {
        send(&store, &clock, &format!("#notas decisão {i}"));
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    let newest = block_on(store.claims_of_message(block_on(store.messages(1)).unwrap()[0].id))
        .unwrap()
        .remove(0);
    assert_eq!(newest.text, "Decisão 40 da migração");

    let successor = r#"{"claims":[{"label":"c1","kind":"decision","text":"Decisão 40 revista","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"supersedes","from":"c1","to":"k1"}],"question":null}"#;
    let next = replying(&[Ok(successor)]);
    send(&store, &clock, "#notas rever a última");
    let outcome = block_on(structure_next(&store, &next, &clock)).unwrap();
    assert!(
        matches!(outcome, StructureOutcome::Stored { .. }),
        "{outcome:?}"
    );
    assert!(
        next.calls()[0].contains("k1 [decision] (notas) Decisão 40 da migração"),
        "{}",
        next.calls()[0]
    );
    let current = current_of_notas(&store);
    assert_eq!(current.len(), 41);
    assert!(current.contains(&"Decisão 40 revista".to_owned()));
    assert!(!current.contains(&newest.text));
}

#[test]
fn stored_items_and_the_new_state_are_one_write() {
    let (store, clock) = setup();
    let store = SpyStore::over(store);
    let reply = one_claim("task", "Revisar a migração", Some("notas"));
    let model = replying(&[Ok(&reply)]);
    let id = block_on(capture(&store, &clock, "revisar a migração #notas", vec![])).unwrap();
    // A separate state write would fail: a crash between the two must not be possible.
    store
        .state_writes_fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let outcome = block_on(structure_next(&store, &model, &clock));
    assert!(
        matches!(outcome, Ok(StructureOutcome::Stored { message, .. }) if message == id),
        "{outcome:?}"
    );
    assert_eq!(
        block_on(store.message_state(id)).unwrap(),
        MessageState::Structured
    );
}

#[test]
fn a_note_organized_with_zero_items_can_be_retried() {
    let (store, clock) = setup();
    let reply = one_claim("task", "Responder o oi da migração", Some("notas"));
    let model = replying(&[Ok(EMPTY), Ok(&reply), Ok(EMPTY)]);
    let id = send(&store, &clock, "só um oi");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(state(&store, id), MessageState::Structured);
    assert_eq!(block_on(retryable(&store, id)), Ok(true));

    clock.advance(1);
    block_on(retry(&store, &clock, id)).unwrap();
    assert_eq!(state(&store, id), MessageState::Waiting);
    let again = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(
        matches!(again, StructureOutcome::Stored { ref claims, .. } if claims.len() == 1),
        "{again:?}"
    );
    // With items, there is nothing to retry.
    assert_eq!(block_on(retryable(&store, id)), Ok(false));
    assert_eq!(
        block_on(retry(&store, &clock, id)),
        Err(StoreError::Conflict)
    );

    // Organized with only a question (later dropped): nothing to retry either.
    let only_question = r#"{"claims":[],"relations":[],"question":{"text":"De qual projeto?","options":["notas"]}}"#;
    let asks = replying(&[Ok(only_question)]);
    let other = send(&store, &clock, "não é só um oi");
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(&store, &asks, &clock)).unwrap()
    else {
        panic!("expected a question");
    };
    block_on(dismiss(&store, &clock, q)).unwrap();
    assert_eq!(state(&store, other), MessageState::Structured);
    assert_eq!(
        block_on(retry(&store, &clock, other)),
        Err(StoreError::Conflict)
    );
}

#[test]
fn a_relation_to_a_claim_outside_the_candidates_stores_nothing() {
    let (store, clock) = setup();
    let bad = include_str!("../../../tests/fixtures/responses/bad_relation_target.json");
    let model = replying(&[Ok(bad)]);
    let id = send(&store, &clock, "trocar a ação de build");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse,
            detail: Some(FailureDetail::Response(
                crate::response::ResponseError::CandidateOutOfRange(5)
            ))
        })
    );
    assert_eq!(
        state(&store, id),
        MessageState::Unstructured(StructureFailure::InvalidResponse)
    );
    assert!(block_on(store.claims_of_message(id)).unwrap().is_empty());
    assert!(block_on(store.questions_of_message(id)).unwrap().is_empty());
}

#[test]
fn quoted_tags_give_the_name_without_quotes() {
    use crate::usecases::structure::tags;
    let got =
        tags(r#"reunião do #"água viva" com @"Maria Fernanda de Albuquerque Santos" e #notas"#);
    assert_eq!(
        got,
        vec![
            (EntityKind::Project, "água viva".to_owned()),
            (
                EntityKind::Person,
                "Maria Fernanda de Albuquerque Santos".to_owned()
            ),
            (EntityKind::Project, "notas".to_owned()),
        ]
    );
}

#[test]
fn a_person_named_by_the_model_with_quotes_or_line_breaks_is_stored_with_a_taggable_name() {
    let (store, clock) = setup();
    let reply = r#"{"claims":[{"label":"c1","kind":"task","text":"Revisar a migração","entities":[{"kind":"person","name":" João \"Jota\"\r\n Silva "},{"kind":"person","name":"Ana\nPaula"},{"kind":"person","name":"@Maria"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(reply)]);
    let id = send(&store, &clock, "o João revê a migração com a Ana");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(
        state(&store, id),
        MessageState::Structured,
        "the reply is not refused"
    );
    let mut people: Vec<String> = block_on(store.entities(EntityKind::Person))
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    people.sort();
    assert_eq!(people, ["Ana Paula", "João 'Jota' Silva", "Maria"]);
    assert!(people.iter().all(|n| valid_name(n)));
}

#[test]
fn existing_names_with_a_tag_sign_still_resolve_and_no_empty_name_is_created() {
    let (store, clock) = setup();
    // Saved by a version prior to the `valid_name` rule.
    for (kind, name) in [
        (EntityKind::Project, "#sede"),
        (EntityKind::Person, "@joão"),
    ] {
        clock.advance(1);
        block_on(store.add_entity(&Entity {
            id: EntityId::new(clock.now()),
            kind,
            name: name.into(),
        }))
        .unwrap();
    }
    let reply = r##"{"claims":[{"label":"c1","kind":"task","text":"Pintar a sede","entities":[{"kind":"project","name":"#sede"},{"kind":"person","name":"@joão"},{"kind":"person","name":"@Maria"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"##;
    let model = replying(&[Ok(reply)]);
    let id = send(&store, &clock, "o @joão pinta a #sede com a Maria");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(state(&store, id), MessageState::Structured);
    let mut people: Vec<String> = block_on(store.entities(EntityKind::Person))
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    people.sort();
    assert_eq!(people, ["@joão", "Maria"], "no extra «joão»");
    let sede = block_on(store.entity_by_name(EntityKind::Project, "#sede"))
        .unwrap()
        .unwrap();
    assert_eq!(block_on(store.claims_of_entity(sede.id)).unwrap().len(), 1);
    // A name that becomes empty without the sign: invalid reply, like an empty name.
    for empty in ["@", "# @ "] {
        let reply = format!(
            r#"{{"claims":[{{"label":"c1","kind":"task","text":"Ligar","entities":[{{"kind":"person","name":"{empty}"}}],"due":null,"needs_answer":false}}],"relations":[],"question":null}}"#
        );
        let model = replying(&[Ok(&reply)]);
        let id = send(&store, &clock, "ligar para alguém");
        block_on(structure_next(&store, &model, &clock)).unwrap();
        assert_eq!(
            state(&store, id),
            MessageState::Unstructured(StructureFailure::InvalidResponse),
            "{empty:?}"
        );
    }
    assert!(
        block_on(store.entities(EntityKind::Person))
            .unwrap()
            .iter()
            .all(|e| !e.name.trim().is_empty())
    );
}

#[test]
fn a_cancelled_call_writes_nothing_and_leaves_the_note_waiting() {
    let (store, clock) = setup();
    let model = replying(&[Err(StructurerError::Cancelled)]);
    let id = send(&store, &clock, "Revisar a ação de deploy do #notas");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Cancelled { message: id })
    );
    assert_eq!(state(&store, id), MessageState::Waiting);
    assert!(block_on(store.claims_of_message(id)).unwrap().is_empty());
    assert!(block_on(store.questions_of_message(id)).unwrap().is_empty());
}

#[test]
fn a_note_is_never_filed_into_an_excluded_project() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    clock.advance(60);
    block_on(crate::usecases::delete_project(&store, &clock, notas.id)).unwrap();
    let reply = one_claim("decision", "Banco: SQLite na migração", Some("notas"));
    let model = replying(&[Ok(&reply), Ok(&reply), Ok(&reply)]);
    send(&store, &clock, "#notas Banco: SQLite na migração");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    // The model is not offered the project, and its name does not reach it.
    assert!(
        !model.calls()[0].contains("(notas)"),
        "{}",
        model.calls()[0]
    );
    assert_eq!(block_on(store.claims_of_entity(notas.id)), Ok(vec![]));
}
