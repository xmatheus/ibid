use super::*;
use crate::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId};
use crate::model::{
    AttachmentRef, Claim, Entity, EntityKind, INBOX_NAME, Message, MessageState, Question,
    Relation, Retraction, StructureFailure,
};
use crate::ports::{AskedQuestion, Clock, Store, StoreError, StructureBatch, StructurerError};
use crate::state::{Standing, current_claims, standing};
use crate::testing::{FakeStructurer, FixedClock, MemStore};
use chrono::{DateTime, Utc};
use pollster::block_on;
use std::collections::HashMap;

const DECISION: &str = include_str!("../../tests/fixtures/responses/ok_decision_supersedes.json");
const TWO: &str = include_str!("../../tests/fixtures/responses/ok_two_claims.json");
const QUESTION: &str = include_str!("../../tests/fixtures/responses/ok_question.json");
const NOT_JSON: &str = include_str!("../../tests/fixtures/responses/bad_not_json.json");

/// Resposta com um item só, opcionalmente ligado a um projeto.
fn one_claim(kind: &str, text: &str, project: Option<&str>) -> String {
    let entities = project
        .map(|p| format!(r#"{{"kind":"project","name":"{p}"}}"#))
        .unwrap_or_default();
    format!(
        r#"{{"claims":[{{"label":"c1","kind":"{kind}","text":"{text}","entities":[{entities}],"due":null,"needs_answer":false}}],"relations":[],"question":null}}"#
    )
}

fn replying(replies: &[Result<&str, StructurerError>]) -> FakeStructurer {
    FakeStructurer::replying(replies.to_vec())
}

/// Store com o projeto `notas` já criado.
fn setup() -> (MemStore, FixedClock) {
    let clock = FixedClock::at("2026-12-18T14:02:00Z");
    let store = MemStore::new(DeviceId::new(clock.now()));
    let notas = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: "notas".into(),
    };
    block_on(store.add_entity(&notas)).unwrap();
    (store, clock)
}

fn send(store: &MemStore, clock: &FixedClock, text: &str) -> MessageId {
    clock.advance(60);
    block_on(capture(store, clock, text, vec![])).unwrap()
}

fn state(store: &MemStore, id: MessageId) -> MessageState {
    block_on(store.message_state(id)).unwrap()
}

#[test]
fn message_is_stored_before_any_model_call() {
    let (store, clock) = setup();
    let model = replying(&[]);
    assert_eq!(
        block_on(capture(&store, &clock, "  \n", vec![])),
        Err(StoreError::Conflict)
    );
    let id = send(
        &store,
        &clock,
        "Migração do banco no #notas: não é só trocar o driver",
    );
    assert!(model.calls().is_empty());
    let m = block_on(store.message(id)).unwrap();
    assert_eq!(
        m.text,
        "Migração do banco no #notas: não é só trocar o driver"
    );
    assert_eq!(m.sent_at, clock.now());
    assert_eq!(state(&store, id), MessageState::Waiting);
}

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
fn provider_down_keeps_message_as_unstructured() {
    let (store, clock) = setup();
    let model = replying(&[Err(StructurerError::Unavailable)]);
    let id = send(&store, &clock, "Revisar a ação de deploy");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::ProviderUnavailable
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
    // Falhou: não fica em laço.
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
            why: StructureFailure::InvalidResponse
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
            why: StructureFailure::Timeout
        })
    );
    let b = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(b, StructureOutcome::Stored { .. }));
    // B viu A? Não: A ainda não tinha itens.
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

    // Reinício: casos de uso novos, relógio novo, mesmo store.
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
        panic!("esperava itens com pergunta");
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

    let text_only = replying(&[Ok(&reply)]);
    block_on(structure_next(&store, &text_only, &clock)).unwrap();
    assert_eq!(text_only.images_received(), vec![0]);

    clock.advance(60);
    block_on(capture(&store, &clock, "lousa de novo", images())).unwrap();
    let seeing = replying(&[Ok(&reply)]).accepting_images();
    block_on(structure_next(&store, &seeing, &clock)).unwrap();
    assert_eq!(seeing.images_received(), vec![2]);
}

#[test]
fn conflict_from_another_cause_keeps_message_retryable() {
    let (store, clock) = setup();
    let maria = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Person,
        name: "Maria".into(),
    };
    // Outra execução cria "Maria" entre a resolução das entidades e o commit.
    let store = SpyStore::over(store).sneaking_in(maria);
    let reply = r#"{"claims":[{"label":"c1","kind":"task","text":"Pedir a ação à Maria","entities":[{"kind":"person","name":"Maria"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(reply), Ok(reply)]);
    let id = block_on(capture(&store, &clock, "pedir a ação à Maria", vec![])).unwrap();

    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse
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
    // 22:30 de sexta em Brasília (UTC-3) já é sábado no UTC.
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
    use super::structure::tags;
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
    // Sucessor sem entidade e com palavras que a 3ª mensagem não usa.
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
    assert!(
        prompt.starts_with("Organize a nota; não é só listar.\n\nHoje:"),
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
    let model = replying(&[Err(StructurerError::Failed("saída estranha".into()))]);
    let id = send(&store, &clock, "não é só isso");
    assert_eq!(
        block_on(structure_next(&store, &model, &clock)),
        Ok(StructureOutcome::Failed {
            message: id,
            why: StructureFailure::InvalidResponse
        })
    );
}

