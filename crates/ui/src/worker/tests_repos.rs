//! «Novo projeto» a partir de repositórios e «Ligar repositórios» no trabalhador: os três
//! pedidos vão para a thread de ler (a única que chama o `gh`), com o GitHub de mentira.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ibid_core::host::{HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use ibid_core::ids::EntityId;
use ibid_core::model::EntityKind;
use ibid_core::ports::{HostError, Repos, Store};
use ibid_core::testing::{FakeHost, FixedClock, MemStore};
use ibid_core::usecases::{ImportError, RepoRow, Taken, create_project};
use pollster::block_on;

use super::tests::{AT, name, send, spawned, store};
use super::{Event, Job, JobError, ReposError, Worker};
use crate::health::HostHealth;
use crate::testing::{TestBackend, TestHost};

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

fn with(store: Arc<MemStore>, host: Option<TestHost>) -> (Worker, Receiver<Event>) {
    let mut backend = TestBackend::new(store, FixedClock::at(AT), None);
    backend.host = host;
    let (tx, events) = channel();
    spawned(backend, tx, events)
}

/// O primeiro evento que `pick` aceita, em até 5 s.
fn wait<T>(events: &Receiver<Event>, what: &str, mut pick: impl FnMut(Event) -> Option<T>) -> T {
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        if let Ok(ev) = events.recv_timeout(left)
            && let Some(t) = pick(ev)
        {
            return t;
        }
    }
    panic!("sem {what} em 5 s");
}

fn listed(events: &Receiver<Event>) -> Result<Vec<RepoRow>, ReposError> {
    wait(events, "a lista", |e| match e {
        Event::Repos(_, r) => Some(r),
        _ => None,
    })
}

fn project(store: &MemStore, name: &str) -> EntityId {
    block_on(create_project(store, &FixedClock::at(AT), name)).unwrap()
}

fn named(store: &MemStore, name: &str) -> Option<EntityId> {
    block_on(store.entity_by_name(EntityKind::Project, name))
        .unwrap()
        .map(|e| e.id)
}

fn issue(at: &str) -> HostItem {
    let at: ItemRef = at.parse().unwrap();
    HostItem {
        url: format!("https://github.com/{}/issues/{}", at.repo, at.number),
        at,
        kind: HostItemKind::Issue,
        title: "Migração do formulário de inscrição".into(),
        state: HostState::Open,
        updated_at: AT.parse().unwrap(),
        closed_at: None,
    }
}

#[test]
fn without_gh_the_list_says_so() {
    let (worker, events) = with(store(), None);
    worker.send(Job::Repos(None)).unwrap();
    assert_eq!(listed(&events), Err(ReposError::NoGh));
}

#[test]
fn the_list_says_why_each_taken_row_is_taken_and_reads_only_the_list() {
    let store = store();
    let api = project(&store, "api");
    let host = TestHost::new(FakeHost::new().with_repos(vec![
        repo("cooperativa-sul/api"),
        repo("cooperativa-sul/reforma-da-sede"),
    ]));
    let (worker, events) = with(store, Some(host.clone()));
    worker.send(Job::Repos(None)).unwrap();
    assert_eq!(
        listed(&events),
        Ok(vec![
            RepoRow {
                repo: repo("cooperativa-sul/api"),
                taken: Some(Taken::Name {
                    project: api,
                    name: "api".into()
                }),
            },
            RepoRow {
                repo: repo("cooperativa-sul/reforma-da-sede"),
                taken: None,
            },
        ])
    );
    assert_eq!(host.fake.calls(), ["repos"]);

    let down = TestHost::new(FakeHost::new().unavailable());
    let (worker, events) = with(self::store(), Some(down));
    worker.send(Job::Repos(None)).unwrap();
    assert_eq!(
        listed(&events),
        Err(ReposError::Host(HostError::Unavailable))
    );
}

