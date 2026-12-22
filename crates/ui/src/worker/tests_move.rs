//! «Mover» and the 8 s «Desfazer», through the worker: a single move, or a refusal that tells the
//! truth, even when the item or the destination changed since the list opened.

use std::time::Duration;

use ibid_core::card::{Card, CardLine};
use ibid_core::ids::{ClaimId, EntityId, MessageId};
use ibid_core::model::{EntityKind, INBOX_NAME};
use ibid_core::ports::Store;
use ibid_core::state::Standing;
use ibid_core::usecases::{MoveError, NameError, card_of, merge};
use pollster::block_on;

use super::tests::{Rig, rig_on};
use super::{Event, Job, JobError, MoveTo, Seq};
use crate::sample::{Notes, item, project_id, reply};

/// The next event of the request (or of the sidebar), without the ones at the worker's start.
fn next(r: &Rig) -> Event {
    loop {
        match r.events.recv_timeout(Duration::from_secs(5)) {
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

fn card(notes: &Notes, id: MessageId) -> Card {
    block_on(card_of(notes.store(), id)).unwrap().unwrap()
}

fn line(notes: &Notes, id: MessageId) -> CardLine {
    card(notes, id).lines[0].clone()
}

/// Two tasks in "Notas sem projeto" and the projects notas and api.
fn in_the_inbox() -> (Notes, MessageId) {
    let notes = Notes::new();
    notes.project("notas");
    notes.project("api");
    let id = notes.note(
        "lembrar de renovar o domínio da cooperativa",
        Some(Ok(reply(
            &[item("task", "Renovar o domínio da cooperativa", &[])],
            &[],
            None,
        ))),
    );
    (notes, id)
}

fn moved(ev: Event) -> (Seq, ClaimId, ClaimId) {
    match ev {
        Event::Moved { seq, was, now } => (seq, was, now),
        ev => panic!("expected Moved, got {}", super::tests::name(&ev)),
    }
}

fn changed(ev: Event) -> Card {
    match ev {
        Event::Changed(c) => c,
        ev => panic!("expected Changed, got {}", super::tests::name(&ev)),
    }
}

fn shown(c: &Card, id: ClaimId) -> &CardLine {
    c.lines
        .iter()
        .find(|l| l.claim.id == id)
        .expect("the item line")
}

#[test]
fn a_move_reports_moved_then_the_changed_card_and_the_sidebar() {
    let (notes, msg) = in_the_inbox();
    let old = line(&notes, msg);
    assert_eq!(old.projects, [INBOX_NAME]);
    let notas = project_id(&notes, "notas");
    let r = drained(rig_on(notes.shared()));
    let seq = r
        .worker
        .send(Job::Move {
            claim: old.claim.id,
            from: old.project_ids[0],
            to: MoveTo::Project(notas),
        })
        .unwrap();
    let (s, was, now) = moved(next(&r));
    assert_eq!((s, was), (seq, old.claim.id));
    let c = changed(next(&r));
    assert_eq!(c.message.id, msg);
    let copy = shown(&c, now);
    assert_eq!(copy.projects, ["notas"]);
    assert_eq!(copy.standing, Standing::Current);
    assert_eq!(shown(&c, was).standing, Standing::SupersededBy(now));
    match next(&r) {
        Event::Sidebar(inbox, rows) => {
            assert_eq!(inbox, 0, "left Notas sem projeto");
            let open = rows.iter().find(|p| p.name == "notas").unwrap().open;
            assert_eq!(open, 1, "and counts in notas");
        }
        ev => panic!("expected Sidebar, got {}", super::tests::name(&ev)),
    }
    assert!(matches!(next(&r), Event::Done(d) if d == seq));
}

#[test]
fn moving_to_a_new_project_creates_it_and_moves_the_item() {
    let (notes, msg) = in_the_inbox();
    let old = line(&notes, msg);
    let r = drained(rig_on(notes.shared()));
    let seq = r
        .worker
        .send(Job::Move {
            claim: old.claim.id,
            from: old.project_ids[0],
            to: MoveTo::New("relatórios da água viva".into()),
        })
        .unwrap();
    // The sidebar with the new project comes before the move.
    assert!(
        matches!(next(&r), Event::Sidebar(_, rows) if rows.iter().any(|p| p.name == "relatórios da água viva"))
    );
    let (_, _, now) = moved(next(&r));
    let c = changed(next(&r));
    assert_eq!(shown(&c, now).projects, ["relatórios da água viva"]);
    assert!(
        block_on(
            notes
                .store()
                .entity_by_name(EntityKind::Project, "relatórios da água viva")
        )
        .unwrap()
        .is_some()
    );
    assert!(matches!(next(&r), Event::Sidebar(..)));
    assert!(matches!(next(&r), Event::Done(d) if d == seq));
}

#[test]
fn a_new_project_core_refuses_moves_nothing_and_says_why() {
    let (notes, msg) = in_the_inbox();
    let old = line(&notes, msg);
    let r = drained(rig_on(notes.shared()));
    for (name, why) in [
        ("Notas", NameError::Taken),
        ("#notas", NameError::Invalid),
        ("  ", NameError::Empty),
    ] {
        let seq = r
            .worker
            .send(Job::Move {
                claim: old.claim.id,
                from: old.project_ids[0],
                to: MoveTo::New(name.into()),
            })
            .unwrap();
        assert!(
            matches!(next(&r), Event::Failed(Some(s), JobError::Project(ref e)) if s == seq && *e == why),
            "{name}"
        );
    }
    assert_eq!(card(&notes, msg).lines.len(), 1, "nothing moved");
}

#[test]
fn moving_an_item_replaced_meanwhile_says_so_and_moves_nothing() {
    let notes = Notes::new();
    notes.project("notas");
    notes.project("api");
    let msg = notes.note(
        "banco vai ser postgres #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: Postgres", &["notas"])],
            &[],
            None,
        ))),
    );
    // The list opens over this item...
    let open = line(&notes, msg);
    // ...and another note replaces it before Enter.
    notes.note(
        "não é só postgres: vamos de sqlite #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: SQLite", &["notas"])],
            &[("supersedes", 0, "k1")],
            None,
        ))),
    );
    let r = drained(rig_on(notes.shared()));
    let seq = r
        .worker
        .send(Job::Move {
            claim: open.claim.id,
            from: open.project_ids[0],
            to: MoveTo::Project(project_id(&notes, "api")),
        })
        .unwrap();
    assert!(matches!(
        next(&r),
        Event::Failed(Some(s), JobError::Move(MoveError::NotCurrent)) if s == seq
    ));
    let c = card(&notes, msg);
    assert_eq!(c.lines.len(), 1, "no new item");
    assert_eq!(c.lines[0].projects, ["notas"]);
}