/// Textos dos itens vigentes do projeto `notas`.
fn current_of_notas(store: &MemStore) -> Vec<String> {
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let claims = block_on(store.claims_of_entity(notas.id)).unwrap();
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = block_on(store.relations_touching(&ids)).unwrap();
    let retractions = block_on(store.retractions()).unwrap();
    current_claims(&claims, &relations, &retractions)
        .iter()
        .map(|c| c.text.clone())
        .collect()
}

/// Standing de cada item da mensagem, pelo texto.
fn standing_by_text(store: &MemStore, id: MessageId) -> HashMap<String, Standing> {
    let claims = block_on(store.claims_of_message(id)).unwrap();
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = block_on(store.relations_touching(&ids)).unwrap();
    let st = standing(&claims, &relations, &block_on(store.retractions()).unwrap());
    claims.iter().map(|c| (c.text.clone(), st[&c.id])).collect()
}

/// Msg 1 decide Postgres; msg 2 troca por SQLite (substitui o item da msg 1).
fn two_decisions(store: &MemStore, clock: &FixedClock) -> (MessageId, MessageId) {
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    let a = send(store, clock, "Banco do #notas: Postgres.");
    let b = send(
        store,
        clock,
        "#notas. Postgres era exagero, vamos de SQLite na migração",
    );
    for _ in 0..2 {
        let outcome = block_on(structure_next(store, &model, clock)).unwrap();
        assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    }
    (a, b)
}

const SQLITE: &str = "Banco: SQLite (Postgres era exagero para a migração)";

#[test]
fn undo_restores_the_superseded_decision() {
    let (store, clock) = setup();
    let (_, second) = two_decisions(&store, &clock);
    assert_eq!(current_of_notas(&store), [SQLITE]);
    clock.advance(60);
    let undone = block_on(undo_message(&store, &clock, second)).unwrap();
    // O item e a relação de substituição, numa gravação só.
    assert_eq!(undone.len(), 2);
    assert_eq!(block_on(store.retractions()).unwrap().len(), 2);
    assert_eq!(current_of_notas(&store), ["Banco: Postgres"]);
    assert_eq!(
        standing_by_text(&store, second)[SQLITE],
        Standing::Retracted
    );
    assert_eq!(
        block_on(undo_message(&store, &clock, second)),
        Err(UndoError::NothingToUndo)
    );
}

#[test]
fn redo_brings_it_back() {
    let (store, clock) = setup();
    let (_, second) = two_decisions(&store, &clock);
    assert_eq!(
        block_on(redo_message(&store, &clock, second)),
        Err(UndoError::NothingToUndo)
    );
    clock.advance(60);
    block_on(undo_message(&store, &clock, second)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), [SQLITE]);
    assert_eq!(
        block_on(redo_message(&store, &clock, second)),
        Err(UndoError::NothingToUndo)
    );
    // De novo: desfazer e refazer seguem pelo grafo de retratações.
    clock.advance(60);
    block_on(undo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), ["Banco: Postgres"]);
    clock.advance(60);
    block_on(redo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), [SQLITE]);
}

#[test]
fn undo_is_blocked_when_a_later_note_built_on_it() {
    let (store, clock) = setup();
    let task = one_claim("task", "Revisar a migração", Some("notas"));
    let done = r#"{"claims":[{"label":"c1","kind":"fact","text":"Revisão da migração feita","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"concludes","from":"c1","to":"k1"}],"question":null}"#;
    let model = replying(&[Ok(&task), Ok(done)]);
    let first = send(&store, &clock, "#notas revisar a migração");
    let second = send(&store, &clock, "#notas revisão da migração feita");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let StructureOutcome::Stored { claims, .. } =
        block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("esperava itens");
    };

    clock.advance(60);
    assert_eq!(
        block_on(undo_message(&store, &clock, first)),
        Err(UndoError::Blocked { by: claims[0] })
    );
    assert_eq!(block_on(store.retractions()).unwrap(), vec![]);
    // Desfeita a nota que a concluiu, a primeira pode ser desfeita.
    block_on(undo_message(&store, &clock, second)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, first)).unwrap();
    assert!(current_of_notas(&store).is_empty());
}