#[test]
fn importing_three_where_the_second_fails_makes_two_in_order_and_nothing_for_it() {
    let store = store();
    let (a, b, c) = (
        repo("cooperativa-sul/acao-social"),
        repo("cooperativa-sul/migracao"),
        repo("cooperativa-sul/agua-viva"),
    );
    let host = TestHost::new(
        FakeHost::new()
            .with_repos(vec![a.clone(), b.clone(), c.clone()])
            .failing(b.clone(), HostError::Offline),
    );
    let (worker, events) = with(store.clone(), Some(host));
    let seq = worker
        .send(Job::Import(vec![a.clone(), b.clone(), c.clone()]))
        .unwrap();
    let (got, made, not_made) = wait(&events, "Imported", |e| match e {
        Event::Imported {
            seq,
            made,
            not_made,
        } => Some((seq, made, not_made)),
        _ => None,
    });
    assert_eq!(got, seq);
    let names: Vec<&str> = made.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(names, ["acao-social", "agua-viva"], "na ordem marcada");
    assert_eq!(made[0].0, named(&store, "acao-social").unwrap());
    assert_eq!(not_made, [(b, ImportError::Read(HostError::Offline))]);
    assert_eq!(named(&store, "migracao"), None, "nada criado para ele");
    assert_eq!(
        block_on(store.repos_of_project(made[1].0)).unwrap(),
        [c],
        "ligado"
    );
}

#[test]
fn importing_says_the_projects_exist_before_it_answers() {
    let store = store();
    let a = repo("cooperativa-sul/reforma-da-sede");
    let host = TestHost::new(FakeHost::new().with_repos(vec![a.clone()]));
    let (worker, events) = with(store, Some(host));
    worker.send(Job::Import(vec![a])).unwrap();
    let rows = wait(&events, "a barra lateral", |e| match e {
        Event::Sidebar(_, rows) => Some(rows),
        Event::Imported { .. } => panic!("Imported antes da barra lateral"),
        _ => None,
    });
    assert!(rows.iter().any(|r| r.name == "reforma-da-sede"));
}

#[test]
fn linking_links_and_reads_the_project() {
    let store = store();
    let api = project(&store, "api");
    let r = repo("cooperativa-sul/api");
    let host = TestHost::new(
        FakeHost::new()
            .with_repos(vec![r.clone()])
            .with_items(vec![issue("cooperativa-sul/api#14")]),
    );
    let (worker, events) = with(store.clone(), Some(host));
    let seq = worker
        .send(Job::Link {
            project: api,
            repos: vec![r.clone()],
            unlink: vec![],
        })
        .unwrap();
    let (got, not_linked) = wait(&events, "Linked", |e| match e {
        Event::Linked {
            seq, not_linked, ..
        } => Some((seq, not_linked)),
        _ => None,
    });
    assert_eq!((got, not_linked), (seq, vec![]));
    assert_eq!(
        block_on(store.repos_of_project(api)).unwrap(),
        std::slice::from_ref(&r)
    );
    assert_eq!(block_on(store.host_items(&r)).unwrap().len(), 1, "lido");
}

#[test]
fn without_gh_importing_or_linking_says_no_gh_and_makes_nothing() {
    let store = store();
    let api = project(&store, "api");
    let a = repo("cooperativa-sul/reforma-da-sede");
    let (worker, events) = with(store.clone(), None);
    let seq = worker.send(Job::Import(vec![a.clone()])).unwrap();
    let (got, r) = wait(&events, "Repos", |e| match e {
        Event::Repos(s, r) => Some((s, r)),
        _ => None,
    });
    assert_eq!((got, r), (seq, Err(ReposError::NoGh)));
    assert_eq!(named(&store, "reforma-da-sede"), None);
    let seq = worker
        .send(Job::Link {
            project: api,
            repos: vec![a],
            unlink: vec![],
        })
        .unwrap();
    let (got, r) = wait(&events, "Repos", |e| match e {
        Event::Repos(s, r) => Some((s, r)),
        _ => None,
    });
    assert_eq!((got, r), (seq, Err(ReposError::NoGh)));
    assert!(block_on(store.repos_of_project(api)).unwrap().is_empty());
}

