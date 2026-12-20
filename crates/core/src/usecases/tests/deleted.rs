//! «Excluídos»: the deleted notes and single items, newest first, each once.

use super::pages::one;
use super::*;
use crate::deleted::Deleted;
use crate::model::ClaimKind;
use crate::usecases::{delete_item, deleted, redo_message, restore_item, undo_message};

fn notas(store: &MemStore) -> EntityId {
    block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id
}

/// What the page lists, as («nota» or «item», text, project).
fn listed(store: &MemStore) -> Vec<(&'static str, String, Vec<String>)> {
    block_on(deleted(store))
        .unwrap()
        .into_iter()
        .map(|d| match d {
            Deleted::Note(n) => ("nota", n.message.text, n.projects),
            Deleted::Item(i) => ("item", i.line.claim.text, i.line.projects),
        })
        .collect()
}

#[test]
fn deleted_lists_whole_notes_and_single_items_newest_first() {
    let (store, clock) = setup();
    let n = notas(&store);
    let a = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração",
        &[n],
        None,
    );
    let b = one(
        &store,
        &clock,
        ClaimKind::Idea,
        "Ação em lote não é só",
        &[n],
        None,
    );
    assert!(listed(&store).is_empty());
    clock.advance(60);
    block_on(undo_message(&store, &clock, a.message)).unwrap();
    clock.advance(60);
    block_on(delete_item(&store, &clock, b.id)).unwrap();
    let note_text = block_on(store.message(a.message)).unwrap().text;
    // `one` writes one item per note: deleting its only item deletes the whole note.
    let b_text = block_on(store.message(b.message)).unwrap().text;
    assert_eq!(
        listed(&store),
        [
            ("nota", b_text, vec!["notas".to_string()]),
            ("nota", note_text, vec!["notas".to_string()]),
        ]
    );
    let at: Vec<_> = block_on(deleted(&store))
        .unwrap()
        .iter()
        .map(Deleted::at)
        .collect();
    assert!(at[0] > at[1], "newest first: {at:?}");
    clock.advance(60);
    block_on(redo_message(&store, &clock, a.message)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, b.id)).unwrap();
    assert!(listed(&store).is_empty());
}

#[test]
fn a_single_item_of_a_note_that_still_holds_is_listed_alone() {
    let (store, clock) = setup();
    let model = replying(&[Ok(TWO)]);
    send(
        &store,
        &clock,
        "Duas coisas do #notas: a migração e a ação.",
    );
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let id = block_on(store.messages(1)).unwrap()[0].id;
    let claims = block_on(store.claims_of_message(id)).unwrap();
    assert_eq!(claims.len(), 2);
    clock.advance(60);
    block_on(delete_item(&store, &clock, claims[0].id)).unwrap();
    let got = listed(&store);
    assert_eq!(got.len(), 1);
    assert_eq!(
        (got[0].0, got[0].1.as_str()),
        ("item", claims[0].text.as_str())
    );
}
