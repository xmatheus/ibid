//! «Excluídos»: the deleted notes and single items, newest first, each once.

use super::pages::one;
use super::*;
use crate::deleted::Deleted;
use crate::model::{ClaimKind, RelationKind};
use crate::usecases::{
    ProjectTrashError, delete_item, delete_project, deleted, redo_message, restore_item,
    restore_project, undo_message,
};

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
            Deleted::Project(p) => ("projeto", p.project.name, vec![]),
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

#[test]
fn a_deleted_project_leaves_with_its_items_and_comes_back_with_them() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let other = block_on(crate::usecases::create_project(&store, &clock, "ação")).unwrap();
    let old = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let new = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, old.id)),
    );
    one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração",
        &[n],
        None,
    );
    let kept = one(&store, &clock, ClaimKind::Fact, "Água viva", &[other], None);
    // An item deleted before stays a single deleted item, apart from the project.
    let gone = one(&store, &clock, ClaimKind::Idea, "Não é só isso", &[n], None);
    clock.advance(60);
    block_on(delete_item(&store, &clock, gone.id)).unwrap();
    let before = current_of_notas(&store);
    clock.advance(60);
    assert_eq!(block_on(delete_project(&store, &clock, n)), Ok(()));
    assert_eq!(
        block_on(store.entity_by_name(EntityKind::Project, "notas")),
        Ok(None)
    );
    // Its items, the superseded one too, are out of force; the other project's stay.
    let ids = [old.id, new.id];
    let st = block_on(crate::usecases::standing::standings(
        &store,
        &block_on(store.claims_of_entity(n)).unwrap(),
    ))
    .unwrap();
    assert!(ids.iter().all(|id| st[id] == Standing::Retracted), "{st:?}");
    let other_items = block_on(store.claims_of_entity(other)).unwrap();
    assert_eq!(other_items, vec![kept]);
    // «Excluídos»: the project as one row with the items that were in force, then the note.
    let rows = block_on(deleted(&store)).unwrap();
    match &rows[..] {
        [Deleted::Project(p), Deleted::Note(n)] => {
            assert_eq!((p.project.name.as_str(), p.items), ("notas", 2));
            assert_eq!(n.message.text, "Não é só isso");
        }
        other => panic!("{other:?}"),
    }
    // Twice: already excluded.
    assert_eq!(
        block_on(delete_project(&store, &clock, n)),
        Err(ProjectTrashError::Store(StoreError::Conflict))
    );
    clock.advance(60);
    assert_eq!(block_on(restore_project(&store, &clock, n)), Ok(()));
    assert_eq!(current_of_notas(&store), before);
    assert_eq!(listed(&store).len(), 1);
}

#[test]
fn restoring_a_project_whose_name_was_taken_says_so() {
    let (store, clock) = setup();
    let n = notas(&store);
    one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração",
        &[n],
        None,
    );
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    clock.advance(60);
    block_on(crate::usecases::create_project(&store, &clock, "Notas")).unwrap();
    assert_eq!(
        block_on(restore_project(&store, &clock, n)),
        Err(ProjectTrashError::Taken {
            name: "notas".into(),
            own: true
        })
    );
    // Renamed, it comes back with its item.
    block_on(crate::usecases::rename_and_restore_project(
        &store,
        &clock,
        n,
        "notas antigas",
    ))
    .unwrap();
    assert_eq!(current_of_notas(&store), Vec::<String>::new());
    let back = block_on(store.entity_by_name(EntityKind::Project, "notas antigas"))
        .unwrap()
        .unwrap();
    assert_eq!(back.id, n);
}

#[test]
fn the_inbox_is_never_deleted() {
    let (store, clock) = setup();
    let inbox = crate::usecases::entities::new_inbox(clock.now());
    block_on(store.add_entity(&inbox)).unwrap();
    assert_eq!(
        block_on(delete_project(&store, &clock, inbox.id)),
        Err(ProjectTrashError::Inbox)
    );
}

#[test]
fn the_exclusions_are_read_once_however_many_deleted_notes() {
    // Two excluded projects, and `notes` notes the person deleted.
    let reads = |notes: usize| {
        let (store, clock) = setup();
        let n = notas(&store);
        clock.advance(60);
        for name in ["ação", "migração"] {
            let p = block_on(crate::usecases::create_project(&store, &clock, name)).unwrap();
            one(&store, &clock, ClaimKind::Fact, "Água viva", &[p], None);
            clock.advance(60);
            block_on(delete_project(&store, &clock, p)).unwrap();
        }
        for _ in 0..notes {
            let c = one(&store, &clock, ClaimKind::Task, "Não é só", &[n], None);
            clock.advance(60);
            block_on(delete_item(&store, &clock, c.id)).unwrap();
        }
        let spy = SpyStore::over(store);
        assert_eq!(block_on(deleted(&spy)).unwrap().len(), 2 + notes);
        spy.entity_reads.load(std::sync::atomic::Ordering::SeqCst)
    };
    assert_eq!(reads(1), reads(4));
}