#[test]
fn an_import_that_breaks_is_told_as_failed() {
    let mut host = TestHost::new(FakeHost::new());
    host.broken = true;
    let (worker, events) = with(store(), Some(host));
    let seq = worker
        .send(Job::Import(vec![repo("cooperativa-sul/migracao")]))
        .unwrap();
    let got = wait(&events, "Failed", |e| match e {
        Event::Failed(Some(s), JobError::Panicked) => Some(s),
        _ => None,
    });
    assert_eq!(got, seq);
}

/// Com o `gh` preso numa leitura: a nota enviada é guardada na hora, e o pedido de ler o GitHub
/// que chega junto não engole os da lista.
#[test]
fn the_jobs_wait_on_the_reader_lane_while_a_note_is_saved_at_once() {
    let store = store();
    let a = repo("cooperativa-sul/reforma-da-sede");
    let (release, gate) = channel();
    let mut host = TestHost::new(FakeHost::new().with_repos(vec![a.clone()]));
    host.gate = Some(Arc::new(Mutex::new(gate)));
    let (worker, events) = with(store.clone(), Some(host.clone()));
    worker.send(Job::Import(vec![a.clone()])).unwrap();
    // A primeira leitura do repositório está presa no `gh`.
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while host.fake.calls().is_empty() {
        assert!(std::time::Instant::now() < until, "o gh não foi chamado");
        std::thread::sleep(Duration::from_millis(2));
    }
    worker.send(Job::ReadHost).unwrap();
    worker.send(Job::Repos(None)).unwrap();
    send(&worker, "orçamento da reforma: ação para sexta");
    wait(&events, "Captured", |e| {
        matches!(e, Event::Captured(..)).then_some(())
    });
    assert_eq!(host.fake.calls().len(), 1, "nada mais no gh enquanto isso");
    // Solta as leituras: a do import, a segunda dele (para o cache) e a do ReadHost.
    for _ in 0..3 {
        let _ = release.send(());
    }
    drop(release);
    let mut seen = Vec::new();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while seen.len() < 3 {
        let left = until
            .checked_duration_since(std::time::Instant::now())
            .expect("sem as três respostas em 5 s");
        match events.recv_timeout(left) {
            Ok(Event::Imported { .. }) => seen.push("Imported"),
            Ok(Event::Repos(..)) => seen.push("Repos"),
            Ok(Event::Host(h)) if h != HostHealth::Reading => seen.push("Host"),
            Ok(ev) => {
                let _ = name(&ev);
            }
            Err(_) => panic!("sem as três respostas: {seen:?}"),
        }
    }
    assert_eq!(seen, ["Imported", "Host", "Repos"], "na ordem pedida");
}

// ---- Fix round 1 ----

#[test]
fn linking_keeps_the_link_and_says_what_was_not_read() {
    let store = store();
    let api = project(&store, "api");
    let r = repo("cooperativa-sul/api");
    let host = TestHost::new(
        FakeHost::new()
            .with_repos(vec![r.clone()])
            .failing(r.clone(), HostError::Offline),
    );
    let (worker, events) = with(store.clone(), Some(host));
    let seq = worker
        .send(Job::Link {
            project: api,
            repos: vec![r.clone()],
            unlink: vec![],
        })
        .unwrap();
    let mut host_told = false;
    let got = wait(&events, "Linked", |e| match e {
        Event::Host(HostHealth::Failed { .. }) => {
            host_told = true;
            None
        }
        Event::Linked {
            seq,
            not_linked,
            unread,
        } => Some((seq, not_linked, unread)),
        _ => None,
    });
    assert_eq!(got, (seq, vec![], vec![(r.clone(), HostError::Offline)]));
    assert!(host_told, "a linha do GitHub diz que não leu");
    assert_eq!(
        block_on(store.repos_of_project(api)).unwrap(),
        std::slice::from_ref(&r),
        "a ligação fica"
    );
}

