//! Complete, reopen, undo the swap, undo and redo a single item.

use super::pages::{Spec, note, one};
use super::*;
use crate::ids::RelationId;
use crate::item_page::ItemAction;
use crate::model::{ClaimKind, RelationKind, RetractionTarget};
use crate::project_view::load_project;
use crate::usecases::item::{
    conclude_plan, delete_plan, reopen_plan, restore_plan, retract_plan, unreplace_plan,
};
use crate::usecases::{
    ItemError, card_of, conclude_item, create_project, delete_item, deleted, item_lines, item_page,
    merge, move_claim, purge_preview, purge_touches, redo_message, reopen_item, restore_item,
    retract_item, sidebar, standings, undo_message, unreplace_item,
};

fn notas(store: &MemStore) -> EntityId {
    block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id
}

fn st(store: &MemStore, c: &Claim) -> Standing {
    block_on(standings(store, std::slice::from_ref(c))).unwrap()[&c.id]
}

fn task(store: &MemStore, clock: &FixedClock, text: &str, projects: &[EntityId]) -> Claim {
    one(store, clock, ClaimKind::Task, text, projects, None)
}

/// Texts of the project's items in force, of any kind.
fn current_in(store: &MemStore, project: EntityId) -> Vec<String> {
    let v = block_on(load_project(store, project)).unwrap();
    let mut out: Vec<String> = [
        &v.decisions,
        &v.open_tasks,
        &v.open_questions,
        &v.facts,
        &v.ideas,
    ]
    .into_iter()
    .flatten()
    .map(|c| c.text.clone())
    .collect();
    out.sort();
    out
}

#[test]
fn conclude_item_completes_an_in_effect_task_by_itself() {
    let (store, clock) = setup();
    let n = notas(&store);
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    let open = || {
        block_on(sidebar(&store))
            .unwrap()
            .1
            .iter()
            .find(|r| r.name == "notas")
            .unwrap()
            .open
    };
    assert_eq!(open(), 1);
    clock.advance(60);
    let rel = block_on(conclude_item(&store, &clock, t.id)).unwrap();
    assert_eq!(st(&store, &t), Standing::ConcludedBy(t.id));
    assert_eq!(open(), 0);
    let rels = block_on(store.relations_touching(&[t.id])).unwrap();
    assert_eq!(rels.len(), 1, "a single relation, not counted twice");
    assert_eq!(
        (rels[0].id, rels[0].kind, rels[0].from, rels[0].to),
        (rel, RelationKind::Concludes, t.id, t.id)
    );
    assert_eq!(rels[0].message, t.message, "the item's own note");
    assert_eq!(rels[0].created_at, clock.now());
    // Already completed: NotCurrent, nothing saved.
    assert_eq!(
        block_on(conclude_item(&store, &clock, t.id)),
        Err(ItemError::NotCurrent)
    );
    assert_eq!(
        block_on(store.relations_touching(&[t.id])).unwrap().len(),
        1
    );
    // The card: completed by hand, without «concludes itself».
    let line = block_on(item_lines(&store, std::slice::from_ref(&t)))
        .unwrap()
        .remove(0);
    assert!(line.completed_by_hand());
    assert!(line.concludes.is_empty());
    let card = block_on(card_of(&store, t.message)).unwrap().unwrap();
    assert!(card.lines[0].completed_by_hand() && card.lines[0].concludes.is_empty());
}

#[test]
fn conclude_item_refuses_a_decision_and_a_replaced_task() {
    let (store, clock) = setup();
    let n = notas(&store);
    let d = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    assert_eq!(
        block_on(conclude_item(&store, &clock, d.id)),
        Err(ItemError::NotATask)
    );
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração e a ação",
        &[n],
        Some((RelationKind::Supersedes, t.id)),
    );
    assert_eq!(
        block_on(conclude_item(&store, &clock, t.id)),
        Err(ItemError::NotCurrent)
    );
    let ghost = ClaimId::new(clock.now());
    assert_eq!(
        block_on(conclude_item(&store, &clock, ghost)),
        Err(ItemError::Store(StoreError::NotFound))
    );
    assert!(
        block_on(store.relations_touching(&[d.id]))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn reopen_item_brings_it_back_once() {
    let (store, clock) = setup();
    let n = notas(&store);
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    assert_eq!(
        block_on(reopen_item(&store, &clock, t.id)),
        Err(ItemError::NothingToUndo)
    );
    clock.advance(60);
    block_on(conclude_item(&store, &clock, t.id)).unwrap();
    clock.advance(60);
    block_on(reopen_item(&store, &clock, t.id)).unwrap();
    assert_eq!(st(&store, &t), Standing::Current);
    assert_eq!(
        block_on(reopen_item(&store, &clock, t.id)),
        Err(ItemError::NothingToUndo)
    );
    // Completed by another note: reopening retracts its relation.
    let done = one(
        &store,
        &clock,
        ClaimKind::Fact,
        "A migração foi revisada",
        &[n],
        Some((RelationKind::Concludes, t.id)),
    );
    assert_eq!(st(&store, &t), Standing::ConcludedBy(done.id));
    clock.advance(60);
    block_on(reopen_item(&store, &clock, t.id)).unwrap();
    assert_eq!(st(&store, &t), Standing::Current);
    assert_eq!(st(&store, &done), Standing::Current);
    // Completing again after reopening: another relation, and reopen again.
    clock.advance(60);
    block_on(conclude_item(&store, &clock, t.id)).unwrap();
    assert_eq!(st(&store, &t), Standing::ConcludedBy(t.id));
}

#[test]
fn unreplace_item_leaves_both_in_effect() {
    let (store, clock) = setup();
    let n = notas(&store);
    let pg = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, pg.id)),
    );
    assert_eq!(
        block_on(unreplace_item(&store, &clock, sqlite.id)),
        Err(ItemError::NotCurrent)
    );
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, pg.id)).unwrap();
    assert_eq!(current_in(&store, n), ["Banco: Postgres", "Banco: SQLite"]);
    assert_eq!(st(&store, &sqlite), Standing::Current);
    assert_eq!(
        block_on(unreplace_item(&store, &clock, pg.id)),
        Err(ItemError::NotCurrent)
    );
}

