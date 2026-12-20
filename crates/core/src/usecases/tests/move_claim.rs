use super::*;
use crate::model::{ClaimKind, RelationKind};
use crate::project_view::load_project;
use crate::usecases::standings;
use crate::usecases::{MoveError, create_project, merge, move_claim, undo_message};

/// A task with a due date linked to "inbox" and to a person; returns the message, the item and the
/// projects.
fn in_inbox() -> (MemStore, FixedClock, MessageId, Claim, Entity, Entity) {
    in_projects(&["inbox"])
}

/// Like `in_inbox`, but linked to the given projects (which already exist, or are created here).
fn in_projects(names: &[&str]) -> (MemStore, FixedClock, MessageId, Claim, Entity, Entity) {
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
    for n in names.iter().filter(|n| **n != "inbox" && **n != "notas") {
        block_on(create_project(&store, &clock, n)).unwrap();
    }
    let projects: String = names
        .iter()
        .map(|n| format!(r#"{{"kind":"project","name":"{n}"}},"#))
        .collect();
    let raw = format!(
        r#"{{"claims":[{{"label":"c1","kind":"task","text":"Enviar a proposta de ação ao João","entities":[{projects}{{"kind":"person","name":"João"}}],"due":"2026-12-25","needs_answer":false}}],"relations":[],"question":null}}"#
    );
    let model = replying(&[Ok(&raw)]);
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
    let new_id = block_on(move_claim(&store, &clock, old.id, inbox.id, notas.id)).unwrap();

    let new = block_on(store.claim(new_id)).unwrap().unwrap();
    assert_ne!(new.id, old.id);
    assert_eq!(new.author, Author::User);
    assert_eq!(new.created_at, clock.now());
    assert_eq!(new.message, msg);
    assert_eq!(
        (new.kind, new.text.as_str(), new.due),
        (ClaimKind::Task, old.text.as_str(), old.due)
    );
    // Only the project changed; the person stays, in the same position.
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
        block_on(move_claim(&store, &clock, old.id, inbox.id, inbox.id)),
        Err(MoveError::SameProject)
    );
    let person = old
        .entities
        .iter()
        .copied()
        .find(|&e| e != inbox.id)
        .unwrap();
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, inbox.id, person)),
        Err(MoveError::NotAProject)
    );
    let ghost = ClaimId::new(clock.now());
    assert_eq!(
        block_on(move_claim(&store, &clock, ghost, inbox.id, notas.id)),
        Err(MoveError::Store(StoreError::NotFound))
    );
    assert_eq!(claims_before(), 1);

    // Replaced: the original is no longer in force.
    clock.advance(60);
    block_on(move_claim(&store, &clock, old.id, inbox.id, notas.id)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, inbox.id, notas.id)),
        Err(MoveError::NotCurrent)
    );
    assert_eq!(claims_before(), 2);
}

#[test]
fn move_refuses_a_retracted_claim() {
    let (store, clock, msg, old, inbox, notas) = in_inbox();
    clock.advance(60);
    block_on(undo_message(&store, &clock, msg)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, inbox.id, notas.id)),
        Err(MoveError::NotCurrent)
    );
    assert_eq!(block_on(store.claims_of_message(msg)).unwrap().len(), 1);
}

fn project(store: &MemStore, name: &str) -> Entity {
    block_on(store.entity_by_name(EntityKind::Project, name))
        .unwrap()
        .unwrap()
}

fn tasks_of(store: &MemStore, p: &Entity) -> Vec<String> {
    let v = block_on(load_project(store, p.id)).unwrap();
    v.open_tasks.into_iter().map(|c| c.text).collect()
}

#[test]
fn move_replaces_only_the_source_project_and_keeps_the_others() {
    let (store, clock, _, old, inbox, notas) = in_projects(&["inbox", "notas"]);
    let c = block_on(create_project(&store, &clock, "migração")).unwrap();
    clock.advance(60);
    // The item is in inbox and notas; it leaves inbox for migração. Notas and the person stay, in
    // order.
    let new = block_on(move_claim(&store, &clock, old.id, inbox.id, c)).unwrap();
    let new = block_on(store.claim(new)).unwrap().unwrap();
    let expected: Vec<EntityId> = old
        .entities
        .iter()
        .map(|&e| if e == inbox.id { c } else { e })
        .collect();
    assert_eq!(new.entities, expected);
    assert_eq!(tasks_of(&store, &notas), std::slice::from_ref(&old.text));
    assert_eq!(tasks_of(&store, &project(&store, "migração")), [old.text]);
    assert!(tasks_of(&store, &inbox).is_empty());
}