#[test]
fn linking_to_a_project_that_is_gone_says_so() {
    let store = store();
    let r = repo("cooperativa-sul/api");
    let host = TestHost::new(FakeHost::new().with_repos(vec![r.clone()]));
    let (worker, events) = with(store.clone(), Some(host));
    let gone = EntityId::new(chrono::Utc::now());
    let seq = worker
        .send(Job::Link {
            project: gone,
            repos: vec![r.clone()],
            unlink: vec![],
        })
        .unwrap();
    let got = wait(&events, "Linked", |e| match e {
        Event::Linked {
            seq, not_linked, ..
        } => Some((seq, not_linked)),
        _ => None,
    });
    assert_eq!(
        got,
        (
            seq,
            vec![(
                r,
                ImportError::Repo(ibid_core::usecases::RepoError::NotAProject)
            )]
        )
    );
}

#[test]
fn an_import_that_breaks_after_making_one_shows_it_in_the_sidebar() {
    let store = store();
    let a = repo("cooperativa-sul/reforma-da-sede");
    let b = repo("cooperativa-sul/migracao");
    let mut host = TestHost::new(FakeHost::new().with_repos(vec![a.clone(), b.clone()]));
    host.break_on = Some(b.clone());
    let (worker, events) = with(store.clone(), Some(host));
    let seq = worker.send(Job::Import(vec![a, b])).unwrap();
    let mut sidebar = false;
    let got = wait(&events, "Failed", |e| match e {
        Event::Sidebar(_, rows) => {
            sidebar |= rows.iter().any(|r| r.name == "reforma-da-sede");
            None
        }
        Event::Failed(Some(s), JobError::Panicked) => Some(s),
        _ => None,
    });
    assert_eq!(got, seq);
    assert!(sidebar, "o criado antes do erro chega à barra lateral");
}

#[test]
fn unlinking_writes_one_row_and_calls_no_gh() {
    let store = store();
    let api = project(&store, "api");
    let r = repo("cooperativa-sul/api");
    block_on(ibid_core::usecases::link_repo(
        &*store,
        &FixedClock::at(AT),
        api,
        &r,
    ))
    .unwrap();
    let host = TestHost::new(FakeHost::new().with_repos(vec![r.clone()]));
    let (worker, events) = with(store.clone(), Some(host.clone()));
    let seq = worker
        .send(Job::Link {
            project: api,
            repos: vec![],
            unlink: vec![r.clone()],
        })
        .unwrap();
    let got = wait(&events, "Linked", |e| match e {
        Event::Linked {
            seq,
            not_linked,
            unread,
        } => Some((seq, not_linked, unread)),
        _ => None,
    });
    assert_eq!(got, (seq, vec![], vec![]));
    assert_eq!(block_on(store.repos_of_project(api)).unwrap(), vec![]);
    assert!(host.fake.calls().is_empty(), "desligar não chama o gh");
}

#[test]
fn a_renamed_repository_is_cured_by_linking_the_new_name_and_unlinking_the_old() {
    let store = store();
    let site = project(&store, "site");
    let old = repo("cooperativa-sul/site");
    let new = repo("cooperativa-sul/site-novo");
    let clock = FixedClock::at(AT);
    block_on(ibid_core::usecases::link_repo(&*store, &clock, site, &old)).unwrap();
    let fake = FakeHost::new().with_repos(vec![new.clone()]).failing(
        old.clone(),
        HostError::Renamed {
            now: new.to_string(),
        },
    );
    let host = TestHost::new(fake);
    let (worker, events) = with(store.clone(), Some(host.clone()));
    worker
        .send(Job::Link {
            project: site,
            repos: vec![new.clone()],
            unlink: vec![old.clone()],
        })
        .unwrap();
    let unread = wait(&events, "Linked", |e| match e {
        Event::Linked { unread, .. } => Some(unread),
        _ => None,
    });
    assert_eq!(unread, vec![], "o nome novo foi lido");
    let next = block_on(ibid_core::usecases::read_host(
        &*store,
        &*host.fake,
        &clock,
        Some(site),
    ))
    .unwrap();
    assert!(next.failed.is_empty(), "a próxima leitura não falha");
}