/// A task in "inbox" moved to "notas": (store, clock, original, copy, inbox, notas).
fn moved() -> (MemStore, FixedClock, Claim, Claim, EntityId, EntityId) {
    let (store, clock) = setup();
    let n = notas(&store);
    let inbox = block_on(create_project(&store, &clock, "caixa de entrada")).unwrap();
    let old = task(&store, &clock, "Enviar a proposta de ação", &[inbox]);
    clock.advance(60);
    let copy = block_on(move_claim(&store, &clock, old.id, inbox, n)).unwrap();
    let copy = block_on(store.claim(copy)).unwrap().unwrap();
    assert_eq!(current_in(&store, inbox), Vec::<String>::new());
    (store, clock, old, copy, inbox, n)
}

#[test]
fn unreplace_item_of_a_move_takes_the_copy_out() {
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, old.id)).unwrap();
    assert_eq!(st(&store, &copy), Standing::Retracted);
    assert_eq!(st(&store, &old), Standing::Current);
    assert_eq!(current_in(&store, inbox), ["Enviar a proposta de ação"]);
    assert_eq!(current_in(&store, n), Vec::<String>::new());
}

#[test]
fn unreplace_item_of_a_move_is_blocked_when_another_note_replaced_the_copy() {
    let (store, clock, old, copy, _, n) = moved();
    let other = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Enviar a proposta revisada",
        &[n],
        Some((RelationKind::Supersedes, copy.id)),
    );
    assert_eq!(
        block_on(unreplace_item(&store, &clock, old.id)),
        Err(ItemError::Blocked { by: other.id })
    );
    assert_eq!(st(&store, &old), Standing::SupersededBy(copy.id));
}

#[test]
fn retract_item_on_the_moved_copy_undoes_the_move_and_restore_item_redoes_it() {
    let (store, clock, old, copy, inbox, n) = moved();
    assert_eq!(
        block_on(restore_item(&store, &clock, copy.id)),
        Err(ItemError::NothingToUndo)
    );
    clock.advance(60);
    block_on(retract_item(&store, &clock, copy.id)).unwrap();
    assert_eq!(st(&store, &copy), Standing::Retracted);
    assert_eq!(st(&store, &old), Standing::Current);
    assert_eq!(current_in(&store, inbox), ["Enviar a proposta de ação"]);
    assert_eq!(current_in(&store, n), Vec::<String>::new());
    assert_eq!(
        block_on(retract_item(&store, &clock, copy.id)),
        Err(ItemError::NothingToUndo)
    );
    clock.advance(60);
    block_on(restore_item(&store, &clock, copy.id)).unwrap();
    assert_eq!(st(&store, &copy), Standing::Current);
    assert_eq!(st(&store, &old), Standing::SupersededBy(copy.id));
    assert_eq!(current_in(&store, n), ["Enviar a proposta de ação"]);
    assert_eq!(current_in(&store, inbox), Vec::<String>::new());
}

#[test]
fn delete_item_on_the_moved_copy_takes_the_item_out_of_both_projects_and_restore_brings_it_back() {
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    block_on(delete_item(&store, &clock, copy.id)).unwrap();
    assert_eq!(st(&store, &copy), Standing::Retracted);
    assert_eq!(st(&store, &old), Standing::Retracted);
    assert_eq!(current_in(&store, inbox), Vec::<String>::new());
    assert_eq!(current_in(&store, n), Vec::<String>::new());
    // Its note had only this item: the note is listed, once, where the item was last.
    let listed: Vec<Vec<String>> = block_on(deleted(&store))
        .unwrap()
        .into_iter()
        .map(|d| match d {
            crate::deleted::Deleted::Note(n) => n.projects,
            crate::deleted::Deleted::Item(i) => panic!("a single item: {i:?}"),
            crate::deleted::Deleted::Project(p) => panic!("a project: {p:?}"),
        })
        .collect();
    assert_eq!(listed, [vec!["notas".to_string()]]);
    clock.advance(60);
    block_on(restore_item(&store, &clock, copy.id)).unwrap();
    assert_eq!(st(&store, &copy), Standing::Current);
    assert_eq!(st(&store, &old), Standing::SupersededBy(copy.id));
    assert_eq!(current_in(&store, n), ["Enviar a proposta de ação"]);
    assert_eq!(current_in(&store, inbox), Vec::<String>::new());
    assert!(block_on(deleted(&store)).unwrap().is_empty());
}

#[test]
fn delete_item_on_an_item_that_is_not_a_copy_writes_what_retract_item_writes() {
    let (store, clock) = setup();
    let n = notas(&store);
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    let at = clock.now();
    let targets = |rs: Vec<crate::model::Retraction>| -> Vec<RetractionTarget> {
        rs.into_iter().map(|r| r.target).collect()
    };
    assert_eq!(
        targets(block_on(delete_plan(&store, t.id, at)).unwrap()),
        targets(block_on(retract_plan(&store, t.id, at)).unwrap())
    );
}

#[test]
fn restore_item_is_blocked_when_the_original_moved_again() {
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    block_on(retract_item(&store, &clock, copy.id)).unwrap();
    let other_project = block_on(create_project(&store, &clock, "migração")).unwrap();
    clock.advance(60);
    let again = block_on(move_claim(&store, &clock, old.id, inbox, other_project)).unwrap();
    // Redoing the first change would put the item in two projects.
    assert_eq!(
        block_on(restore_item(&store, &clock, copy.id)),
        Err(ItemError::Blocked { by: again })
    );
    assert_eq!(current_in(&store, n), Vec::<String>::new());
}

