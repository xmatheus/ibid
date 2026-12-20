use super::*;
use crate::item_page::{Step, Who, edited_away, edited_from};
use crate::model::{ClaimKind, RelationKind};
use crate::palette::PaletteQuery;
use crate::project_view::load_project;
use crate::usecases::standings;
use crate::usecases::{
    EditError, conclude_item, edit_claim, find, item_page, move_claim, purge, purge_preview,
    redo_message, retract_item, search, undo_message, unreplace_item,
};

/// A task with a due date in "notas", with a person: (store, clock, message, item, notas).
fn a_task() -> (MemStore, FixedClock, MessageId, Claim, Entity) {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let raw = r#"{"claims":[{"label":"c1","kind":"task","text":"Enviar a proposta de ação ao João","entities":[{"kind":"project","name":"notas"},{"kind":"person","name":"João"}],"due":"2026-12-25","needs_answer":false}],"relations":[],"question":null}"#;
    let model = replying(&[Ok(raw)]);
    let msg = send(
        &store,
        &clock,
        "mandar a proposta de ação pro @João até 25/12 #notas",
    );
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let old = block_on(store.claims_of_message(msg)).unwrap().remove(0);
    (store, clock, msg, old, notas)
}

fn edit(store: &MemStore, clock: &FixedClock, id: ClaimId, text: &str) -> Claim {
    clock.advance(60);
    let new = block_on(edit_claim(store, clock, id, text)).unwrap();
    block_on(store.claim(new)).unwrap().unwrap()
}

fn st(store: &MemStore, c: &Claim) -> Standing {
    block_on(standings(store, std::slice::from_ref(c))).unwrap()[&c.id]
}

fn open_tasks(store: &MemStore, p: &Entity) -> Vec<String> {
    let v = block_on(load_project(store, p.id)).unwrap();
    v.open_tasks.into_iter().map(|c| c.text).collect()
}

#[test]
fn editing_supersedes_with_a_copy_by_the_person_that_only_changes_the_text() {
    let (store, clock, msg, old, notas) = a_task();
    let new = edit(
        &store,
        &clock,
        old.id,
        "  Enviar a proposta de migração ao João \n",
    );
    assert_eq!(new.text, "Enviar a proposta de migração ao João", "trimmed");
    assert_eq!(new.author, Author::User);
    assert_eq!(new.created_at, clock.now());
    assert_eq!(new.device, store.device());
    assert_eq!(
        (
            new.message,
            new.kind,
            &new.entities,
            new.due,
            new.pending_on
        ),
        (msg, ClaimKind::Task, &old.entities, old.due, None)
    );
    let rels = block_on(store.relations_touching(&[old.id])).unwrap();
    assert_eq!(rels.len(), 1);
    assert_eq!(
        (rels[0].kind, rels[0].from, rels[0].to, rels[0].message),
        (RelationKind::Supersedes, new.id, old.id, msg)
    );
    assert_eq!(st(&store, &old), Standing::SupersededBy(new.id));
    assert_eq!(st(&store, &new), Standing::Current);
    assert_eq!(open_tasks(&store, &notas), std::slice::from_ref(&new.text));
}

#[test]
fn edit_refuses_empty_unchanged_unknown_and_not_current_without_writing() {
    let (store, clock, msg, old, _) = a_task();
    let count = || block_on(store.claims_of_message(msg)).unwrap().len();
    clock.advance(60);
    assert_eq!(
        block_on(edit_claim(&store, &clock, old.id, " \n\t ")),
        Err(EditError::Empty)
    );
    assert_eq!(
        block_on(edit_claim(
            &store,
            &clock,
            old.id,
            &format!(" {} ", old.text)
        )),
        Err(EditError::Unchanged)
    );
    let ghost = ClaimId::new(clock.now());
    assert_eq!(
        block_on(edit_claim(&store, &clock, ghost, "Outro texto")),
        Err(EditError::Store(StoreError::NotFound))
    );
    assert_eq!(count(), 1);
    // Already edited: the original is no longer current.
    edit(&store, &clock, old.id, "Enviar a proposta revisada");
    assert_eq!(
        block_on(edit_claim(&store, &clock, old.id, "Mais uma versão")),
        Err(EditError::NotCurrent)
    );
    assert_eq!(count(), 2);
}

#[test]
fn edit_refuses_a_completed_an_undone_and_a_pending_item() {
    let (store, clock, _, old, _) = a_task();
    clock.advance(60);
    block_on(conclude_item(&store, &clock, old.id)).unwrap();
    assert_eq!(
        block_on(edit_claim(&store, &clock, old.id, "Outro texto")),
        Err(EditError::NotCurrent)
    );
    let (store, clock, msg2, old, _) = a_task();
    clock.advance(60);
    block_on(undo_message(&store, &clock, msg2)).unwrap();
    assert_eq!(
        block_on(edit_claim(&store, &clock, old.id, "Outro texto")),
        Err(EditError::NotCurrent)
    );
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (asked_msg, _) = asked(&store, &clock, &model);
    let pending = block_on(store.claims_of_message(asked_msg))
        .unwrap()
        .into_iter()
        .find(|c| c.pending_on.is_some())
        .expect("pending item");
    assert_eq!(
        block_on(edit_claim(&store, &clock, pending.id, "Outro texto")),
        Err(EditError::NotCurrent)
    );
}