#[test]
fn undo_of_unstructured_message_is_nothing_to_undo() {
    let (store, clock) = setup();
    let model = replying(&[Err(StructurerError::Unavailable)]);
    let id = send(&store, &clock, "Revisar a ação de deploy");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(
        block_on(undo_message(&store, &clock, id)),
        Err(UndoError::NothingToUndo)
    );
    assert_eq!(
        block_on(redo_message(&store, &clock, id)),
        Err(UndoError::NothingToUndo)
    );
    let unknown = MessageId::new(clock.now() + chrono::Duration::hours(1));
    assert_eq!(
        block_on(undo_message(&store, &clock, unknown)),
        Err(UndoError::Store(StoreError::NotFound))
    );
}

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
        panic!("esperava pergunta");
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
        panic!("esperava pergunta");
    };

    clock.advance(60);
    block_on(dismiss(&store, &clock, q)).unwrap();
    let st = standing_by_text(&store, id);
    assert_eq!(st["A reunião mudou de dia"], Standing::Current);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
    assert_eq!(block_on(store.retractions()).unwrap().len(), 1);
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
            panic!("esperava só pergunta: {outcome:?}");
        };
        assert_eq!((message, claims), (id, vec![]));
        q
    };
    // Volta para Waiting (ex.: execução repetida depois de uma queda) e organiza de novo.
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

    // Descartada.
    let dropped = send(&store, &clock, "migração adiada");
    let q = ask(dropped);
    block_on(dismiss(&store, &clock, q)).unwrap();
    replay(dropped);

    // Respondida e completada.
    let answered = send(&store, &clock, "migração adiada de novo");
    let q = ask(answered);
    block_on(answer(&store, &clock, q, "notas")).unwrap();
    let outcome = block_on(structure_next(&store, &model, &clock)).unwrap();
    assert!(matches!(outcome, StructureOutcome::Stored { ref claims, .. } if claims.len() == 1));
    assert_eq!(state(&store, answered), MessageState::Structured);
    replay(answered);
    assert_eq!(model.calls().len(), 5);
}

/// MemStore com espiões: registra buscas, pode perder anexos e criar uma entidade logo antes do commit.
struct SpyStore {
    inner: MemStore,
    searches: std::sync::Mutex<Vec<String>>,
    sneak_in: std::sync::Mutex<Option<Entity>>,
    lose_blobs: bool,
}

impl SpyStore {
    fn over(inner: MemStore) -> Self {
        Self {
            inner,
            searches: Default::default(),
            sneak_in: Default::default(),
            lose_blobs: false,
        }
    }

    fn sneaking_in(self, e: Entity) -> Self {
        *self.sneak_in.lock().unwrap() = Some(e);
        self
    }

    fn searches(&self) -> Vec<String> {
        self.searches.lock().unwrap().clone()
    }
}

impl Store for SpyStore {
    fn device(&self) -> DeviceId {
        self.inner.device()
    }
    async fn add_message(
        &self,
        m: &Message,
        a: &[(AttachmentRef, Vec<u8>)],
    ) -> Result<(), StoreError> {
        self.inner.add_message(m, a).await
    }
    async fn attachment(&self, sha256: &str) -> Result<Vec<u8>, StoreError> {
        if self.lose_blobs {
            return Err(StoreError::NotFound);
        }
        self.inner.attachment(sha256).await
    }
    async fn message(&self, id: MessageId) -> Result<Message, StoreError> {
        self.inner.message(id).await
    }
    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError> {
        self.inner.message_state(id).await
    }
    async fn set_message_state(
        &self,
        id: MessageId,
        s: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.set_message_state(id, s, at).await
    }
    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError> {
        self.inner.oldest_waiting().await
    }
    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError> {
        let sneak = self.sneak_in.lock().unwrap().take();
        if let Some(e) = sneak {
            self.inner.add_entity(&e).await?;
        }
        self.inner.commit_batch(b).await
    }
    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError> {
        self.inner.add_entity(e).await
    }
    async fn entity_by_name(
        &self,
        kind: EntityKind,
        name: &str,
    ) -> Result<Option<Entity>, StoreError> {
        self.inner.entity_by_name(kind, name).await
    }
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError> {
        self.inner.entities(kind).await
    }
    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.merge_entities(from, into, at).await
    }
    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError> {
        self.inner.claims_of_entity(e).await
    }
    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError> {
        self.inner.claims_of_message(m).await
    }
    async fn relations_touching(&self, claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError> {
        self.inner.relations_touching(claims).await
    }
    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError> {
        self.inner.retractions().await
    }
    async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError> {
        self.inner.add_retractions(rs).await
    }
    async fn search_text(&self, query: &str, limit: usize) -> Result<Vec<Claim>, StoreError> {
        self.searches.lock().unwrap().push(query.to_owned());
        self.inner.search_text(query, limit).await
    }
    async fn question(&self, id: QuestionId) -> Result<Question, StoreError> {
        self.inner.question(id).await
    }
    async fn open_questions(&self) -> Result<Vec<Question>, StoreError> {
        self.inner.open_questions().await
    }
    async fn questions_of_message(&self, m: MessageId) -> Result<Vec<AskedQuestion>, StoreError> {
        self.inner.questions_of_message(m).await
    }
    async fn resolve_question(
        &self,
        id: QuestionId,
        answer: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.resolve_question(id, answer, at).await
    }
    async fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.inner.setting(key).await
    }
    async fn set_setting(
        &self,
        key: &str,
        value: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.inner.set_setting(key, value, at).await
    }
    async fn purge_message(
        &self,
        id: MessageId,
        at: DateTime<Utc>,
    ) -> Result<Vec<String>, StoreError> {
        self.inner.purge_message(id, at).await
    }
}