#[test]
fn retract_item_is_blocked_when_another_note_replaced_the_item() {
    let (store, clock) = setup();
    let n = notas(&store);
    let pg = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, pg.id)),
    );
    assert_eq!(
        block_on(retract_item(&store, &clock, pg.id)),
        Err(ItemError::Blocked { by: sqlite.id })
    );
    assert_eq!(block_on(store.retractions()).unwrap(), vec![]);
    // Completed by hand: not in force, but the completion itself does not block like another note.
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    block_on(conclude_item(&store, &clock, t.id)).unwrap();
    assert_eq!(
        block_on(retract_item(&store, &clock, t.id)),
        Err(ItemError::NotCurrent)
    );
}

#[test]
fn retract_item_takes_the_item_and_what_it_replaced_comes_back() {
    let (store, clock) = setup();
    let n = notas(&store);
    let pg = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, pg.id)),
    );
    clock.advance(60);
    block_on(retract_item(&store, &clock, sqlite.id)).unwrap();
    assert_eq!(current_in(&store, n), ["Banco: Postgres"]);
    // The item and the relation going out of it, in one write.
    assert_eq!(block_on(store.retractions()).unwrap().len(), 2);
    clock.advance(60);
    block_on(restore_item(&store, &clock, sqlite.id)).unwrap();
    assert_eq!(current_in(&store, n), ["Banco: SQLite"]);
}

#[test]
fn restore_item_leaves_a_replacement_undone_by_hand_undone() {
    let (store, clock) = setup();
    let n = notas(&store);
    let pg = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, pg.id)),
    );
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, pg.id)).unwrap();
    clock.advance(60);
    block_on(retract_item(&store, &clock, sqlite.id)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, sqlite.id)).unwrap();
    assert_eq!(current_in(&store, n), ["Banco: Postgres", "Banco: SQLite"]);
}

#[test]
fn moving_into_a_merged_project_lands_in_the_survivor() {
    let (store, clock) = setup();
    let n = notas(&store);
    let site = block_on(create_project(&store, &clock, "site")).unwrap();
    let portal = block_on(create_project(&store, &clock, "portal")).unwrap();
    let t = task(&store, &clock, "Trocar a fonte do portal", &[n]);
    // The list was read with "site"; then "site" was merged into "portal".
    block_on(merge(&store, &clock, site, portal)).unwrap();
    clock.advance(60);
    let copy = block_on(move_claim(&store, &clock, t.id, n, site)).unwrap();
    let copy = block_on(store.claim(copy)).unwrap().unwrap();
    assert_eq!(copy.entities, vec![portal]);
    assert_eq!(current_in(&store, portal), ["Trocar a fonte do portal"]);
}

#[test]
fn undoing_the_note_of_a_task_completed_by_hand_and_redoing_it_leaves_it_completed() {
    let (store, clock) = setup();
    let n = notas(&store);
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    clock.advance(60);
    block_on(conclude_item(&store, &clock, t.id)).unwrap();
    // Completing by hand does not make the item block undoing its own note.
    clock.advance(60);
    let undone = block_on(undo_message(&store, &clock, t.message)).unwrap();
    assert_eq!(undone.len(), 2, "the item and the completion relation");
    assert_eq!(st(&store, &t), Standing::Retracted);
    clock.advance(60);
    block_on(redo_message(&store, &clock, t.message)).unwrap();
    assert_eq!(st(&store, &t), Standing::ConcludedBy(t.id));
    // Deleting the note: its relation to itself brings nothing back and does not touch another
    // note.
    let preview = block_on(purge_preview(&store, t.message)).unwrap();
    assert_eq!((preview.items, preview.comes_back.len()), (1, 0));
    assert_eq!(block_on(purge_touches(&store, t.message)), Ok(vec![]));
}

/// Each item with the state that names it, in a single database.
struct Scene {
    store: MemStore,
    clock: FixedClock,
    items: Vec<(&'static str, ClaimId)>,
}

fn scene() -> Scene {
    let (store, clock) = setup();
    let n = notas(&store);
    let inbox = block_on(create_project(&store, &clock, "caixa de entrada")).unwrap();
    let mut items = Vec::new();
    let current = task(&store, &clock, "Revisar a migração", &[n]);
    items.push(("task in force", current.id));
    let decision = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    items.push(("replaced decision", decision.id));
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, decision.id)),
    );
    items.push(("decision in force", sqlite.id));
    let by_hand = task(&store, &clock, "Marcar as fotos", &[n]);
    clock.advance(60);
    block_on(conclude_item(&store, &clock, by_hand.id)).unwrap();
    items.push(("completed by hand", by_hand.id));
    let by_note = task(&store, &clock, "Ligar para o João", &[n]);
    one(
        &store,
        &clock,
        ClaimKind::Fact,
        "O João atendeu",
        &[n],
        Some((RelationKind::Concludes, by_note.id)),
    );
    items.push(("completed by another note", by_note.id));
    let old = task(&store, &clock, "Enviar a proposta", &[inbox]);
    clock.advance(60);
    let copy = block_on(move_claim(&store, &clock, old.id, inbox, n)).unwrap();
    items.push(("movida", old.id));
    items.push(("moved copy", copy));
    let gone = task(&store, &clock, "Trocar a fonte", &[n]);
    clock.advance(60);
    block_on(retract_item(&store, &clock, gone.id)).unwrap();
    items.push(("desfeita", gone.id));
    // Undone, but what it replaced was replaced by another note: redo blocks.
    let a = one(&store, &clock, ClaimKind::Idea, "Atas em texto", &[n], None);
    let b = one(
        &store,
        &clock,
        ClaimKind::Idea,
        "Atas em áudio",
        &[n],
        Some((RelationKind::Supersedes, a.id)),
    );
    clock.advance(60);
    block_on(retract_item(&store, &clock, b.id)).unwrap();
    one(
        &store,
        &clock,
        ClaimKind::Idea,
        "Atas em vídeo",
        &[n],
        Some((RelationKind::Supersedes, a.id)),
    );
    items.push(("desfeita e bloqueada", b.id));
    // Moved, and the copy was replaced by another note: undoing the swap blocks.
    let old2 = task(&store, &clock, "Pagar o boleto", &[inbox]);
    clock.advance(60);
    let copy2 = block_on(move_claim(&store, &clock, old2.id, inbox, n)).unwrap();
    one(
        &store,
        &clock,
        ClaimKind::Task,
        "Pagar o boleto pelo email novo",
        &[n],
        Some((RelationKind::Supersedes, copy2)),
    );
    items.push(("movida e bloqueada", old2.id));
    let specs: [Spec; 1] = [(ClaimKind::Task, "Remarcar a apresentação", &[], None)];
    let pending = note(&store, &clock, &specs, Some("Qual apresentação?")).remove(0);
    items.push(("pendente", pending.id));
    clock.advance(60);
    Scene {
        store,
        clock,
        items,
    }
}