#[test]
fn the_history_shows_the_edit_as_its_own_step_on_both_pages() {
    let (store, clock, _, old, _) = a_task();
    let new = edit(&store, &clock, old.id, "Enviar a proposta revisada");
    let page = block_on(item_page(&store, new.id)).unwrap().unwrap();
    assert_eq!(edited_from(&page.line).map(|c| c.id), Some(old.id));
    assert!(!edited_away(&page.line));
    let edited = Step::Edited {
        before: old.text.clone(),
    };
    assert_eq!(
        (page.steps[0].at, &page.steps[0].what, &page.steps[0].who),
        (new.created_at, &edited, &Who::Person)
    );
    // The history continues through the original: saved by the model, written by the person.
    let whats: Vec<&Step> = page.steps.iter().map(|s| &s.what).collect();
    assert_eq!(whats, [&edited, &Step::Stored, &Step::Written]);
    let old_page = block_on(item_page(&store, old.id)).unwrap().unwrap();
    assert!(edited_away(&old_page.line));
    assert_eq!(
        old_page.line.replaced_by.as_ref().map(|c| c.id),
        Some(new.id)
    );
    assert_eq!(old_page.steps[0].what, edited);
    assert!(
        !old_page
            .steps
            .iter()
            .any(|s| matches!(s.what, Step::ReplacedBy(_) | Step::Moved { .. })),
        "an edit is neither a replacement nor a move"
    );
}

#[test]
fn undoing_the_edit_brings_the_old_text_back_and_unreplace_takes_the_copy_out() {
    use crate::item_page::ItemAction;
    let (store, clock, _, old, notas) = a_task();
    let new = edit(&store, &clock, old.id, "Enviar a proposta revisada");
    let page = block_on(item_page(&store, new.id)).unwrap().unwrap();
    assert_eq!(
        page.actions,
        [
            ItemAction::Complete,
            ItemAction::Move,
            ItemAction::Edit,
            ItemAction::Undo
        ]
    );
    clock.advance(60);
    block_on(retract_item(&store, &clock, new.id)).unwrap();
    assert_eq!(st(&store, &new), Standing::Retracted);
    assert_eq!(st(&store, &old), Standing::Current);
    assert_eq!(open_tasks(&store, &notas), std::slice::from_ref(&old.text));
    let back = block_on(item_page(&store, old.id)).unwrap().unwrap();
    assert_eq!(back.steps[0].what, Step::Reopened);
    // «Desfazer a troca» on the edited original: the copy leaves too, no duplicate.
    let new = edit(&store, &clock, old.id, "Enviar a proposta final");
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, old.id)).unwrap();
    assert_eq!(st(&store, &new), Standing::Retracted);
    assert_eq!(open_tasks(&store, &notas), [old.text]);
}

#[test]
fn undoing_redoing_and_purging_the_note_cover_the_edited_copy() {
    let (store, clock, msg, old, notas) = a_task();
    let new = edit(&store, &clock, old.id, "Enviar a proposta revisada");
    clock.advance(60);
    block_on(undo_message(&store, &clock, msg)).unwrap();
    assert_eq!(st(&store, &old), Standing::Retracted);
    assert_eq!(st(&store, &new), Standing::Retracted);
    assert!(open_tasks(&store, &notas).is_empty());
    clock.advance(60);
    block_on(redo_message(&store, &clock, msg)).unwrap();
    assert_eq!(st(&store, &new), Standing::Current);
    assert_eq!(st(&store, &old), Standing::SupersededBy(new.id));
    assert_eq!(open_tasks(&store, &notas), std::slice::from_ref(&new.text));
    let p = block_on(purge_preview(&store, msg)).unwrap();
    assert_eq!(p.items, 1, "the edited copy and its original are one item");
    block_on(purge(&store, &clock, msg)).unwrap();
    assert_eq!(block_on(store.claim(new.id)), Ok(None));
    assert_eq!(block_on(store.claim(old.id)), Ok(None));
}

#[test]
fn an_edited_item_counts_once_in_search_and_in_the_palette() {
    let (store, clock, _, old, _) = a_task();
    let new = edit(&store, &clock, old.id, "Enviar a proposta revisada ao João");
    let ids = |q: &str| -> Vec<ClaimId> {
        block_on(search(&store, q, true, 10))
            .unwrap()
            .into_iter()
            .map(|h| h.claim.id)
            .collect()
    };
    assert_eq!(
        ids("proposta João"),
        [new.id],
        "both match: only the new one"
    );
    assert_eq!(ids("revisada"), [new.id]);
    // Only the old text has it: the old one, once, as no longer current.
    assert_eq!(ids("ação"), [old.id]);
    assert!(
        block_on(search(&store, "ação", false, 10))
            .unwrap()
            .is_empty()
    );
    let found = block_on(find(
        &store,
        &PaletteQuery {
            text: "proposta".into(),
            person: None,
        },
    ))
    .unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].claim.id, new.id);
}

#[test]
fn a_moved_item_can_be_edited_and_an_edited_one_moved() {
    let (store, clock, _, old, notas) = a_task();
    let api = block_on(crate::usecases::create_project(&store, &clock, "api")).unwrap();
    clock.advance(60);
    let moved = block_on(move_claim(&store, &clock, old.id, notas.id, api)).unwrap();
    let edited = edit(&store, &clock, moved, "Enviar a proposta revisada");
    clock.advance(60);
    let back = block_on(move_claim(&store, &clock, edited.id, api, notas.id)).unwrap();
    assert_eq!(open_tasks(&store, &notas), ["Enviar a proposta revisada"]);
    let page = block_on(item_page(&store, back)).unwrap().unwrap();
    let whats: Vec<&Step> = page.steps.iter().map(|s| &s.what).collect();
    assert!(matches!(whats[0], Step::Moved { .. }), "{whats:?}");
    assert!(matches!(whats[1], Step::Edited { .. }), "{whats:?}");
    assert!(matches!(whats[2], Step::Moved { .. }), "{whats:?}");
    assert_eq!(whats.len(), 5, "{whats:?}");
    let p = block_on(purge_preview(&store, old.message)).unwrap();
    assert_eq!(p.items, 1);
}
