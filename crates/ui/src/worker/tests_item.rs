//! The item panel, through the worker: the read (`Job::Item`) and each footer action
//! (`Job::ItemAct`), which writes through its use case — once only, or a refusal that writes
//! nothing.

use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::time::Duration;

use ibid_core::card::Card;
use ibid_core::ids::{ClaimId, MessageId};
use ibid_core::item_page::ItemAction;
use ibid_core::model::RelationKind;
use ibid_core::ports::Store;
use ibid_core::state::Standing;
use ibid_core::testing::FixedClock;
use ibid_core::usecases::{ItemError, purge};
use pollster::block_on;

use super::tests::{AT, Rig, rig_on};
use super::{Event, Job, JobError, Seq};
use crate::sample::{Notes, item, reply};
use crate::testing::{SlowSearch, TestBackend};

/// The next event of the request (or of the sidebar), without the ones at the worker's start.
fn next(events: &std::sync::mpsc::Receiver<Event>) -> Event {
    loop {
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok(
                Event::Source(_)
                | Event::Model(_)
                | Event::Provider(_)
                | Event::Host(_)
                | Event::Questions(_)
                | Event::Stale(_),
            ) => {}
            Ok(ev) => return ev,
            Err(_) => panic!("no event within 5 s"),
        }
    }
}

/// What the worker reports on start is left behind.
fn drained(r: Rig) -> Rig {
    while r.events.recv_timeout(Duration::from_millis(150)).is_ok() {}
    r
}

/// A task in notes and, afterwards, a note that swaps the database decision.
fn notes() -> (Notes, ClaimId, MessageId) {
    let n = Notes::new();
    n.project("notas");
    let msg = n.note(
        "o @João revê a migração até sexta #notas",
        Some(Ok(reply(
            &[item("task", "Rever a migração para SQLite", &["notas"])],
            &[],
            None,
        ))),
    );
    let id = block_on(n.store().claims_of_message(msg)).unwrap()[0].id;
    (n, id, msg)
}

/// "Banco: Postgres" and the note that swaps it for SQLite: the old item and the two messages.
fn replaced() -> (Notes, ClaimId, MessageId, MessageId) {
    let n = Notes::new();
    n.project("notas");
    let old = n.note(
        "banco vai ser postgres #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: Postgres", &["notas"])],
            &[],
            None,
        ))),
    );
    let new = n.note(
        "mudamos pra sqlite #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: SQLite", &["notas"])],
            &[("supersedes", 0, "k1")],
            None,
        ))),
    );
    let id = block_on(n.store().claims_of_message(old)).unwrap()[0].id;
    (n, id, old, new)
}

fn send(r: &Rig, job: Job) -> Seq {
    r.worker.send(job).expect("o trabalhador recebe")
}

fn changed(ev: Event) -> Card {
    match ev {
        Event::Changed(c) => c,
        ev => panic!("expected Changed, got {}", super::tests::name(&ev)),
    }
}

fn standing(c: &Card, id: ClaimId) -> Standing {
    c.lines
        .iter()
        .chain(&c.undone_lines)
        .find(|l| l.claim.id == id)
        .expect("the item line")
        .standing
}

/// Action `a` succeeded: the item's card changed, the sidebar came and the request finished.
fn acted(r: &Rig, id: ClaimId, a: ItemAction) -> Card {
    // Each press at its own instant, as in the window.
    r.clock.advance(60);
    let seq = send(r, Job::ItemAct(id, a));
    let card = changed(next(&r.events));
    let mut sidebar = false;
    loop {
        match next(&r.events) {
            Event::Sidebar(..) => sidebar = true,
            Event::Changed(_) => {}
            Event::Done(s) if s == seq => break,
            ev => panic!("inesperado: {}", super::tests::name(&ev)),
        }
    }
    assert!(sidebar, "the sidebar counts again");
    card
}

fn failed(r: &Rig, seq: Seq) -> JobError {
    match next(&r.events) {
        Event::Failed(Some(s), e) if s == seq => e,
        ev => panic!("expected Failed, got {}", super::tests::name(&ev)),
    }
}

fn concludes(n: &Notes, id: ClaimId) -> usize {
    block_on(n.store().relations_touching(&[id]))
        .unwrap()
        .iter()
        .filter(|r| r.kind == RelationKind::Concludes)
        .count()
}

#[test]
fn the_panel_reads_the_item_and_nothing_after_its_note_is_deleted_forever() {
    let (n, id, msg) = notes();
    let r = drained(rig_on(n.shared()));
    let seq = send(&r, Job::Item(id));
    match next(&r.events) {
        Event::Item(s, Some(page)) => {
            assert_eq!(s, seq);
            assert_eq!(page.line.claim.id, id);
            assert_eq!(page.origin.id, msg);
            assert_eq!(page.actions[0], ItemAction::Complete);
        }
        ev => panic!("expected Item, got {}", super::tests::name(&ev)),
    }
    block_on(purge(n.store(), n.clock(), msg)).unwrap();
    let seq = send(&r, Job::Item(id));
    match next(&r.events) {
        Event::Item(s, None) => assert_eq!(s, seq),
        ev => panic!(
            "expected Item without a page, got {}",
            super::tests::name(&ev)
        ),
    }
}

#[test]
fn completing_writes_once_then_reports_the_card_and_the_sidebar() {
    let (n, id, _) = notes();
    let r = drained(rig_on(n.shared()));
    let card = acted(&r, id, ItemAction::Complete);
    assert!(matches!(standing(&card, id), Standing::ConcludedBy(_)));
    assert_eq!(concludes(&n, id), 1);
    // Pressed again (the panel has not read yet): a refusal, no extra relation.
    let seq = send(&r, Job::ItemAct(id, ItemAction::Complete));
    assert!(matches!(failed(&r, seq), JobError::Item(_)));
    assert_eq!(concludes(&n, id), 1);
}

