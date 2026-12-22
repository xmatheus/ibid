//! «Novo projeto» from repositories and «Vincular repositórios» on the worker: the three requests go
//! to the read thread (the only one that calls `gh`), with the fake GitHub.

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

/// The first event that `pick` accepts, within 5 s.
fn wait<T>(events: &Receiver<Event>, what: &str, mut pick: impl FnMut(Event) -> Option<T>) -> T {
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        if let Ok(ev) = events.recv_timeout(left)
            && let Some(t) = pick(ev)
        {
            return t;
        }
    }
    panic!("no {what} within 5 s");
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
    worker.send(Job::Repos(None, None)).unwrap();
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
    worker.send(Job::Repos(None, None)).unwrap();
    assert_eq!(
        listed(&events),
        Ok(vec![
            RepoRow {
                repo: repo("cooperativa-sul/api"),
                taken: Some(Taken::Name {
                    project: api,
                    name: "api".into()
                }),
                gone: false,
            },
            RepoRow {
                repo: repo("cooperativa-sul/reforma-da-sede"),
                taken: None,
                gone: false,
            },
        ])
    );
    assert_eq!(host.fake.calls(), ["repos"]);

    let down = TestHost::new(FakeHost::new().unavailable());
    let (worker, events) = with(self::store(), Some(down));
    worker.send(Job::Repos(None, None)).unwrap();
    assert_eq!(
        listed(&events),
        Err(ReposError::Host(HostError::Unavailable, vec![]))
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
        .send(Job::Import(vec![a.clone(), b.clone(), c.clone()], vec![]))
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
    assert_eq!(names, ["acao-social", "agua-viva"], "in the order marked");
    assert_eq!(made[0].0, named(&store, "acao-social").unwrap());
    assert_eq!(not_made, [(b, ImportError::Read(HostError::Offline))]);
    assert_eq!(named(&store, "migracao"), None, "nothing created for it");
    assert_eq!(
        block_on(store.repos_of_project(made[1].0)).unwrap(),
        [c],
        "vinculado"
    );
}

#[test]
fn importing_says_the_projects_exist_before_it_answers() {
    let store = store();
    let a = repo("cooperativa-sul/reforma-da-sede");
    let host = TestHost::new(FakeHost::new().with_repos(vec![a.clone()]));
    let (worker, events) = with(store, Some(host));
    worker.send(Job::Import(vec![a], vec![])).unwrap();
    let rows = wait(&events, "a barra lateral", |e| match e {
        Event::Sidebar(_, rows) => Some(rows),
        Event::Imported { .. } => panic!("Imported before the sidebar"),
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
            accounts: vec![],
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
    let seq = worker.send(Job::Import(vec![a.clone()], vec![])).unwrap();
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
            accounts: vec![],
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
        .send(Job::Import(vec![repo("cooperativa-sul/migracao")], vec![]))
        .unwrap();
    let got = wait(&events, "Failed", |e| match e {
        Event::Failed(Some(s), JobError::Panicked) => Some(s),
        _ => None,
    });
    assert_eq!(got, seq);
}

/// With `gh` stuck in a read: the note sent is saved right away, and the request to read GitHub
/// that arrives together does not swallow the list's.
#[test]
fn the_jobs_wait_on_the_reader_lane_while_a_note_is_saved_at_once() {
    let store = store();
    let a = repo("cooperativa-sul/reforma-da-sede");
    let (release, gate) = channel();
    let mut host = TestHost::new(FakeHost::new().with_repos(vec![a.clone()]));
    host.gate = Some(Arc::new(Mutex::new(gate)));
    let (worker, events) = with(store.clone(), Some(host.clone()));
    worker.send(Job::Import(vec![a.clone()], vec![])).unwrap();
    // The first read of the repository is stuck in `gh`.
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while host.fake.calls().is_empty() {
        assert!(std::time::Instant::now() < until, "gh was not called");
        std::thread::sleep(Duration::from_millis(2));
    }
    worker.send(Job::ReadHost).unwrap();
    worker.send(Job::Repos(None, None)).unwrap();
    send(&worker, "orçamento da reforma: ação para sexta");
    wait(&events, "Captured", |e| {
        matches!(e, Event::Captured(..)).then_some(())
    });
    assert_eq!(host.fake.calls().len(), 1, "nothing more on gh meanwhile");
    // Releases the reads: the import's, its second (for the cache) and ReadHost's.
    for _ in 0..3 {
        let _ = release.send(());
    }
    drop(release);
    let mut seen = Vec::new();
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while seen.len() < 3 {
        let left = until
            .checked_duration_since(std::time::Instant::now())
            .expect("no three answers within 5 s");
        match events.recv_timeout(left) {
            Ok(Event::Imported { .. }) => seen.push("Imported"),
            Ok(Event::Repos(..)) => seen.push("Repos"),
            Ok(Event::Host(h)) if h != HostHealth::Reading => seen.push("Host"),
            Ok(ev) => {
                let _ = name(&ev);
            }
            Err(_) => panic!("no three answers: {seen:?}"),
        }
    }
    assert_eq!(seen, ["Imported", "Host", "Repos"], "in the order asked");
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
            accounts: vec![],
        })
        .unwrap();
    let got = wait(&events, "Linked", |e| match e {
        Event::Linked {
            seq,
            not_linked,
            read,
        } => Some((seq, not_linked, read)),
        _ => None,
    });
    // The GitHub line receives the project's read (joined with the others', in the window).
    assert_eq!(
        got,
        (
            seq,
            vec![],
            crate::health::ProjectRead {
                read: vec![],
                dropped: vec![],
                failed: vec![(r.clone(), HostError::Offline)],
                of: Some(1),
                last: None,
            }
        )
    );
    assert_eq!(
        block_on(store.repos_of_project(api)).unwrap(),
        std::slice::from_ref(&r),
        "the link stays"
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
            accounts: vec![],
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
    let seq = worker.send(Job::Import(vec![a, b], vec![])).unwrap();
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
    assert!(
        sidebar,
        "the one created before the error reaches the sidebar"
    );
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
            accounts: vec![],
        })
        .unwrap();
    let got = wait(&events, "Linked", |e| match e {
        Event::Linked {
            seq,
            not_linked,
            read,
        } => Some((seq, not_linked, read.dropped, read.of)),
        _ => None,
    });
    assert_eq!(got, (seq, vec![], vec![r.clone()], Some(0)));
    assert_eq!(block_on(store.repos_of_project(api)).unwrap(), vec![]);
    assert!(host.fake.calls().is_empty(), "unlinking does not call gh");
}

