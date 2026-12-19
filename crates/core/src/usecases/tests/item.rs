//! Concluir, reabrir, desfazer a troca, desfazer e refazer um item só.

use super::pages::{Spec, note, one};
use super::*;
use crate::ids::RelationId;
use crate::item_page::ItemAction;
use crate::model::{ClaimKind, RelationKind, RetractionTarget};
use crate::project_view::load_project;
use crate::usecases::item::{
    conclude_plan, reopen_plan, restore_plan, retract_plan, unreplace_plan,
};
use crate::usecases::{
    ItemError, card_of, conclude_item, create_project, item_lines, item_page, merge, move_claim,
    purge_preview, purge_touches, redo_message, reopen_item, restore_item, retract_item, sidebar,
    standings, undo_message, unreplace_item,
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

/// Textos dos itens em vigor do projeto, de qualquer tipo.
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
    assert_eq!(rels.len(), 1, "uma relação só, não contada duas vezes");
    assert_eq!(
        (rels[0].id, rels[0].kind, rels[0].from, rels[0].to),
        (rel, RelationKind::Concludes, t.id, t.id)
    );
    assert_eq!(rels[0].message, t.message, "a nota do próprio item");
    assert_eq!(rels[0].created_at, clock.now());
    // Já concluída: NotCurrent, nada gravado.
    assert_eq!(
        block_on(conclude_item(&store, &clock, t.id)),
        Err(ItemError::NotCurrent)
    );
    assert_eq!(
        block_on(store.relations_touching(&[t.id])).unwrap().len(),
        1
    );
    // O cartão: concluída à mão, sem «conclui a si mesma».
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
    // Concluída por outra nota: reabrir retrata a relação dela.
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
    // Concluir de novo depois de reabrir: outra relação, e reabrir de novo.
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

/// Uma tarefa em "inbox" movida para "notas": (store, relógio, original, cópia, inbox, notas).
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
fn restore_item_is_blocked_when_the_original_moved_again() {
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    block_on(retract_item(&store, &clock, copy.id)).unwrap();
    let outro = block_on(create_project(&store, &clock, "migração")).unwrap();
    clock.advance(60);
    let again = block_on(move_claim(&store, &clock, old.id, inbox, outro)).unwrap();
    // Refazer a primeira mudança poria o item em dois projetos.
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
    // Concluída à mão: não está em vigor, mas a própria conclusão não bloqueia como outra nota.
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
    // O item e a relação que sai dele, numa gravação.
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
    // A lista foi lida com "site"; depois "site" foi fundido em "portal".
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
    // A conclusão à mão não faz o item bloquear o desfazer da própria nota.
    clock.advance(60);
    let undone = block_on(undo_message(&store, &clock, t.message)).unwrap();
    assert_eq!(undone.len(), 2, "o item e a relação da conclusão");
    assert_eq!(st(&store, &t), Standing::Retracted);
    clock.advance(60);
    block_on(redo_message(&store, &clock, t.message)).unwrap();
    assert_eq!(st(&store, &t), Standing::ConcludedBy(t.id));
    // Apagar a nota: a relação dela consigo não traz nada de volta nem toca outra nota.
    let preview = block_on(purge_preview(&store, t.message)).unwrap();
    assert_eq!((preview.items, preview.comes_back.len()), (1, 0));
    assert_eq!(block_on(purge_touches(&store, t.message)), Ok(vec![]));
}

/// Cada item com o estado que dá nome a ele, num banco só.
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
    items.push(("tarefa em vigor", current.id));
    let decision = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[n],
        None,
    );
    items.push(("decisão substituída", decision.id));
    let sqlite = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[n],
        Some((RelationKind::Supersedes, decision.id)),
    );
    items.push(("decisão em vigor", sqlite.id));
    let by_hand = task(&store, &clock, "Marcar as fotos", &[n]);
    clock.advance(60);
    block_on(conclude_item(&store, &clock, by_hand.id)).unwrap();
    items.push(("concluída à mão", by_hand.id));
    let by_note = task(&store, &clock, "Ligar para o João", &[n]);
    one(
        &store,
        &clock,
        ClaimKind::Fact,
        "O João atendeu",
        &[n],
        Some((RelationKind::Concludes, by_note.id)),
    );
    items.push(("concluída por outra nota", by_note.id));
    let old = task(&store, &clock, "Enviar a proposta", &[inbox]);
    clock.advance(60);
    let copy = block_on(move_claim(&store, &clock, old.id, inbox, n)).unwrap();
    items.push(("movida", old.id));
    items.push(("cópia movida", copy));
    let gone = task(&store, &clock, "Trocar a fonte", &[n]);
    clock.advance(60);
    block_on(retract_item(&store, &clock, gone.id)).unwrap();
    items.push(("desfeita", gone.id));
    // Desfeita, mas o que ela substituía foi substituído por outra nota: refazer bloqueia.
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
    // Movida, e a cópia foi substituída por outra nota: desfazer a troca bloqueia.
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
        ItemAction::Undo => retract_plan(store, id, at).await.is_ok(),
        ItemAction::Redo => restore_plan(store, id, at).await.is_ok(),
        ItemAction::Move => {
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
        ItemAction::Undo => retract_item(store, clock, id).await,
        ItemAction::Redo => restore_item(store, clock, id).await,
        ItemAction::Move => unreachable!(),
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
        ("tarefa em vigor", &[Complete, Move, Undo]),
        ("decisão substituída", &[Unreplace]),
        ("decisão em vigor", &[Move, Undo]),
        ("concluída à mão", &[Reopen]),
        ("concluída por outra nota", &[Reopen]),
        ("movida", &[Unreplace]),
        ("cópia movida", &[Complete, Move, Undo]),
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
    // Cada ação oferecida grava de fato, numa cena nova a cada vez.
    for (name, actions) in &want {
        for a in actions.iter().filter(|a| **a != Move) {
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
            assert!(after > before, "{name}: {a:?} gravou");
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
    assert_eq!(
        st(&store, &t),
        Standing::Current,
        "reaberta continua reaberta"
    );
    // A troca desfeita à mão também continua desfeita.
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
    // Em quatro passos: mover, desfazer a mudança, mover de novo, refazer a nota.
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
    // Em cinco: desfazer a nota inteira e refazer traz de volta só o que o desfazer tirou.
    clock.advance(60);
    block_on(undo_message(&store, &clock, old.message)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, old.message)).unwrap();
    let again = block_on(store.claim(again)).unwrap().unwrap();
    assert_eq!(st(&store, &again), Standing::Current);
    assert_eq!(st(&store, &copy), Standing::Retracted, "uma cópia só");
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
        "o item e a nota recusam igual"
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
    // mover, desfazer a mudança, mover de novo, desfazer a nota, refazer a primeira mudança,
    // refazer a nota: as duas cópias ficariam em vigor.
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
    assert_eq!(st(&store, &again), Standing::Retracted, "uma cópia só");
    assert_eq!(st(&store, &copy), Standing::Current);
}

#[test]
fn restoring_the_second_move_after_unreplacing_both_is_blocked_by_the_original() {
    // mover, mover a cópia de volta, desfazer as duas trocas, refazer a segunda mudança: o
    // original e a segunda cópia ficariam em vigor juntos.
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
    // Na ordem: a primeira mudança volta, e então a segunda.
    block_on(restore_item(&store, &clock, copy.id)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, back.id)).unwrap();
    assert_eq!(st(&store, &old), Standing::SupersededBy(copy.id));
    assert_eq!(st(&store, &copy), Standing::SupersededBy(back.id));
    assert_eq!(st(&store, &back), Standing::Current);
}