#[test]
fn reopening_undoing_and_redoing_go_through_their_use_cases() {
    let (n, id, _) = notes();
    let r = drained(rig_on(n.shared()));
    acted(&r, id, ItemAction::Complete);
    let card = acted(&r, id, ItemAction::Reopen);
    assert_eq!(standing(&card, id), Standing::Current);
    let card = acted(&r, id, ItemAction::Undo);
    assert_eq!(standing(&card, id), Standing::Retracted);
    let card = acted(&r, id, ItemAction::Redo);
    assert_eq!(standing(&card, id), Standing::Current);
}

#[test]
fn undoing_the_replacement_redraws_both_notes() {
    let (n, old_id, old, new) = replaced();
    let r = drained(rig_on(n.shared()));
    let seq = send(&r, Job::ItemAct(old_id, ItemAction::Unreplace));
    let card = changed(next(&r.events));
    assert_eq!(card.message.id, old);
    assert_eq!(standing(&card, old_id), Standing::Current);
    // The note that replaced it changes along: its row no longer swaps anything.
    let other = changed(next(&r.events));
    assert_eq!(other.message.id, new);
    loop {
        match next(&r.events) {
            Event::Done(s) if s == seq => break,
            Event::Sidebar(..) | Event::Changed(_) => {}
            ev => panic!("inesperado: {}", super::tests::name(&ev)),
        }
    }
}

#[test]
fn completing_an_item_replaced_meanwhile_refuses_and_writes_nothing() {
    let (n, old_id, _, _) = replaced();
    let r = drained(rig_on(n.shared()));
    let before = block_on(n.store().relations_touching(&[old_id]))
        .unwrap()
        .len();
    let seq = send(&r, Job::ItemAct(old_id, ItemAction::Complete));
    assert!(matches!(
        failed(&r, seq),
        JobError::Item(ItemError::NotCurrent | ItemError::NotATask)
    ));
    let after = block_on(n.store().relations_touching(&[old_id]))
        .unwrap()
        .len();
    assert_eq!(before, after);
}

#[test]
fn a_failing_store_reports_the_item_error_and_writes_nothing() {
    let (n, id, _) = notes();
    let (slow, release) = SlowSearch::new(n.shared());
    drop(release);
    slow.fail_writes.store(true, Ordering::SeqCst);
    let (tx, events) = channel();
    let backend = TestBackend::new(slow.clone(), FixedClock::at(AT), None);
    let (worker, events) = spawned_on(backend, tx, events);
    while events.recv_timeout(Duration::from_millis(150)).is_ok() {}
    for a in [ItemAction::Complete, ItemAction::Undo] {
        let seq = worker.send(Job::ItemAct(id, a)).unwrap();
        match next(&events) {
            Event::Failed(Some(s), JobError::Item(ItemError::Store(_))) => assert_eq!(s, seq),
            ev => panic!(
                "expected the database failure, got {}",
                super::tests::name(&ev)
            ),
        }
    }
    assert_eq!(concludes(&n, id), 0);
    assert!(block_on(n.store().retractions()).unwrap().is_empty());
}

/// `spawned`, over any database.
fn spawned_on<S>(
    backend: TestBackend<S>,
    tx: std::sync::mpsc::Sender<Event>,
    events: std::sync::mpsc::Receiver<Event>,
) -> (super::Worker, std::sync::mpsc::Receiver<Event>)
where
    TestBackend<S>: super::Backend,
{
    let tx = std::sync::Mutex::new(tx);
    let worker = super::Worker::spawn(backend, move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    })
    .expect("the worker threads");
    (worker, events)
}

/// Finding 11: an item deleted for good is not a database failure (the panel closes quietly), and a
/// read that fails before writing is «nada gravado», not «gravou e a leitura falhou».
#[test]
fn a_purged_item_and_a_read_failure_before_writing_are_told_apart() {
    let (n, id, msg) = notes();
    let (slow, release) = SlowSearch::new(n.shared());
    drop(release);
    slow.fail_reads.store(true, Ordering::SeqCst);
    let (tx, events) = channel();
    let backend = TestBackend::new(slow.clone(), FixedClock::at(AT), None);
    let (worker, events) = spawned_on(backend, tx, events);
    while events.recv_timeout(Duration::from_millis(150)).is_ok() {}
    let seq = worker.send(Job::ItemAct(id, ItemAction::Complete)).unwrap();
    match next(&events) {
        Event::Failed(Some(s), JobError::Item(ItemError::Store(_))) => assert_eq!(s, seq),
        ev => panic!("expected «nada gravado», got {}", super::tests::name(&ev)),
    }
    assert_eq!(concludes(&n, id), 0, "nothing written");
    slow.fail_reads.store(false, Ordering::SeqCst);
    block_on(purge(n.store(), n.clock(), msg)).unwrap();
    let seq = worker.send(Job::ItemAct(id, ItemAction::Complete)).unwrap();
    match next(&events) {
        Event::Failed(Some(s), e) => {
            assert_eq!(s, seq);
            // The same «não existe» as the core: the window closes the panel without reporting a
            // failure.
            assert_eq!(
                e,
                JobError::Item(ItemError::Store(ibid_core::ports::StoreError::NotFound))
            );
        }
        ev => panic!("expected Failed, got {}", super::tests::name(&ev)),
    }
}
