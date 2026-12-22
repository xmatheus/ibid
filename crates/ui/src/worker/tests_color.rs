//! The colour of a project's icon, through the worker (`Job::ProjectColor`): saved once, or a
//! refusal that leaves the old colour.

use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::time::Duration;

use ibid_core::model::{EntityKind, ProjectColor};
use ibid_core::ports::{Clock, Store};
use ibid_core::testing::FixedClock;
use pollster::block_on;

use super::tests::{AT, name, rig_on};
use super::{Event, Job, JobError, Seq};
use crate::sample::Notes;
use crate::testing::{SlowSearch, TestBackend};

fn next(events: &std::sync::mpsc::Receiver<Event>) -> Event {
    loop {
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok(
                Event::Source(_)
                | Event::Model(_)
                | Event::Provider(_)
                | Event::Host(_)
                | Event::Stale(_)
                | Event::Loaded(_)
                | Event::Sidebar(..)
                | Event::Questions(_)
                | Event::SidebarRows(..),
            ) => {}
            Ok(ev) => return ev,
            Err(_) => panic!("no event within 5 s"),
        }
    }
}

fn migracao(n: &Notes) -> ibid_core::ids::EntityId {
    n.project("migração");
    block_on(n.store().entity_by_name(EntityKind::Project, "migração"))
        .unwrap()
        .unwrap()
        .id
}

#[test]
fn a_colour_is_saved_and_the_request_finishes() {
    let n = Notes::new();
    let p = migracao(&n);
    let r = rig_on(n.shared());
    let seq: Seq = r
        .worker
        .send(Job::ProjectColor(p, ProjectColor::Teal))
        .unwrap();
    match next(&r.events) {
        Event::Done(s) => assert_eq!(s, seq),
        ev => panic!("expected Done, got {}", name(&ev)),
    }
    assert_eq!(
        block_on(r.store.project_colors())
            .unwrap()
            .get(&p)
            .copied()
            .unwrap_or_default(),
        ProjectColor::Teal
    );
}

#[test]
fn the_same_colour_twice_is_two_answers_and_one_colour() {
    let n = Notes::new();
    let p = migracao(&n);
    let r = rig_on(n.shared());
    let a = r
        .worker
        .send(Job::ProjectColor(p, ProjectColor::Plum))
        .unwrap();
    let b = r
        .worker
        .send(Job::ProjectColor(p, ProjectColor::Plum))
        .unwrap();
    for seq in [a, b] {
        match next(&r.events) {
            Event::Done(s) => assert_eq!(s, seq),
            ev => panic!("expected Done, got {}", name(&ev)),
        }
    }
    assert_eq!(
        block_on(r.store.project_colors())
            .unwrap()
            .get(&p)
            .copied()
            .unwrap_or_default(),
        ProjectColor::Plum
    );
}

#[test]
fn a_refused_colour_reports_the_database_failure_and_the_old_colour_stays() {
    let n = Notes::new();
    let p = migracao(&n);
    block_on(
        n.store()
            .set_project_color(p, ProjectColor::Moss, n.clock().now()),
    )
    .unwrap();
    let (slow, release) = SlowSearch::new(n.shared());
    drop(release);
    slow.fail_writes.store(true, Ordering::SeqCst);
    let (tx, events) = channel();
    let backend = TestBackend::new(slow.clone(), FixedClock::at(AT), None);
    let tx = std::sync::Mutex::new(tx);
    let worker = super::Worker::spawn(backend, move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    })
    .expect("the worker threads");
    let seq = worker
        .send(Job::ProjectColor(p, ProjectColor::Amber))
        .unwrap();
    match next(&events) {
        Event::Failed(Some(s), JobError::Store(_)) => assert_eq!(s, seq),
        ev => panic!("expected the database failure, got {}", name(&ev)),
    }
    assert_eq!(
        block_on(n.store().project_colors())
            .unwrap()
            .get(&p)
            .copied()
            .unwrap_or_default(),
        ProjectColor::Moss
    );
}