async fn accepts(store: &MemStore, clock: &FixedClock, id: ClaimId, a: ItemAction) -> bool {
    let at = clock.now();
    match a {
        ItemAction::Complete => conclude_plan(store, id, at).await.is_ok(),
        ItemAction::Reopen => reopen_plan(store, id, at).await.is_ok(),
        ItemAction::Unreplace => unreplace_plan(store, id, at).await.is_ok(),
        ItemAction::Undo => delete_plan(store, id, at).await.is_ok(),
        ItemAction::Redo => restore_plan(store, id, at).await.is_ok(),
        ItemAction::Move | ItemAction::Edit => {
            let c = store.claim(id).await.unwrap().unwrap();
            standings(store, &[c]).await.unwrap()[&id] == Standing::Current
        }
    }
}

async fn act(
    store: &MemStore,
    clock: &FixedClock,
    id: ClaimId,
    a: ItemAction,
) -> Result<(), ItemError> {
    match a {
        ItemAction::Complete => conclude_item(store, clock, id).await.map(|_| ()),
        ItemAction::Reopen => reopen_item(store, clock, id).await,
        ItemAction::Unreplace => unreplace_item(store, clock, id).await,
        ItemAction::Undo => delete_item(store, clock, id).await,
        ItemAction::Redo => restore_item(store, clock, id).await,
        ItemAction::Move | ItemAction::Edit => unreachable!(),
    }
}

#[test]
fn retract_item_refuses_an_item_waiting_on_an_open_question() {
    let s = scene();
    let id = s.items.iter().find(|i| i.0 == "pendente").unwrap().1;
    assert_eq!(
        block_on(retract_item(&s.store, &s.clock, id)),
        Err(ItemError::AwaitingAnswer)
    );
}

#[test]
fn the_panel_offers_exactly_the_actions_core_accepts() {
    use ItemAction::*;
    let want: [(&str, &[ItemAction]); 11] = [
        ("task in force", &[Complete, Move, Edit, Undo]),
        ("replaced decision", &[Unreplace]),
        ("decision in force", &[Move, Edit, Undo]),
        ("completed by hand", &[Reopen]),
        ("completed by another note", &[Reopen]),
        ("movida", &[Unreplace]),
        ("moved copy", &[Complete, Move, Edit, Undo]),
        ("desfeita", &[Redo]),
        ("desfeita e bloqueada", &[]),
        ("movida e bloqueada", &[]),
        ("pendente", &[]),
    ];
    let s = scene();
    assert_eq!(s.items.len(), want.len());
    for (name, id) in &s.items {
        let page = block_on(item_page(&s.store, *id)).unwrap().unwrap();
        let expected = want.iter().find(|w| w.0 == *name).unwrap().1;
        assert_eq!(page.actions, expected, "{name}");
        for a in [Complete, Reopen, Unreplace, Undo, Redo] {
            assert_eq!(
                block_on(accepts(&s.store, &s.clock, *id, a)),
                page.actions.contains(&a),
                "{name}: {a:?}"
            );
        }
    }
    // Each offered action really writes, in a fresh scene every time.
    for (name, actions) in &want {
        for a in actions.iter().filter(|a| !matches!(a, Move | Edit)) {
            let s = scene();
            let id = s.items.iter().find(|i| i.0 == *name).unwrap().1;
            let before = block_on(s.store.retractions()).unwrap().len()
                + block_on(s.store.relations_touching(&[id])).unwrap().len();
            assert_eq!(
                block_on(act(&s.store, &s.clock, id, *a)),
                Ok(()),
                "{name}: {a:?}"
            );
            let after = block_on(s.store.retractions()).unwrap().len()
                + block_on(s.store.relations_touching(&[id])).unwrap().len();
            assert!(after > before, "{name}: {a:?} wrote");
        }
    }
}

#[test]
fn redoing_a_note_does_not_undo_a_reopening_or_an_unreplace_made_by_hand() {
    let (store, clock) = setup();
    let n = notas(&store);
    let t = task(&store, &clock, "Revisar a migração", &[n]);
    clock.advance(60);
    block_on(conclude_item(&store, &clock, t.id)).unwrap();
    clock.advance(60);
    block_on(reopen_item(&store, &clock, t.id)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, t.message)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, t.message)).unwrap();
    assert_eq!(st(&store, &t), Standing::Current, "reopened stays reopened");
    // A swap undone by hand also stays undone.
    let pg = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, pg.id)),
    );
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, pg.id)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, sqlite.message)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, sqlite.message)).unwrap();
    assert_eq!(
        current_in(&store, n),
        ["Banco: Postgres", "Banco: SQLite", "Revisar a migração"]
    );
}

