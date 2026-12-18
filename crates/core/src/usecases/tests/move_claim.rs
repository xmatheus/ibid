use super::*;
use crate::model::{ClaimKind, RelationKind};
use crate::project_view::{load_project, standings};
use crate::usecases::{MoveError, move_claim, undo_message};

/// Uma tarefa com prazo ligada a "inbox" e a uma pessoa; devolve a mensagem, o item e os projetos.
fn in_inbox() -> (MemStore, FixedClock, MessageId, Claim, Entity, Entity) {
    let (store, clock) = setup();
    let inbox = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: INBOX_NAME.into(),
    };
    block_on(store.add_entity(&inbox)).unwrap();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let raw = r#"{"claims":[{"label":"c1","kind":"task","text":"Enviar a proposta de ação ao João","entities":[{"kind":"project","name":"inbox"},{"kind":"person","name":"João"}],"due":"2026-12-25","needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(raw)]);
    let msg = send(&store, &clock, "Enviar a proposta de ação ao João");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let old = block_on(store.claims_of_message(msg)).unwrap().remove(0);
    (store, clock, msg, old, inbox, notas)
}

#[test]
fn moving_from_inbox_supersedes_with_user_as_author() {
    let (store, clock, msg, old, inbox, notas) = in_inbox();
    assert!(old.entities.contains(&inbox.id));
    clock.advance(60);
    let new_id = block_on(move_claim(&store, &clock, old.id, notas.id)).unwrap();

    let new = block_on(store.claim(new_id)).unwrap().unwrap();
    assert_ne!(new.id, old.id);
    assert_eq!(new.author, Author::User);
    assert_eq!(new.created_at, clock.now());
    assert_eq!(new.message, msg);
    assert_eq!(
        (new.kind, new.text.as_str(), new.due),
        (ClaimKind::Task, old.text.as_str(), old.due)
    );
    // Só o projeto trocou; a pessoa fica, na mesma posição.
    let expected: Vec<EntityId> = old
        .entities
        .iter()
        .map(|&e| if e == inbox.id { notas.id } else { e })
        .collect();
    assert_eq!(new.entities, expected);

    let rels = block_on(store.relations_touching(&[old.id])).unwrap();
    assert_eq!(rels.len(), 1);
    assert_eq!(
        (rels[0].kind, rels[0].from, rels[0].to, rels[0].message),
        (RelationKind::Supersedes, new_id, old.id, msg)
    );
    let st = block_on(standings(&store, &[old.clone(), new.clone()])).unwrap();
    assert_eq!(st[&old.id], Standing::SupersededBy(new_id));
    assert_eq!(st[&new_id], Standing::Current);
    assert_eq!(
        block_on(load_project(&store, notas.id)).unwrap().open_tasks,
        vec![new.clone()]
    );
    assert!(
        block_on(load_project(&store, inbox.id))
            .unwrap()
            .open_tasks
            .is_empty()
    );
}

#[test]
fn move_refuses_same_project_not_current_and_non_project_target() {
    let (store, clock, msg, old, inbox, notas) = in_inbox();
    clock.advance(60);
    let claims_before = || block_on(store.claims_of_message(msg)).unwrap().len();
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, inbox.id)),
        Err(MoveError::SameProject)
    );
    let person = old
        .entities
        .iter()
        .copied()
        .find(|&e| e != inbox.id)
        .unwrap();
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, person)),
        Err(MoveError::NotAProject)
    );
    let ghost = ClaimId::new(clock.now());
    assert_eq!(
        block_on(move_claim(&store, &clock, ghost, notas.id)),
        Err(MoveError::Store(StoreError::NotFound))
    );
    assert_eq!(claims_before(), 1);

    // Substituído: o original deixou de ser vigente.
    clock.advance(60);
    block_on(move_claim(&store, &clock, old.id, notas.id)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, notas.id)),
        Err(MoveError::NotCurrent)
    );
    assert_eq!(claims_before(), 2);
}

#[test]
fn move_refuses_a_retracted_claim() {
    let (store, clock, msg, old, _, notas) = in_inbox();
    clock.advance(60);
    block_on(undo_message(&store, &clock, msg)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, notas.id)),
        Err(MoveError::NotCurrent)
    );
    assert_eq!(block_on(store.claims_of_message(msg)).unwrap().len(), 1);
}