#[test]
fn restoring_the_original_and_then_the_second_copy_of_an_undone_note_is_blocked() {
    let (store, clock, old, copy, inbox, n) = moved();
    clock.advance(60);
    let back = block_on(move_claim(&store, &clock, copy.id, n, inbox)).unwrap();
    let back = block_on(store.claim(back)).unwrap().unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, old.message)).unwrap();
    clock.advance(60);
    block_on(restore_item(&store, &clock, old.id)).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(restore_item(&store, &clock, back.id)),
        Err(ItemError::Blocked { by: old.id })
    );
    assert_eq!(st(&store, &back), Standing::Retracted);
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
    // Uma nota com um item em vigor e outro pendente que substitui K.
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
    // A relação do item descartado continua retratada: ela não volta sem o item de onde sai.
    let rs = block_on(store.retractions()).unwrap();
    assert!(
        crate::state::active_retractions(&rs)
            .iter()
            .any(|r| r.target == RetractionTarget::Relation(rel.id))
    );
}

/// «Banco: Postgres» substituído por dois itens de uma nota só: (store, relógio, Postgres,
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

/// Uma nota com a tarefa T e o item X que a substitui (ou conclui) dentro da própria nota:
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

/// Um passo da busca: mover o item `i` para o projeto `p`, uma ação do painel no item `i`,
/// desfazer ou refazer a nota.
#[derive(Debug, Clone, Copy)]
enum Step {
    Move(usize, usize),
    Item(usize, ItemAction),
    Undo,
    Redo,
}