#[test]
fn redoing_a_note_does_not_bring_back_a_move_undone_before_another_move() {
    use crate::usecases::UndoError;
    // In four steps: move, undo the change, move again, redo the note.
    let (store, clock, old, copy, inbox, _) = moved();
    clock.advance(60);
    block_on(retract_item(&store, &clock, copy.id)).unwrap();
    let web = block_on(create_project(&store, &clock, "web")).unwrap();
    clock.advance(60);
    let again = block_on(move_claim(&store, &clock, old.id, inbox, web)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(redo_message(&store, &clock, old.message)),
        Err(UndoError::Blocked { by: again })
    );
    assert_eq!(st(&store, &copy), Standing::Retracted);
    // In five: undoing the whole note and redoing brings back only what the undo removed.
    clock.advance(60);
    block_on(undo_message(&store, &clock, old.message)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, old.message)).unwrap();
    let again = block_on(store.claim(again)).unwrap().unwrap();
    assert_eq!(st(&store, &again), Standing::Current);
    assert_eq!(st(&store, &copy), Standing::Retracted, "a single copy");
    assert_eq!(st(&store, &old), Standing::SupersededBy(again.id));
}

#[test]
fn redoing_a_note_does_not_remove_a_completion_by_hand() {
    use crate::usecases::UndoError;
    let (store, clock, old, copy, _, _) = moved();
    clock.advance(60);
    block_on(retract_item(&store, &clock, copy.id)).unwrap();
    clock.advance(60);
    block_on(conclude_item(&store, &clock, old.id)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(redo_message(&store, &clock, old.message)),
        Err(UndoError::Blocked { by: old.id })
    );
    assert_eq!(
        block_on(restore_item(&store, &clock, copy.id)),
        Err(ItemError::Blocked { by: old.id }),
        "the item and the note refuse alike"
    );
    assert_eq!(st(&store, &old), Standing::ConcludedBy(old.id));
}

#[test]
fn unreplacing_a_move_is_blocked_when_the_copy_was_completed_by_hand() {
    let (store, clock, old, copy, _, _) = moved();
    clock.advance(60);
    block_on(conclude_item(&store, &clock, copy.id)).unwrap();
    assert_eq!(
        block_on(unreplace_item(&store, &clock, old.id)),
        Err(ItemError::Blocked { by: copy.id })
    );
    assert_eq!(st(&store, &copy), Standing::ConcludedBy(copy.id));
}

#[test]
fn reopening_twice_retracts_only_the_live_completion() {
    let (store, clock) = setup();
    let t = task(&store, &clock, "Revisar a migração", &[notas(&store)]);
    for _ in 0..2 {
        clock.advance(60);
        block_on(conclude_item(&store, &clock, t.id)).unwrap();
        clock.advance(60);
        let before = block_on(store.retractions()).unwrap().len();
        block_on(reopen_item(&store, &clock, t.id)).unwrap();
        assert_eq!(block_on(store.retractions()).unwrap().len(), before + 1);
    }
}

#[test]
fn an_item_that_left_with_its_question_is_not_restored() {
    use crate::usecases::dismiss;
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (msg, q) = asked(&store, &clock, &model);
    let pending = block_on(store.claims_of_message(msg))
        .unwrap()
        .into_iter()
        .find(|c| c.pending_on.is_some())
        .unwrap();
    clock.advance(60);
    block_on(dismiss(&store, &clock, q)).unwrap();
    assert_eq!(st(&store, &pending), Standing::Retracted);
    assert_eq!(
        block_on(restore_item(&store, &clock, pending.id)),
        Err(ItemError::NothingToUndo)
    );
}

#[test]
fn retract_item_on_an_item_replaced_in_its_own_note_is_not_current() {
    let (store, clock, old, copy, _, _) = moved();
    assert_eq!(
        block_on(retract_item(&store, &clock, old.id)),
        Err(ItemError::NotCurrent)
    );
    let other = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Enviar a proposta revisada",
        &[],
        Some((RelationKind::Supersedes, copy.id)),
    );
    assert_eq!(
        block_on(retract_item(&store, &clock, copy.id)),
        Err(ItemError::Blocked { by: other.id })
    );
}

#[test]
fn restoring_a_move_undone_before_another_move_and_redoing_the_note_leaves_one_copy() {
    use crate::usecases::UndoError;
    // move, undo the change, move again, undo the note, redo the first change,
    // redo the note: both copies would be in force.
    let (store, clock, old, copy, inbox, _) = moved();
    clock.advance(60);
    block_on(retract_item(&store, &clock, copy.id)).unwrap();
    let web = block_on(create_project(&store, &clock, "web")).unwrap();
    clock.advance(60);
    let again = block_on(move_claim(&store, &clock, old.id, inbox, web)).unwrap();
    let again = block_on(store.claim(again)).unwrap().unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, old.message)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, copy.id)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(redo_message(&store, &clock, old.message)),
        Err(UndoError::Blocked { by: copy.id })
    );
    assert_eq!(st(&store, &again), Standing::Retracted, "a single copy");
    assert_eq!(st(&store, &copy), Standing::Current);
}

#[test]
fn restoring_the_second_move_after_unreplacing_both_is_blocked_by_the_original() {
    // move, move the copy back, undo both swaps, redo the second change: the
    // original and the second copy would be in force together.
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    let back = block_on(move_claim(&store, &clock, copy.id, n, inbox)).unwrap();
    let back = block_on(store.claim(back)).unwrap().unwrap();
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, copy.id)).unwrap();
    clock.advance(60);
    block_on(unreplace_item(&store, &clock, old.id)).unwrap();
    assert_eq!(st(&store, &old), Standing::Current);
    clock.advance(60);
    assert_eq!(
        block_on(restore_item(&store, &clock, back.id)),
        Err(ItemError::Blocked { by: old.id })
    );
    let page = block_on(item_page(&store, back.id)).unwrap().unwrap();
    assert!(!page.actions.contains(&ItemAction::Redo));
    assert_eq!(st(&store, &back), Standing::Retracted);
    // In order: the first change comes back, and then the second.
    block_on(restore_item(&store, &clock, copy.id)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, back.id)).unwrap();
    assert_eq!(st(&store, &old), Standing::SupersededBy(copy.id));
    assert_eq!(st(&store, &copy), Standing::SupersededBy(back.id));
    assert_eq!(st(&store, &back), Standing::Current);
}

