use super::*;
use crate::ids::{DeviceId, EntityId, MessageId};
use crate::model::{Entity, EntityKind, INBOX_NAME, MessageState, StructureFailure};
use crate::ports::{Clock, Store, StoreError, StructurerError};
use crate::state::{Standing, current_claims, standing};
use crate::testing::{FakeStructurer, FixedClock, MemStore};
use pollster::block_on;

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