#[test]
fn the_same_move_sent_twice_moves_once() {
    let (notes, msg) = in_the_inbox();
    let old = line(&notes, msg);
    let notas = project_id(&notes, "notas");
    let r = drained(rig_on(notes.shared()));
    let job = Job::Move {
        claim: old.claim.id,
        from: old.project_ids[0],
        to: MoveTo::Project(notas),
    };
    let first = r.worker.send(job.clone()).unwrap();
    let second = r.worker.send(job).unwrap();
    let mut moved_n = 0;
    let mut refused = None;
    while refused.is_none() {
        match next(&r) {
            Event::Moved { seq, .. } => {
                assert_eq!(seq, first);
                moved_n += 1;
            }
            Event::Failed(Some(s), e) => refused = Some((s, e)),
            _ => {}
        }
    }
    assert_eq!(moved_n, 1);
    assert_eq!(
        refused,
        Some((second, JobError::Move(MoveError::NotCurrent)))
    );
    let current: Vec<_> = card(&notes, msg)
        .lines
        .into_iter()
        .filter(|l| l.standing == Standing::Current)
        .collect();
    assert_eq!(current.len(), 1, "a single copy");
    assert_eq!(current[0].projects, ["notas"]);
}

#[test]
fn a_destination_merged_meanwhile_lands_in_the_survivor() {
    let (notes, msg) = in_the_inbox();
    notes.project("site antigo");
    let old = line(&notes, msg);
    let antigo = project_id(&notes, "site antigo");
    let api = project_id(&notes, "api");
    // The list opens with «site antigo»; before Enter, it is merged into api.
    block_on(merge(notes.store(), notes.clock(), antigo, api)).unwrap();
    let r = drained(rig_on(notes.shared()));
    r.worker
        .send(Job::Move {
            claim: old.claim.id,
            from: old.project_ids[0],
            to: MoveTo::Project(antigo),
        })
        .unwrap();
    let (_, _, now) = moved(next(&r));
    let c = changed(next(&r));
    assert_eq!(
        shown(&c, now).projects,
        ["api"],
        "the name of the one that stayed"
    );
}

#[test]
fn undo_after_a_move_puts_the_item_back_and_the_sidebar_with_it() {
    let (notes, msg) = in_the_inbox();
    let old = line(&notes, msg);
    let notas = project_id(&notes, "notas");
    let r = drained(rig_on(notes.shared()));
    r.worker
        .send(Job::Move {
            claim: old.claim.id,
            from: old.project_ids[0],
            to: MoveTo::Project(notas),
        })
        .unwrap();
    let (_, was, now) = moved(next(&r));
    while !matches!(next(&r), Event::Done(_)) {}
    let seq = r.worker.send(Job::UndoItem(now)).unwrap();
    let c = changed(next(&r));
    assert_eq!(c.lines.len(), 1, "the copy left the card");
    assert_eq!(shown(&c, was).standing, Standing::Current);
    assert_eq!(shown(&c, was).projects, [INBOX_NAME]);
    match next(&r) {
        Event::Sidebar(inbox, rows) => {
            assert_eq!(inbox, 1);
            assert_eq!(rows.iter().find(|p| p.name == "notas").unwrap().open, 0);
        }
        ev => panic!("expected Sidebar, got {}", super::tests::name(&ev)),
    }
    assert!(matches!(next(&r), Event::Done(d) if d == seq));
    // Again: there are no items to delete, and the core says so.
    r.worker.send(Job::UndoItem(now)).unwrap();
    assert!(matches!(
        next(&r),
        Event::Failed(
            Some(_),
            JobError::Item(ibid_core::usecases::ItemError::NothingToUndo)
        )
    ));
}

/// An item in notas and api: leaves api and goes to infra; notas stays.
#[test]
fn an_item_in_two_projects_leaves_only_the_one_chosen() {
    let notes = Notes::new();
    for p in ["notas", "api", "infra"] {
        notes.project(p);
    }
    let msg = notes.note(
        "#notas e #api: autenticação via gh CLI nos dois",
        Some(Ok(reply(
            &[item(
                "decision",
                "Autenticação via gh CLI",
                &["notas", "api"],
            )],
            &[],
            None,
        ))),
    );
    let old = line(&notes, msg);
    let api: EntityId = project_id(&notes, "api");
    assert!(old.project_ids.contains(&api));
    let r = drained(rig_on(notes.shared()));
    r.worker
        .send(Job::Move {
            claim: old.claim.id,
            from: api,
            to: MoveTo::Project(project_id(&notes, "infra")),
        })
        .unwrap();
    let (_, _, now) = moved(next(&r));
    let c = changed(next(&r));
    assert_eq!(shown(&c, now).projects, ["notas", "infra"]);
}