#[test]
fn restoring_the_original_and_then_the_second_copy_of_an_undone_note_brings_the_lineage_back() {
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    let back = block_on(move_claim(&store, &clock, copy.id, n, inbox)).unwrap();
    let back = block_on(store.claim(back)).unwrap().unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, old.message)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, old.id)).unwrap();
    clock.advance(60);
    // The copy it came from comes back with it (deleted in the same act): the item holds once.
    block_on(restore_item(&store, &clock, back.id)).unwrap();
    assert_eq!(st(&store, &back), Standing::Current);
    assert_eq!(st(&store, &copy), Standing::SupersededBy(back.id));
    assert_eq!(st(&store, &old), Standing::SupersededBy(copy.id));
    assert_eq!(current_in(&store, inbox), ["Enviar a proposta de ação"]);
    assert_eq!(current_in(&store, n), Vec::<String>::new());
}

#[test]
fn redoing_a_note_leaves_out_the_relation_of_an_item_dismissed_with_its_question() {
    use crate::usecases::dismiss;
    let (store, clock) = setup();
    let n = notas(&store);
    let k = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    // A note with one item in force and another pending that replaces K.
    clock.advance(60);
    let now = clock.now();
    let m = Message {
        id: MessageId::new(now),
        device: store.device(),
        text: "Atas em texto; banco: SQLite?".into(),
        sent_at: now,
        attachments: vec![],
    };
    block_on(store.add_message(&m, &[])).unwrap();
    let q = Question {
        id: QuestionId::new(now),
        message: m.id,
        text: "SQLite mesmo?".into(),
        options: vec![],
    };
    let claim = |text: &str, kind, pending_on| Claim {
        id: ClaimId::new(now),
        device: store.device(),
        message: m.id,
        kind,
        text: text.into(),
        entities: vec![n],
        created_at: now,
        due: None,
        author: fake_author(),
        pending_on,
    };
    let firm = claim("Atas em texto", ClaimKind::Idea, None);
    let pending = claim("Banco: SQLite", ClaimKind::Decision, Some(q.id));
    let rel = Relation {
        id: RelationId::new(now),
        kind: RelationKind::Supersedes,
        from: pending.id,
        to: k.id,
        message: m.id,
        created_at: now,
    };
    block_on(store.commit_batch(&StructureBatch {
        message: m.id,
        claims: vec![firm.clone(), pending.clone()],
        new_entities: vec![],
        relations: vec![rel.clone()],
        question: Some(q.clone()),
        retractions: vec![],
        answers: None,
        next: MessageState::AwaitingAnswer,
        at: now,
    }))
    .unwrap();
    clock.advance(60);
    block_on(dismiss(&store, &clock, q.id)).unwrap();
    let other = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: MySQL",
        &[n],
        Some((RelationKind::Supersedes, k.id)),
    );
    clock.advance(60);
    block_on(undo_message(&store, &clock, m.id)).unwrap();
    clock.advance(60);
    assert_eq!(block_on(redo_message(&store, &clock, m.id)), Ok(()));
    assert_eq!(st(&store, &firm), Standing::Current);
    assert_eq!(st(&store, &k), Standing::SupersededBy(other.id));
    // The relation of the discarded item stays retracted: it does not come back without the item it
    // leaves from.
    let rs = block_on(store.retractions()).unwrap();
    assert!(
        crate::state::active_retractions(&rs)
            .iter()
            .any(|r| r.target == RetractionTarget::Relation(rel.id))
    );
}

/// «Banco: Postgres» replaced by two items of a single note: (store, clock, Postgres,
/// SQLite, «Sem servidor de banco», notas).
fn siblings() -> (MemStore, FixedClock, Claim, Claim, Claim, EntityId) {
    let (store, clock) = setup();
    let n = notas(&store);
    let pg = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    let rel = Some((RelationKind::Supersedes, pg.id));
    let specs: [Spec; 2] = [
        (ClaimKind::Decision, "Banco: SQLite", &[], rel),
        (ClaimKind::Decision, "Sem servidor de banco", &[], rel),
    ];
    let mut both = note(&store, &clock, &specs, None);
    let none = both.pop().unwrap();
    let sqlite = both.pop().unwrap();
    clock.advance(60);
    block_on(retract_item(&store, &clock, sqlite.id)).unwrap();
    assert_eq!(st(&store, &pg), Standing::SupersededBy(none.id));
    clock.advance(60);
    (store, clock, pg, sqlite, none, n)
}

#[test]
fn items_of_one_note_replacing_the_same_item_do_not_block_restoring_each_other() {
    let (store, clock, pg, sqlite, none, _) = siblings();
    let page = block_on(item_page(&store, sqlite.id)).unwrap().unwrap();
    assert_eq!(page.actions, [ItemAction::Redo]);
    block_on(restore_item(&store, &clock, sqlite.id)).unwrap();
    assert_eq!(st(&store, &sqlite), Standing::Current);
    assert_eq!(st(&store, &none), Standing::Current);
    assert!(matches!(st(&store, &pg), Standing::SupersededBy(_)));
}

#[test]
fn items_of_one_note_replacing_the_same_item_do_not_block_redoing_the_note() {
    let (store, clock, pg, sqlite, none, _) = siblings();
    block_on(redo_message(&store, &clock, sqlite.message)).unwrap();
    assert_eq!(st(&store, &sqlite), Standing::Current);
    assert_eq!(st(&store, &none), Standing::Current);
    assert!(matches!(st(&store, &pg), Standing::SupersededBy(_)));
}