#[test]
fn move_into_a_project_the_claim_is_already_in_leaves_no_duplicate() {
    let (store, clock, _, old, inbox, notas) = in_projects(&["inbox", "notas"]);
    clock.advance(60);
    let new = block_on(move_claim(&store, &clock, old.id, inbox.id, notas.id)).unwrap();
    let new = block_on(store.claim(new)).unwrap().unwrap();
    let expected: Vec<EntityId> = old
        .entities
        .iter()
        .copied()
        .filter(|&e| e != inbox.id)
        .collect();
    assert_eq!(new.entities, expected);
    assert_eq!(tasks_of(&store, &notas).len(), 1);
    assert!(tasks_of(&store, &inbox).is_empty());
}

#[test]
fn move_requires_the_claim_to_be_in_the_source_project() {
    let (store, clock, msg, old, _, notas) = in_inbox();
    let other = block_on(create_project(&store, &clock, "migração")).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, notas.id, other)),
        Err(MoveError::NotInProject)
    );
    assert_eq!(block_on(store.claims_of_message(msg)).unwrap().len(), 1);
}

#[test]
fn move_follows_merges_for_same_project_and_for_the_target() {
    let (store, clock, _, old, _, notas) = in_projects(&["notas", "migração"]);
    let migracao = project(&store, "migração");
    clock.advance(60);
    let alias = block_on(create_project(&store, &clock, "caixa")).unwrap();
    block_on(merge(&store, &clock, alias, notas.id)).unwrap();
    // `alias` became `notas`: the item is already there.
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, notas.id, alias)),
        Err(MoveError::SameProject)
    );
    assert_eq!(
        block_on(move_claim(&store, &clock, old.id, alias, notas.id)),
        Err(MoveError::SameProject)
    );
    // Destination merged into `migração`: saves `migração`, not the old name.
    let velho = block_on(create_project(&store, &clock, "velho")).unwrap();
    block_on(merge(&store, &clock, velho, migracao.id)).unwrap();
    clock.advance(60);
    let new = block_on(move_claim(&store, &clock, old.id, notas.id, velho)).unwrap();
    let new = block_on(store.claim(new)).unwrap().unwrap();
    assert!(new.entities.contains(&migracao.id) && !new.entities.contains(&velho));
}

#[test]
fn move_refuses_a_pending_claim() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (msg, _) = asked(&store, &clock, &model);
    let pending = block_on(store.claims_of_message(msg))
        .unwrap()
        .into_iter()
        .find(|c| c.pending_on.is_some())
        .expect("pending item");
    let notas = project(&store, "notas");
    let other = block_on(create_project(&store, &clock, "migração")).unwrap();
    assert_eq!(
        block_on(move_claim(&store, &clock, pending.id, notas.id, other)),
        Err(MoveError::NotCurrent)
    );
}

/// Finding 5 (project list): the project of the item merged into another shows on the card with the
/// id of the one that remained, so the window marks «está aqui» in the right place.
#[test]
fn the_card_line_gives_the_surviving_project_ids_of_a_merged_project() {
    let (store, clock, msg, _old, _inbox, notas) = in_projects(&["migração"]);
    let migracao = project(&store, "migração");
    block_on(merge(&store, &clock, migracao.id, notas.id)).unwrap();
    let card = block_on(crate::usecases::card_of(&store, msg))
        .unwrap()
        .unwrap();
    assert_eq!(card.lines[0].project_ids, [notas.id]);
}

#[test]
fn an_item_moved_three_times_counts_once_in_the_purge_preview_and_the_search() {
    let (store, clock, msg, old, _, notas) = in_projects(&["notas", "migração", "água viva"]);
    let [a, b] = ["migração", "água viva"].map(|n| project(&store, n));
    let mut id = old.id;
    for (from, to) in [(&notas, &a), (&a, &b), (&b, &notas)] {
        clock.advance(60);
        id = block_on(move_claim(&store, &clock, id, from.id, to.id)).unwrap();
    }
    assert_eq!(block_on(store.claims_of_message(msg)).unwrap().len(), 4);
    let p = block_on(crate::usecases::purge_preview(&store, msg)).unwrap();
    assert_eq!(p.items, 1, "the moved copies are one item");
    let all = block_on(crate::usecases::search(&store, "proposta ação", true, 10)).unwrap();
    let ids: Vec<ClaimId> = all.iter().map(|h| h.claim.id).collect();
    assert_eq!(ids, [id], "the moved item appears through its last copy");
}