/// Unlinking is a row in ibid's database: it works without `gh` installed.
#[test]
fn unlinking_works_without_gh() {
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
    let (worker, events) = with(store.clone(), None);
    let seq = worker
        .send(Job::Link {
            project: api,
            repos: vec![],
            unlink: vec![r.clone()],
            accounts: vec![],
        })
        .unwrap();
    let got = wait(&events, "Linked or Repos", |e| match e {
        Event::Linked {
            seq,
            not_linked,
            read,
        } => Some(Ok((seq, not_linked, read.dropped))),
        Event::Repos(_, r) => Some(Err(r)),
        _ => None,
    });
    assert_eq!(got, Ok((seq, vec![], vec![r])));
    assert_eq!(block_on(store.repos_of_project(api)).unwrap(), vec![]);
}

/// The read thread's sidebar after an import, held between its read and the window: a project
/// created meanwhile on the quick lane is still in the last sidebar the window hears.
#[test]
fn a_sidebar_the_read_thread_read_never_lands_after_a_project_created_meanwhile() {
    let a = repo("cooperativa-sul/reforma-da-sede");
    let mut backend = TestBackend::new(store(), FixedClock::at(AT), None);
    backend.host = Some(TestHost::new(FakeHost::new().with_repos(vec![a.clone()])));
    let (worker, events, held, release) = super::tests::holding_sidebar(backend, "ibid-ler");
    worker.send(Job::Import(vec![a], vec![])).unwrap();
    held.recv_timeout(Duration::from_secs(5))
        .expect("the read thread's sidebar");
    worker.send(Job::CreateProject("água viva".into())).unwrap();
    // The quick lane either finishes now (the race) or waits for the read thread's turn.
    std::thread::sleep(Duration::from_millis(200));
    release.send(()).unwrap();
    let names = super::tests::last_sidebar(&events);
    assert!(
        ["água viva", "reforma-da-sede"]
            .iter()
            .all(|p| names.iter().any(|n| n == p)),
        "the newest sidebar arrives last: {names:?}"
    );
}

/// The accounts come before the active one's list, once; each repository is created and read with
/// its own.
#[test]
fn with_two_accounts_each_repository_is_read_with_its_own() {
    use ibid_core::ports::Repos;
    let (a, b) = (repo("maria/horta"), repo("coop/folha"));
    let host = FakeHost::new()
        .with_account("maria", vec![a.clone()])
        .with_account("joao-coop", vec![b.clone()]);
    let store = store();
    let (worker, events) = with(store.clone(), Some(TestHost::new(host)));
    worker.send(Job::Repos(None, None)).unwrap();
    let logins = wait(&events, "as contas", |e| match e {
        Event::Accounts(_, found) => Some(found.into_iter().map(|f| f.login).collect::<Vec<_>>()),
        Event::Repos(..) => panic!("the list came before the accounts"),
        _ => None,
    });
    assert_eq!(logins, ["maria", "joao-coop"]);
    assert_eq!(listed(&events).unwrap()[0].repo, a);
    let joao = || "joao-coop".to_owned();
    worker.send(Job::Repos(None, Some(joao()))).unwrap();
    assert_eq!(listed(&events).unwrap()[0].repo, b);
    worker
        .send(Job::Import(
            vec![a.clone(), b.clone()],
            vec![(b.clone(), joao())],
        ))
        .unwrap();
    let failed = wait(&events, "os projetos", |e| match e {
        Event::Imported { made, not_made, .. } => Some((made.len(), not_made)),
        _ => None,
    });
    assert_eq!(failed, (2, vec![]));
    assert_eq!(block_on(store.repo_account(&a)).unwrap(), None);
    assert_eq!(block_on(store.repo_account(&b)).unwrap(), Some(joao()));
}