/// A note with the task T and the item X that replaces (or completes) it inside the same note:
/// (T, X).
fn in_note(store: &MemStore, clock: &FixedClock, kind: RelationKind) -> (Claim, Claim) {
    let n = notas(store);
    clock.advance(60);
    let now = clock.now();
    let m = Message {
        id: MessageId::new(now),
        device: store.device(),
        text: "Revisar a migração; revisar também a ação".into(),
        sent_at: now,
        attachments: vec![],
    };
    block_on(store.add_message(&m, &[])).unwrap();
    let claim = |kind, text: &str| Claim {
        id: ClaimId::new(now),
        device: store.device(),
        message: m.id,
        kind,
        text: text.into(),
        entities: vec![n],
        created_at: now,
        due: None,
        author: fake_author(),
        pending_on: None,
    };
    let t = claim(ClaimKind::Task, "Revisar a migração");
    let x = match kind {
        RelationKind::Concludes => claim(ClaimKind::Fact, "A migração foi revisada"),
        _ => claim(ClaimKind::Task, "Revisar a migração e a ação"),
    };
    block_on(store.commit_batch(&StructureBatch {
        message: m.id,
        claims: vec![t.clone(), x.clone()],
        new_entities: vec![],
        relations: vec![Relation {
            id: RelationId::new(now),
            kind,
            from: x.id,
            to: t.id,
            message: m.id,
            created_at: now,
        }],
        question: None,
        retractions: vec![],
        answers: None,
        next: MessageState::Structured,
        at: now,
    }))
    .unwrap();
    (t, x)
}

#[test]
fn restoring_an_item_is_blocked_by_the_moved_copy_of_what_it_replaced_in_its_note() {
    use crate::usecases::UndoError;
    for kind in [RelationKind::Supersedes, RelationKind::Concludes] {
        let (store, clock) = setup();
        let n = notas(&store);
        let api = block_on(create_project(&store, &clock, "api")).unwrap();
        let (t, x) = in_note(&store, &clock, kind);
        clock.advance(60);
        block_on(retract_item(&store, &clock, x.id)).unwrap();
        clock.advance(60);
        let c = block_on(move_claim(&store, &clock, t.id, n, api)).unwrap();
        clock.advance(60);
        assert_eq!(
            block_on(restore_item(&store, &clock, x.id)),
            Err(ItemError::Blocked { by: c }),
            "{kind:?}"
        );
        assert_eq!(
            block_on(redo_message(&store, &clock, x.message)),
            Err(UndoError::Blocked { by: c }),
            "{kind:?}"
        );
        assert_eq!(st(&store, &x), Standing::Retracted);
        assert_eq!(st(&store, &t), Standing::SupersededBy(c));
    }
}

/// A step of the search: move item `i` to project `p`, a panel action on item `i`,
/// undo or redo the note.
#[derive(Debug, Clone, Copy)]
enum Step {
    Move(usize, usize),
    Item(usize, ItemAction),
    Undo,
    Redo,
}

/// Where the search starts: a single task, or a note with T and X, X replacing T.
#[derive(Debug, Clone, Copy)]
enum Start {
    OneTask,
    InNote,
}

struct World {
    start: Start,
    store: MemStore,
    clock: FixedClock,
    /// The note's items and the copies, in the order they were created.
    ids: Vec<ClaimId>,
    projects: [EntityId; 2],
    message: MessageId,
}

fn play(start: Start, path: &[Step]) -> World {
    let (store, clock) = setup();
    let n = notas(&store);
    let api = block_on(create_project(&store, &clock, "api")).unwrap();
    let web = block_on(create_project(&store, &clock, "web")).unwrap();
    let (ids, message) = match start {
        Start::OneTask => {
            let t = task(&store, &clock, "Revisar a migração", &[n]);
            (vec![t.id], t.message)
        }
        Start::InNote => {
            let (t, x) = in_note(&store, &clock, RelationKind::Supersedes);
            (vec![t.id, x.id], t.message)
        }
    };
    let mut w = World {
        start,
        store,
        clock,
        ids,
        projects: [api, web],
        message,
    };
    for s in path {
        apply(&mut w, *s).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    }
    w
}

fn apply(w: &mut World, s: Step) -> Result<(), String> {
    w.clock.advance(60);
    let (store, clock) = (&w.store, &w.clock);
    match s {
        Step::Move(i, p) => {
            let from = block_on(store.claim(w.ids[i])).unwrap().unwrap().entities[0];
            let id = block_on(move_claim(store, clock, w.ids[i], from, w.projects[p]))
                .map_err(|e| format!("{e:?}"))?;
            w.ids.push(id);
            Ok(())
        }
        Step::Item(i, a) => block_on(act(store, clock, w.ids[i], a)).map_err(|e| format!("{e:?}")),
        Step::Undo => block_on(undo_message(store, clock, w.message))
            .map(|_| ())
            .map_err(|e| format!("{e:?}")),
        Step::Redo => block_on(redo_message(store, clock, w.message)).map_err(|e| format!("{e:?}")),
    }
}

/// What an accepted step must change: items, relations and retractions saved.
fn footprint(w: &World) -> usize {
    w.ids.len()
        + block_on(w.store.relations_touching(&w.ids)).unwrap().len()
        + block_on(w.store.retractions()).unwrap().len()
}

fn claims_of(w: &World) -> Vec<Claim> {
    w.ids
        .iter()
        .map(|id| block_on(w.store.claim(*id)).unwrap().unwrap())
        .collect()
}