/// De onde a busca parte: uma tarefa só, ou uma nota com T e X, X substituindo T.
#[derive(Debug, Clone, Copy)]
enum Start {
    OneTask,
    InNote,
}

struct World {
    start: Start,
    store: MemStore,
    clock: FixedClock,
    /// Os itens da nota e as cópias, na ordem em que foram criados.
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

/// O que um passo aceito tem de mudar: itens, relações e retratações gravados.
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

/// Os passos que o core aceita agora, pelas verificações que não gravam.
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

/// Um item só em vigor por linhagem (um item e as cópias dele), nenhum item substituído ou
/// concluído por dois, e o painel oferece exatamente o que o core aceita.
fn check(w: &World, path: &[Step]) {
    use ItemAction::*;
    let claims = claims_of(w);
    let sts = block_on(standings(&w.store, &claims)).unwrap();
    let in_effect = |id: &ClaimId| matches!(sts[id], Standing::Current | Standing::ConcludedBy(_));
    let rs = block_on(w.store.retractions()).unwrap();
    let active = crate::state::active_retractions(&rs);
    let rels = block_on(w.store.relations_touching(&w.ids)).unwrap();
    let claim = |id: ClaimId| claims.iter().find(|c| c.id == id).unwrap();
    // A linhagem de um item: o original de onde as mudanças saíram.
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
            "{path:?}: dois em vigor: {sts:?}"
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
        assert!(live <= 1, "{path:?}: substituído ou concluído por dois");
    }
    for c in &claims {
        let page = block_on(item_page(&w.store, c.id)).unwrap().unwrap();
        for a in [Complete, Reopen, Unreplace, Undo, Redo, Move] {
            assert_eq!(
                block_on(accepts(&w.store, &w.clock, c.id, a)),
                page.actions.contains(&a),
                "{path:?}: {a:?} em {}",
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
        apply(&mut next, s).unwrap_or_else(|e| panic!("{path:?} + {s:?}: aceito, mas {e}"));
        assert!(
            footprint(&next) > before,
            "{path:?} + {s:?}: não mudou nada"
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
    assert!(visited > 1000, "{visited} estados");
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
    assert!(visited > 1000, "{visited} estados");
}

/// Dois itens já dão mais caminhos que a tarefa só: quatro passos cabem no tempo da suíte e
/// alcançam o caso de três (desfazer X, mover T, refazer X).
const DEPTH_IN_NOTE: usize = 4;

/// O painel cita a nota que concluiu o item, com as palavras da nota, não as do item que ela
/// gravou; concluída à mão, nenhuma nota.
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

/// A cópia movida sabe de qual item veio (o painel desfaz o movimento e volta a ele); o original
/// e um item comum, não.
#[test]
fn a_moved_copy_names_the_item_it_came_from() {
    use crate::item_page::moved_from;
    let (store, _clock, old, copy, _, _) = moved();
    let page = block_on(item_page(&store, copy.id)).unwrap().unwrap();
    assert_eq!(moved_from(&page.line).map(|c| c.id), Some(old.id));
    let page = block_on(item_page(&store, old.id)).unwrap().unwrap();
    assert_eq!(moved_from(&page.line), None);
}