/// The steps the core accepts now, by the checks that do not write.
fn accepted(w: &World) -> Vec<Step> {
    use crate::usecases::undo::{redo_plan, undo_plan};
    use ItemAction::*;
    let (store, clock) = (&w.store, &w.clock);
    let mut out = Vec::new();
    for (i, c) in claims_of(w).iter().enumerate() {
        for p in 0..w.projects.len() {
            if c.entities[0] != w.projects[p] && block_on(accepts(store, clock, c.id, Move)) {
                out.push(Step::Move(i, p));
            }
        }
        for a in [Complete, Reopen, Unreplace, Undo, Redo] {
            if block_on(accepts(store, clock, c.id, a)) {
                out.push(Step::Item(i, a));
            }
        }
    }
    if block_on(undo_plan(store, w.message, clock.now())).is_ok() {
        out.push(Step::Undo);
    }
    if block_on(redo_plan(store, w.message, clock.now())).is_ok() {
        out.push(Step::Redo);
    }
    out
}

/// Only one item in force per lineage (an item and its copies), no item replaced or
/// completed by two, and the panel offers exactly what the core accepts.
fn check(w: &World, path: &[Step]) {
    use ItemAction::*;
    let claims = claims_of(w);
    let sts = block_on(standings(&w.store, &claims)).unwrap();
    let in_effect = |id: &ClaimId| matches!(sts[id], Standing::Current | Standing::ConcludedBy(_));
    let rs = block_on(w.store.retractions()).unwrap();
    let active = crate::state::active_retractions(&rs);
    let rels = block_on(w.store.relations_touching(&w.ids)).unwrap();
    let claim = |id: ClaimId| claims.iter().find(|c| c.id == id).unwrap();
    // The lineage of an item: the original the changes came from.
    let origin = |mut id: ClaimId| {
        while let Some(r) = rels.iter().find(|r| {
            r.from == id
                && r.kind == RelationKind::Supersedes
                && crate::item_page::is_move(claim(r.from), claim(r.to))
        }) {
            id = r.to;
        }
        id
    };
    for root in w.ids.iter().map(|id| origin(*id)) {
        assert!(
            w.ids
                .iter()
                .filter(|id| origin(**id) == root && in_effect(id))
                .count()
                <= 1,
            "{path:?}: two in force: {sts:?}"
        );
    }
    for id in &w.ids {
        let live = rels
            .iter()
            .filter(|r| r.to == *id && r.kind != RelationKind::Relates)
            .filter(|r| {
                !active
                    .iter()
                    .any(|x| x.target == RetractionTarget::Relation(r.id))
            })
            .filter(|r| !matches!(sts[&r.from], Standing::Retracted | Standing::Pending(_)))
            .count();
        assert!(live <= 1, "{path:?}: replaced or completed by two");
    }
    for c in &claims {
        let page = block_on(item_page(&w.store, c.id)).unwrap().unwrap();
        for a in [Complete, Reopen, Unreplace, Undo, Redo, Move] {
            assert_eq!(
                block_on(accepts(&w.store, &w.clock, c.id, a)),
                page.actions.contains(&a),
                "{path:?}: {a:?} in {}",
                w.ids.iter().position(|x| *x == c.id).unwrap()
            );
        }
    }
}

fn explore(path: &mut Vec<Step>, w: &World, depth: usize, visited: &mut usize) {
    check(w, path);
    *visited += 1;
    if depth == 0 {
        return;
    }
    for s in accepted(w) {
        let mut next = play(w.start, path);
        let before = footprint(&next);
        apply(&mut next, s).unwrap_or_else(|e| panic!("{path:?} + {s:?}: accepted, but {e}"));
        assert!(
            footprint(&next) > before,
            "{path:?} + {s:?}: changed nothing"
        );
        path.push(s);
        explore(path, &next, depth - 1, visited);
        path.pop();
    }
}

#[test]
fn no_five_steps_leave_a_task_in_effect_twice() {
    let mut visited = 0;
    explore(&mut Vec::new(), &play(Start::OneTask, &[]), 5, &mut visited);
    assert!(visited > 1000, "{visited} states");
}

#[test]
fn no_steps_leave_an_item_of_a_note_in_effect_twice() {
    let mut visited = 0;
    explore(
        &mut Vec::new(),
        &play(Start::InNote, &[]),
        DEPTH_IN_NOTE,
        &mut visited,
    );
    assert!(visited > 1000, "{visited} states");
}

/// Two items already give more paths than the single task: four steps fit in the suite's time and
/// reach the three-step case (undo X, move T, redo X).
const DEPTH_IN_NOTE: usize = 4;

/// The panel cites the note that completed the item, with the note's words, not those of the item
/// it saved; completed by hand, no note.
#[test]
fn item_page_carries_the_notes_that_concluded_the_item() {
    let (store, clock) = setup();
    let n = notas(&store);
    let by_note = task(&store, &clock, "Ligar para o João", &[n]);
    let fact = one(
        &store,
        &clock,
        ClaimKind::Fact,
        "O João atendeu",
        &[n],
        Some((RelationKind::Concludes, by_note.id)),
    );
    let page = block_on(item_page(&store, by_note.id)).unwrap().unwrap();
    let note = block_on(store.message(fact.message)).unwrap();
    assert_eq!(page.notes, [note]);
    let by_hand = task(&store, &clock, "Marcar as fotos", &[n]);
    clock.advance(60);
    block_on(conclude_item(&store, &clock, by_hand.id)).unwrap();
    let page = block_on(item_page(&store, by_hand.id)).unwrap().unwrap();
    assert!(page.notes.is_empty());
}

/// The moved copy knows which item it came from (the panel undoes the move and goes back to it);
/// the original and an ordinary item do not.
#[test]
fn a_moved_copy_names_the_item_it_came_from() {
    use crate::item_page::moved_from;
    let (store, _clock, old, copy, _, _) = moved();
    let page = block_on(item_page(&store, copy.id)).unwrap().unwrap();
    assert_eq!(moved_from(&page.line).map(|c| c.id), Some(old.id));
    let page = block_on(item_page(&store, old.id)).unwrap().unwrap();
    assert_eq!(moved_from(&page.line), None);
}
