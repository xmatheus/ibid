//! Reading GitHub (the third thread) and what the organizer thread knows about the organizer.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender};

use chrono::{DateTime, Utc};

use ibid_core::host::RepoRef;
use ibid_core::model::StructureFailure;
use ibid_core::ports::{Cancel, Clock, CodeHost, Repos, StoreError};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    ImportError, ListError, import_and_read, importable, link_and_read, oldest_read, read_host,
    read_items, sidebar, unlink_repo,
};
use pollster::block_on;

use super::{Backend, Event, Job, JobError, Poke, Report, ReposError, Seq, take};
use crate::health::{Down, HostHealth, ProviderHealth, after_failure, probe_gap, provider_health};

/// What the organizer thread knows about the organizer: the outage in progress (if any) and the
/// attempts made during it. It keeps no list: the size does not grow with the time spent down.
#[derive(Default)]
pub(super) struct Health {
    down: Option<Down>,
    probes: u32,
    probed_at: Option<DateTime<Utc>>,
    /// When the model took too long, if the most recent failure was that (the first in a row).
    timed_out: Option<DateTime<Utc>>,
    /// The provider in the settings (that of the model found, when there is one).
    pub(super) configured: Option<String>,
    told: Option<ProviderHealth>,
}

impl Health {
    fn now(&self, found: bool) -> ProviderHealth {
        provider_health(self.down, self.configured.as_deref(), found)
    }

    /// No answer from the model now (no login, no network or no known cause).
    pub(super) fn down(&self) -> bool {
        self.down.is_some()
    }

    /// Down because the model takes too long: each call takes the whole time, so only the probe
    /// calls, and the ones that took too long count as stalled by the outage.
    pub(super) fn slow(&self) -> bool {
        self.down
            .is_some_and(|d| d.why == StructureFailure::Timeout)
    }

    /// The most recent failure of the outage was "unavailable": the program may have left the
    /// `PATH`.
    pub(super) fn unavailable(&self) -> bool {
        self.down
            .is_some_and(|d| d.why == StructureFailure::ProviderUnavailable)
    }

    /// An organizing failure at `at`.
    pub(super) fn failed(&mut self, why: StructureFailure, at: DateTime<Utc>) {
        let was = self.down.is_some();
        let before = self.timed_out;
        self.timed_out = (why == StructureFailure::Timeout).then(|| before.unwrap_or(at));
        self.down = after_failure(self.down, why, at, before);
        if !was || self.down.is_none() {
            self.probes = 0;
            self.probed_at = None;
        }
    }

    /// The model answered, or there is no longer a note that shows it does not answer.
    pub(super) fn answered(&mut self) {
        self.down = None;
        self.timed_out = None;
        self.probes = 0;
        self.probed_at = None;
    }

    /// Down for long enough since the last attempt (or since the start of the outage).
    pub(super) fn probe_due(&self, now: DateTime<Utc>) -> bool {
        self.down
            .is_some_and(|d| now - self.probed_at.unwrap_or(d.since) >= probe_gap(self.probes))
    }

    /// A note goes now, to see if it is back: when the person asks (`asked`) or when it is time for
    /// the probe. Only the probe counts in the spacing: "Tentar agora" does not postpone the next
    /// one.
    pub(super) fn try_one(&mut self, asked: bool, now: DateTime<Utc>) -> bool {
        if self.probe_due(now) {
            self.probes += 1;
            self.probed_at = Some(now);
            return true;
        }
        asked
    }

    /// Tells the window, if it changed.
    pub(super) fn tell(&mut self, report: &Report, found: bool) {
        let now = self.now(found);
        if self.told.as_ref() != Some(&now) {
            report(Event::Provider(now.clone()));
            self.told = Some(now);
        }
    }
}

/// The GitHub reading thread: one request at a time, in the order they arrived; the `ReadHost` that
/// arrive during a read become one. It never writes to GitHub (`read_host`, `importable`,
/// `import_and_read` and `link_and_read` only read there). Cut (`cancel`, the window closing), it
/// reads nothing more. Its sidebar is read and reported on the window's `turn`: a newer one from
/// another thread never lands before it.
pub(super) fn reader<D: Backend>(
    deps: &D,
    report: &Report,
    inbox: Receiver<(Seq, Job)>,
    cancel: &Cancel,
    turn: &Mutex<()>,
    wake: &Sender<Poke>,
    held: &super::Held,
) {
    // Cited items GitHub said do not exist: not asked for again while the window is open.
    let mut missing: Vec<ibid_core::host::ItemRef> = Vec::new();
    while let Ok(first) = inbox.recv() {
        let waiting: Vec<_> = inbox.try_iter().collect();
        let mut read = false;
        for (seq, job) in std::iter::once(first).chain(waiting) {
            if cancel.cancelled() {
                return;
            }
            match job {
                Job::ReadHost if read => {}
                Job::ReadHost => {
                    read = true;
                    let done = catch_unwind(AssertUnwindSafe(|| read_once(deps, report, cancel)));
                    // No answer from the database, or an ibid error: the line says it did not read
                    // (it is never empty).
                    report(Event::Host(match done {
                        Ok(Ok(now)) => now,
                        Ok(Err(_)) | Err(_) => HostHealth::NotRead,
                    }));
                }
                Job::ReadItems(note, mut items) => {
                    items.retain(|i| !missing.contains(i));
                    // A failed read (or an ibid error) leaves the note to go without them.
                    let gone = catch_unwind(AssertUnwindSafe(|| {
                        match (items.is_empty(), deps.find_host(cancel)) {
                            (false, Some(host)) => {
                                block_on(read_items(deps.store(), &host, &items))
                                    .unwrap_or_default()
                            }
                            _ => Vec::new(),
                        }
                    }));
                    missing.extend(gone.unwrap_or_default());
                    held.release(note);
                    let _ = wake.send(Poke::Organize);
                }
                job => {
                    let done = catch_unwind(AssertUnwindSafe(|| {
                        repos_job(deps, report, seq, job, cancel, turn)
                    }));
                    if done.is_err() {
                        // The projects created (or linked) before the error reach the sidebar.
                        let _turn = take(turn);
                        if let Ok((inbox, rows)) = block_on(sidebar(deps.store())) {
                            report(Event::Sidebar(inbox, rows));
                        }
                        report(Event::Failed(Some(seq), JobError::Panicked));
                    }
                }
            }
        }
    }
}

/// «Novo projeto» and «Vincular repositórios»: the list, create from it or link. Without `gh`, nothing
/// is created or linked, and the answer says it is missing.
fn repos_job<D: Backend>(
    deps: &D,
    report: &Report,
    seq: Seq,
    job: Job,
    cancel: &Cancel,
    turn: &Mutex<()>,
) {
    let (store, clock) = (deps.store(), deps.clock());
    // Only unlinking needs no `gh`: it is a row in ibid's database.
    let unlink_only = matches!(&job, Job::Link { repos, .. } if repos.is_empty());
    let host = match deps.find_host(cancel) {
        None if !unlink_only => {
            report(Event::Repos(seq, Err(ReposError::NoGh)));
            return;
        }
        host => host,
    };
    // The new projects (or the linked one's icon) in the sidebar and what wins with the read.
    let tell = || {
        let _turn = take(turn);
        if let Ok((inbox, rows)) = block_on(sidebar(store)) {
            report(Event::Sidebar(inbox, rows));
        }
        if let Ok(stale) = block_on(stale_notes(store)) {
            report(Event::Stale(stale));
        }
    };
    match (job, &host) {
        (Job::Repos(project, account), Some(host)) => {
            // Which accounts there are is asked once, with the first list; not knowing (an older
            // `gh`) leaves the active one.
            if account.is_none() {
                let accounts = block_on(host.accounts()).unwrap_or_default();
                if accounts.len() > 1 {
                    report(Event::Accounts(seq, accounts));
                }
            }
            let host = host.as_account(account.as_deref());
            let rows = block_on(importable(store, &host, project)).map_err(|e| match e {
                ListError::Host(e, linked) => ReposError::Host(e, linked),
                ListError::Store(_) => ReposError::Store,
            });
            report(Event::Repos(seq, rows));
        }
        (Job::Import(repos, accounts), Some(host)) => {
            let (mut made, mut not_made) = (Vec::new(), Vec::new());
            for repo in repos {
                let host = host.as_account(via(&accounts, &repo));
                match block_on(import_and_read(store, &host, clock, &repo)) {
                    Ok((id, _)) => made.push((id, repo.name().to_owned())),
                    // Created and linked; the dialog also says the read failed.
                    Err(e @ ImportError::CreatedNotRead(id, _)) => {
                        made.push((id, repo.name().to_owned()));
                        not_made.push((repo, e));
                    }
                    Err(e) => not_made.push((repo, e)),
                }
            }
            if !made.is_empty() {
                tell();
            }
            report(Event::Imported {
                seq,
                made,
                not_made,
            });
        }
        (
            Job::Link {
                project,
                repos,
                unlink,
                accounts,
            },
            host,
        ) => {
            let mut not_linked = Vec::new();
            let mut done = crate::health::ProjectRead::default();
            let total = repos.len() + unlink.len();
            // Unlink first: a row in ibid's database; `gh` is not called for that.
            for repo in unlink {
                match block_on(unlink_repo(store, clock, project, &repo)) {
                    Ok(()) => done.dropped.push(repo),
                    Err(e) => not_linked.push((repo, ImportError::Repo(e))),
                }
            }
            // Repositories to link always come with a `gh` (checked above).
            for (repo, host) in repos.into_iter().filter_map(|r| Some((r, host.as_ref()?))) {
                let host = host.as_account(via(&accounts, &repo));
                match block_on(link_and_read(store, &host, clock, project, &repo)) {
                    // The link stays; what the read did not read is said (here and on the GitHub
                    // line).
                    Ok(r) => {
                        done.read = r.read.into_iter().map(|(r, _)| r).collect();
                        done.failed = r.failed;
                    }
                    Err(e) => not_linked.push((repo, e)),
                }
            }
            if not_linked.len() < total {
                tell();
            }
            done.of = block_on(store.linked_repos()).ok().map(|l| l.len());
            if !done.failed.is_empty() {
                let failed: Vec<RepoRef> = done.failed.iter().map(|(r, _)| r.clone()).collect();
                done.last = block_on(oldest_read(store, &failed)).ok().flatten();
            }
            report(Event::Linked {
                seq,
                not_linked,
                read: done,
            });
        }
        _ => {}
    }
}

fn via<'a>(accounts: &'a super::Vias, repo: &RepoRef) -> Option<&'a str> {
    let chosen = accounts.iter().find(|(r, _)| r == repo);
    chosen.map(|(_, login)| login.as_str())
}

/// A read: without `gh` or without a linked repository, it calls nothing.
fn read_once<D: Backend>(
    deps: &D,
    report: &Report,
    cancel: &Cancel,
) -> Result<HostHealth, StoreError> {
    let (store, clock) = (deps.store(), deps.clock());
    let Some(host) = deps.find_host(cancel) else {
        return Ok(HostHealth::NoGh);
    };
    if block_on(store.linked_repos())?.is_empty() {
        return Ok(HostHealth::NoRepos);
    }
    report(Event::Host(HostHealth::Reading));
    let done = block_on(read_host(store, &host, clock, None))?;
    // Rebuilt from the whole cache: what closed now enters, what reopened leaves.
    report(Event::Stale(block_on(stale_notes(store))?));
    if done.failed.is_empty() {
        return Ok(HostHealth::Read { at: clock.now() });
    }
    // The repositories that failed have the cache of their last read: the oldest wins, and one
    // never read leaves it without a date.
    let failed: Vec<RepoRef> = done.failed.iter().map(|(r, _)| r.clone()).collect();
    let last = block_on(oldest_read(store, &failed))?;
    Ok(HostHealth::Failed {
        of: done.read.len() + done.failed.len(),
        failed: done.failed,
        last,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    use ibid_core::model::{MessageState, StructureFailure};
    use ibid_core::ports::{Clock, HostError, Store, StructurerError};
    use ibid_core::testing::{FakeHost, FixedClock, MemStore};
    use ibid_core::usecases::capture;
    use pollster::block_on;

    use super::super::tests::{AT, Rig, name, next, rig, rig_on, send, spawned, store, task};
    use super::super::{Event, Job, Worker};
    use crate::health::{HostHealth, ProviderHealth};
    use crate::testing::{Reply, TestBackend, TestHost};

    // ---- GitHub and the organizer ----

    const REPO: &str = "cooperativa-sul/site-institucional-da-cooperativa-2027";

    fn repo() -> ibid_core::host::RepoRef {
        REPO.parse().unwrap()
    }

    /// The first event that `pick` accepts, within 5 s.
    fn wait<T>(events: &Receiver<Event>, what: &str, pick: impl Fn(Event) -> Option<T>) -> T {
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

    /// The next read state that is not "Lendo".
    fn read_result(events: &Receiver<Event>) -> HostHealth {
        wait(events, "o fim da leitura", |e| match e {
            Event::Host(HostHealth::Reading) => None,
            Event::Host(h) => Some(h),
            _ => None,
        })
    }

    /// The site's project with the repository linked.
    fn linked(store: &MemStore) {
        let clock = FixedClock::at(AT);
        let id = block_on(ibid_core::usecases::create_project(
            store,
            &clock,
            crate::sample::SITE,
        ))
        .unwrap();
        block_on(ibid_core::usecases::link_repo(store, &clock, id, &repo())).unwrap();
    }

    fn with_host(
        store: Arc<MemStore>,
        host: FakeHost,
        at: &str,
    ) -> (Worker, Receiver<Event>, TestHost) {
        let host = TestHost::new(host);
        let mut backend = TestBackend::new(store, FixedClock::at(at), None);
        backend.host = Some(host.clone());
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        (worker, events, host)
    }

    #[test]
    fn without_a_linked_repository_reading_calls_nothing_and_without_gh_it_says_so() {
        let (worker, events, host) = with_host(store(), FakeHost::new(), AT);
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(read_result(&events), HostHealth::NoRepos);
        assert!(host.fake.calls().is_empty(), "{:?}", host.fake.calls());

        let backend = TestBackend::new(store(), FixedClock::at(AT), None);
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(read_result(&events), HostHealth::NoGh);
    }

    #[test]
    fn a_linked_repository_is_read_once_per_request_and_reports_when() {
        let store = store();
        linked(&store);
        let (worker, events, host) = with_host(store, FakeHost::new(), AT);
        worker.send(Job::ReadHost).unwrap();
        wait(&events, "Lendo", |e| {
            matches!(e, Event::Host(HostHealth::Reading)).then_some(())
        });
        assert_eq!(
            read_result(&events),
            HostHealth::Read {
                at: AT.parse().unwrap()
            }
        );
        assert_eq!(host.fake.calls(), [format!("open_items {REPO}")]);
    }

    #[test]
    fn a_failing_read_reports_failed_and_keeps_the_previous_last_reading() {
        let store = store();
        linked(&store);
        let (worker, events, _) = with_host(store.clone(), FakeHost::new(), AT);
        worker.send(Job::ReadHost).unwrap();
        assert!(matches!(read_result(&events), HostHealth::Read { .. }));
        worker.close();
        let later = "2026-12-18T14:20:00Z";
        let failing = FakeHost::new().failing(repo(), HostError::Offline);
        let (worker, events, _) = with_host(store, failing, later);
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(
            read_result(&events),
            crate::sample::failed_read(HostError::Offline, Some(AT.parse().unwrap()))
        );
    }

    #[test]
    fn with_one_of_two_repositories_failing_it_says_which_and_keeps_its_last_reading() {
        let store = store();
        linked(&store);
        let clock = FixedClock::at(AT);
        let api: ibid_core::host::RepoRef = "cooperativa-sul/api-de-notas".parse().unwrap();
        let project = block_on(
            store.entity_by_name(ibid_core::model::EntityKind::Project, crate::sample::SITE),
        )
        .unwrap()
        .unwrap()
        .id;
        block_on(ibid_core::usecases::link_repo(
            &*store, &clock, project, &api,
        ))
        .unwrap();
        let (worker, events, _) = with_host(store.clone(), FakeHost::new(), AT);
        worker.send(Job::ReadHost).unwrap();
        assert!(matches!(read_result(&events), HostHealth::Read { .. }));
        worker.close();
        let failing = FakeHost::new().failing(api.clone(), HostError::RateLimited);
        let (worker, events, _) = with_host(store.clone(), failing, "2026-12-18T14:20:00Z");
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(
            read_result(&events),
            HostHealth::Failed {
                failed: vec![(api.clone(), HostError::RateLimited)],
                of: 2,
                last: Some(AT.parse().unwrap()),
            }
        );
        worker.close();
        // A third one, never read, also fails: the last read of those that failed does not exist.
        let app: ibid_core::host::RepoRef = "cooperativa-sul/app".parse().unwrap();
        block_on(ibid_core::usecases::link_repo(
            &*store, &clock, project, &app,
        ))
        .unwrap();
        let failing = FakeHost::new()
            .failing(api.clone(), HostError::RateLimited)
            .failing(app.clone(), HostError::Offline);
        let (worker, events, _) = with_host(store.clone(), failing, "2026-12-18T14:40:00Z");
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(
            read_result(&events),
            HostHealth::Failed {
                failed: vec![
                    (api.clone(), HostError::RateLimited),
                    (app.clone(), HostError::Offline)
                ],
                of: 3,
                last: None,
            }
        );
        worker.close();
        // The app is read at 3 pm; then both fail: the oldest read wins, the api's.
        let failing = FakeHost::new().failing(api.clone(), HostError::RateLimited);
        let (worker, events, _) = with_host(store.clone(), failing, "2026-12-18T15:00:00Z");
        worker.send(Job::ReadHost).unwrap();
        read_result(&events);
        worker.close();
        let failing = FakeHost::new()
            .failing(api.clone(), HostError::RateLimited)
            .failing(app.clone(), HostError::Offline);
        let (worker, events, _) = with_host(store, failing, "2026-12-18T15:20:00Z");
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(
            read_result(&events),
            HostHealth::Failed {
                failed: vec![(api, HostError::RateLimited), (app, HostError::Offline)],
                of: 3,
                last: Some(AT.parse().unwrap()),
            }
        );
    }

    #[test]
    fn a_reading_that_breaks_is_reported_as_not_read() {
        let store = store();
        linked(&store);
        let mut host = TestHost::new(FakeHost::new());
        host.broken = true;
        let mut backend = TestBackend::new(store, FixedClock::at(AT), None);
        backend.host = Some(host);
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        worker.send(Job::ReadHost).unwrap();
        assert_eq!(read_result(&events), HostHealth::NotRead);
    }

    #[test]
    fn no_other_job_reaches_the_host() {
        let store = store();
        linked(&store);
        let (worker, events, host) = with_host(store, FakeHost::new(), AT);
        send(&worker, "nota da migração: ação");
        let id = match next(&events) {
            Event::Captured(_, c) => c.message.id,
            ev => panic!("expected Captured, got {}", name(&ev)),
        };
        let q = ibid_core::ids::QuestionId::new(FixedClock::at(AT).now());
        for job in [
            Job::Retry(id),
            Job::Answer(q, "muda só em api".into()),
            Job::Undo(id),
            Job::Purge(id),
            Job::LoadSource(vec![]),
            Job::RetryStalled,
            Job::RetryNow,
            Job::Reload,
        ] {
            worker.send(job).unwrap();
        }
        while events.recv_timeout(Duration::from_millis(300)).is_ok() {}
        assert!(host.fake.calls().is_empty(), "{:?}", host.fake.calls());
    }

    #[test]
    fn requests_made_during_a_reading_wait_and_are_read_once() {
        let store = store();
        linked(&store);
        let (release, gate) = channel();
        let mut host = TestHost::new(FakeHost::new());
        host.gate = Some(Arc::new(std::sync::Mutex::new(gate)));
        let mut backend = TestBackend::new(store, FixedClock::at(AT), None);
        backend.host = Some(host.clone());
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        worker.send(Job::ReadHost).unwrap();
        wait(&events, "Lendo", |e| {
            matches!(e, Event::Host(HostHealth::Reading)).then_some(())
        });
        worker.send(Job::ReadHost).unwrap();
        worker.send(Job::ReadHost).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(host.fake.calls().len(), 1, "one read at a time");
        release.send(()).unwrap();
        read_result(&events);
        release.send(()).unwrap();
        read_result(&events);
        drop(release);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            host.fake.calls().len(),
            2,
            "the two that were waiting become one"
        );
    }

    #[test]
    fn an_issue_that_closed_marks_the_notes_that_cite_it() {
        use ibid_core::host::{HostItemKind, HostState};
        let notes = crate::sample::Notes::new();
        notes.project(crate::sample::SITE);
        let clock = notes.clock();
        let project = block_on(
            notes
                .store()
                .entity_by_name(ibid_core::model::EntityKind::Project, crate::sample::SITE),
        )
        .unwrap()
        .unwrap()
        .id;
        block_on(ibid_core::usecases::link_repo(
            notes.store(),
            clock,
            project,
            &repo(),
        ))
        .unwrap();
        let open = crate::sample::host_item(
            &format!("{REPO}#14"),
            HostItemKind::Issue,
            "Formulário de adesão não envia no celular",
        );
        block_on(ibid_core::ports::Repos::put_host_items(
            notes.store(),
            std::slice::from_ref(&open),
        ))
        .unwrap();
        let cite = format!(
            r#"{{"claims":[{{"label":"c1","kind":"task","text":"Corrigir o formulário de adesão","entities":[{{"kind":"project","name":"{}"}},{{"kind":"issue","name":"{REPO}#14"}}],"due":null,"needs_answer":false}}],"relations":[],"question":null}}"#,
            crate::sample::SITE
        );
        let id = notes.note(
            &format!(
                "ver a {REPO}#14 antes do lançamento #{}",
                crate::sample::SITE
            ),
            Some(Ok(cite.clone())),
        );
        let closed = ibid_core::host::HostItem {
            state: HostState::Closed,
            closed_at: Some(clock.now() + chrono::Duration::hours(2)),
            ..open
        };
        // Written after the issue closed: it already knew, it did not win.
        notes.at(&(clock.now() + chrono::Duration::hours(3)).to_rfc3339());
        notes.note(
            &format!(
                "a {REPO}#14 fechou, conferir no celular #{}",
                crate::sample::SITE
            ),
            Some(Ok(cite.clone())),
        );
        let later = (clock.now() + chrono::Duration::hours(4)).to_rfc3339();
        let (worker, events, _) = with_host(
            notes.shared(),
            FakeHost::new().with_items(vec![closed.clone()]),
            &later,
        );
        worker.send(Job::ReadHost).unwrap();
        let stale = |events: &Receiver<Event>| {
            wait(events, "Stale", |e| match e {
                Event::Stale(s) => Some(s),
                _ => None,
            })
        };
        assert_eq!(stale(&events), [(closed.clone(), vec![id])]);
        // Undone: the notice leaves; redone, it returns.
        worker.send(Job::Undo(id)).unwrap();
        assert_eq!(stale(&events), []);
        worker.send(Job::Redo(id)).unwrap();
        assert_eq!(stale(&events), [(closed.clone(), vec![id])]);
        // After restarting, without reading GitHub: the notice comes from the cache.
        worker.close();
        let chat = crate::load::load_chat(notes.store(), notes.clock(), crate::load::PAGE).unwrap();
        assert_eq!(chat.shell.stale, [(closed, vec![id])]);
    }

    #[test]
    fn a_cited_issue_missing_from_the_cache_is_read_before_the_note_goes_to_the_model() {
        use ibid_core::host::HostItemKind;
        use ibid_core::ports::Repos;
        let store = store();
        linked(&store);
        let issue = crate::sample::host_item(
            &format!("{REPO}#7"),
            HostItemKind::Issue,
            "Formulário de adesão não envia no celular",
        );
        let host = TestHost::new(FakeHost::new().with_items(vec![issue.clone()]));
        let mut prompts = None;
        let r = super::super::tests::rig_with(store.clone(), |b| {
            b.host = Some(host.clone());
            prompts = b.model.lock().unwrap().as_ref().map(|m| m.prompts.clone());
        });
        let prompts = prompts.unwrap();
        // After the start-up round, so the call list below holds only this note's read.
        wait(&r.events, "Model", |e| {
            matches!(e, Event::Model(Some(_))).then_some(())
        });
        r.quiet(200);
        let text = format!("ver a #7 antes do lançamento #{}", crate::sample::SITE);
        r.send(&text);
        r.captured();
        r.started();
        assert_eq!(host.fake.calls(), [format!("item {REPO}#7")]);
        assert_eq!(block_on(store.host_item(&issue.at)).unwrap(), Some(issue));
        r.answer(task("Corrigir o formulário no celular"));
        r.finished();
        let listed = format!("{REPO}#7 [issue, aberta] Formulário de adesão");
        assert!(prompts.lock().unwrap()[0].contains(&listed));
        // Already in the cache: the next note citing it reads nothing.
        r.send(&text);
        r.captured();
        r.started();
        assert_eq!(host.fake.calls().len(), 1, "{:?}", host.fake.calls());
    }

    /// Another wake-up (here «Tentar agora») while the cited issue is still being read does not
    /// take the note: it waits for the read.
    #[test]
    fn a_note_waits_for_its_cited_issue_even_when_the_organizer_wakes_for_something_else() {
        use ibid_core::host::HostItemKind;
        let store = store();
        linked(&store);
        let issue = crate::sample::host_item(
            &format!("{REPO}#7"),
            HostItemKind::Issue,
            "Formulário de adesão não envia no celular",
        );
        let (release, gate) = std::sync::mpsc::channel();
        let host = TestHost {
            item_gate: Some(Arc::new(std::sync::Mutex::new(gate))),
            ..TestHost::new(FakeHost::new().with_items(vec![issue]))
        };
        let mut prompts = None;
        let r = super::super::tests::rig_with(store.clone(), |b| {
            b.host = Some(host.clone());
            prompts = b.model.lock().unwrap().as_ref().map(|m| m.prompts.clone());
        });
        let prompts = prompts.unwrap();
        wait(&r.events, "Model", |e| {
            matches!(e, Event::Model(Some(_))).then_some(())
        });
        r.quiet(200);
        r.send(&format!(
            "ver a #7 antes do lançamento #{}",
            crate::sample::SITE
        ));
        r.captured();
        r.worker.send(Job::RetryNow).unwrap();
        r.quiet(300);
        release.send(()).unwrap();
        r.started();
        r.answer(task("Corrigir o formulário no celular"));
        r.finished();
        let listed = format!("{REPO}#7 [issue, aberta] Formulário de adesão");
        assert!(prompts.lock().unwrap()[0].contains(&listed));
    }

    #[test]
    fn a_cited_issue_github_does_not_have_is_asked_for_once_per_session() {
        let store = store();
        linked(&store);
        let host = TestHost::new(FakeHost::new());
        let r = super::super::tests::rig_with(store.clone(), |b| {
            b.host = Some(host.clone());
        });
        wait(&r.events, "Model", |e| {
            matches!(e, Event::Model(Some(_))).then_some(())
        });
        r.quiet(200);
        let text = format!("a #99 não existe mais? #{}", crate::sample::SITE);
        r.send(&text);
        r.captured();
        r.started();
        r.answer(task("Conferir a issue que sumiu"));
        r.finished();
        r.send(&text);
        r.captured();
        r.started();
        assert_eq!(host.fake.calls(), [format!("item {REPO}#99")]);
    }

    /// The next state of the organizer.
    fn provider(r: &Rig) -> ProviderHealth {
        wait(&r.events, "Provider", |e| match e {
            Event::Provider(p) => Some(p),
            _ => None,
        })
    }

    #[test]
    fn a_missing_answer_takes_its_cause_and_the_next_organized_note_ends_it() {
        let since = AT.parse().unwrap();
        for (err, want) in [
            (StructurerError::Offline, ProviderHealth::Offline { since }),
            (
                StructurerError::LoggedOut,
                ProviderHealth::LoggedOut { since },
            ),
            (
                StructurerError::Unavailable,
                ProviderHealth::NoAnswer { since },
            ),
        ] {
            let r = rig();
            r.send("cliente pediu export em csv #api");
            r.captured();
            r.started();
            r.answer(Reply::Err(err.clone()));
            r.finished();
            // The first is the one from when the model was found.
            let mut seen = provider(&r);
            if seen == ProviderHealth::Ready {
                seen = provider(&r);
            }
            assert_eq!(seen, want, "{err:?}");
            // Down, the new note waits; "Tentar agora" takes it.
            r.send("o healthcheck da Fly tava com timeout");
            r.captured();
            r.worker.send(Job::RetryNow).unwrap();
            r.started();
            r.answer(task("Subir o timeout do healthcheck"));
            r.finished();
            assert_eq!(provider(&r), ProviderHealth::Ready);
        }
    }

    #[test]
    fn without_an_answer_one_note_goes_back_after_one_two_five_then_fifteen_minutes() {
        let store = store();
        let clock = FixedClock::at(AT);
        let unavailable = MessageState::Unstructured(StructureFailure::ProviderOffline);
        let old = block_on(capture(&*store, &clock, "sem rede: primeira", vec![])).unwrap();
        clock.advance(1);
        let new = block_on(capture(&*store, &clock, "sem rede: segunda", vec![])).unwrap();
        for id in [old, new] {
            block_on(store.set_message_state(id, unavailable, clock.now())).unwrap();
        }
        let r = rig_on(store);
        // On start both go back to the queue; the first call begins the outage, at 2:02 pm, and the
        // other waits for the probe.
        for _ in 0..2 {
            r.changed();
        }
        assert_eq!(r.started(), old);
        r.answer(Reply::Err(StructurerError::Offline));
        r.finished();
        let calls = |r: &Rig| r.calls.load(std::sync::atomic::Ordering::SeqCst);
        let tick = |r: &Rig, secs: i64| {
            r.clock.advance(secs);
            r.worker.send(Job::RetryStalled).unwrap();
        };
        // On each 60 s request; an attempt only at 1, 3 (1 + 2), 8 (+ 5) and 23 (+ 15) minutes. The
        // first takes the one that was waiting in the queue; after that, the newest stalled one
        // goes back to the queue.
        let mut minute = 0;
        for probe_at in [1, 3, 8, 23] {
            while minute + 1 < probe_at {
                tick(&r, 60);
                minute += 1;
                let before = calls(&r);
                r.quiet(80);
                assert_eq!(calls(&r), before, "at {minute} min, nothing");
            }
            tick(&r, 60);
            minute += 1;
            if probe_at > 1 {
                assert_eq!(
                    r.changed().message.id,
                    new,
                    "at {minute} min, only the newest"
                );
            }
            assert_eq!(r.started(), new);
            r.answer(Reply::Err(StructurerError::Offline));
            r.finished();
        }
        tick(&r, 15 * 60);
        assert_eq!(r.changed().message.id, new);
        assert_eq!(r.started(), new);
        r.answer(task("Segunda"));
        r.finished();
        // Back: the other is organized right after, without waiting for the next request.
        assert_eq!(r.changed().message.id, old);
        assert_eq!(r.started(), old);
        r.answer(task("Primeira"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    /// The network down without Claude Code knowing: each note takes 90 s and ends in "demorou".
    /// Two in a row begin the outage; after that only the probe calls the model, and when it
    /// answers all three are organized without a click.
    #[test]
    fn two_timeouts_in_a_row_stop_the_full_calls_until_a_probe_gets_an_answer() {
        let store = store();
        let clock = FixedClock::at(AT);
        let mut ids = Vec::new();
        for text in [
            "migração do importador",
            "ação do deploy ficou para amanhã",
            "não é só a rede",
        ] {
            ids.push(block_on(capture(&*store, &clock, text, vec![])).unwrap());
            clock.advance(1);
        }
        let r = rig_on(store);
        let calls = |r: &Rig| r.calls.load(std::sync::atomic::Ordering::SeqCst);
        for _ in 0..2 {
            r.started();
            r.answer(Reply::Err(StructurerError::Timeout));
            r.finished();
        }
        assert!(
            matches!(
                wait(&r.events, "a queda", |e| match e {
                    Event::Provider(p @ ProviderHealth::NoAnswer { .. }) => Some(p),
                    _ => None,
                }),
                ProviderHealth::NoAnswer { .. }
            ),
            "no answer, no known cause"
        );
        r.quiet(150);
        assert_eq!(calls(&r), 2, "the third does not go: 90 s each");
        // The 60 s request before 1 minute calls nothing.
        r.clock.advance(30);
        r.worker.send(Job::RetryStalled).unwrap();
        r.quiet(150);
        assert_eq!(calls(&r), 2, "at 30 s, nothing");
        // At 1 minute, a probe takes the one that was waiting in the queue; with no answer again,
        // the outage continues.
        r.clock.advance(30);
        r.worker.send(Job::RetryStalled).unwrap();
        assert_eq!(r.started(), ids[2]);
        r.answer(Reply::Err(StructurerError::Timeout));
        r.finished();
        r.quiet(150);
        assert_eq!(calls(&r), 3, "a single probe");
        // At 3 minutes, the probe gets an answer: everything is organized, without a click.
        r.clock.advance(120);
        r.worker.send(Job::RetryStalled).unwrap();
        let mut organized = std::collections::HashSet::new();
        let mut ready = false;
        while organized.len() < 3 || !ready {
            match r
                .events
                .recv_timeout(Duration::from_secs(5))
                .expect("evento")
            {
                Event::Started(_) => r.answer(task("Organizada")),
                Event::Finished(c, _) => {
                    assert_eq!(c.state, MessageState::Structured, "{c:?}");
                    organized.insert(c.message.id);
                }
                Event::Provider(p) => ready = p == ProviderHealth::Ready,
                _ => {}
            }
        }
        assert_eq!(organized, ids.into_iter().collect());
        assert_eq!(calls(&r), 6, "the probe that answered and the other two");
    }

    /// On start without network, the stalled ones go back to the queue, but only the first calls
    /// the model: the outage begins there and the others wait for the probe.
    #[test]
    fn at_start_during_an_outage_only_one_stalled_note_calls_the_model() {
        let store = store();
        let clock = FixedClock::at(AT);
        let offline = MessageState::Unstructured(StructureFailure::ProviderOffline);
        for n in 0..8 {
            let id = block_on(capture(
                &*store,
                &clock,
                &format!("sem rede: ação {n}"),
                vec![],
            ))
            .unwrap();
            block_on(store.set_message_state(id, offline, clock.now())).unwrap();
            clock.advance(1);
        }
        let r = rig_on(store);
        for _ in 0..8 {
            r.changed();
        }
        r.started();
        r.answer(Reply::Err(StructurerError::Offline));
        r.finished();
        r.quiet(200);
        assert_eq!(
            r.calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "1, not 8"
        );
    }

    /// Two slow notes begin the outage; a short note sent afterwards goes on the next probe, before
    /// any slow one.
    #[test]
    fn during_a_slow_outage_the_probe_tries_a_waiting_note_before_a_timed_out_one() {
        let store = store();
        let clock = FixedClock::at(AT);
        for text in ["migração inteira do importador", "ação longa do deploy"] {
            block_on(capture(&*store, &clock, text, vec![])).unwrap();
            clock.advance(1);
        }
        let r = rig_on(store);
        let calls = |r: &Rig| r.calls.load(std::sync::atomic::Ordering::SeqCst);
        for _ in 0..2 {
            r.started();
            r.answer(Reply::Err(StructurerError::Timeout));
            r.finished();
        }
        r.send("não é só a rede");
        let short = r.captured().message.id;
        r.quiet(150);
        assert_eq!(calls(&r), 2, "while down, the new note waits for the probe");
        r.clock.advance(60);
        r.worker.send(Job::RetryStalled).unwrap();
        assert_eq!(r.started(), short, "the probe takes the one that waits");
        r.answer(task("Conferir a rede"));
        let done = r.finished();
        assert_eq!(done.message.id, short);
        assert_eq!(done.state, MessageState::Structured);
        // Back: the ones that took too long return to the queue, with the attempts they already
        // spent.
        let next = loop {
            match r.next() {
                Event::Started(id) => break id,
                // The cards of the ones going back to the queue change state first.
                Event::Changed(_) => {}
                ev => panic!("expected Started, got {}", crate::worker::tests::name(&ev)),
            }
        };
        assert_ne!(
            next, short,
            "after the probe, one of the ones that took too long"
        );
    }

    /// Unavailable: the model is searched for again; uninstalled, the banner says the program is
    /// missing.
    #[test]
    fn after_an_unavailable_call_the_model_is_looked_for_again() {
        let store = store();
        let (model, replies, _) = crate::testing::Scripted::new();
        let backend = TestBackend::new(store, FixedClock::at(AT), Some(model));
        let found = backend.model.clone();
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        send(&worker, "cliente pediu export em csv #api");
        let mut started = false;
        while !started {
            started = matches!(next(&events), Event::Started(_));
        }
        // Uninstalled while it was thinking.
        *found.lock().unwrap() = None;
        replies
            .send(Reply::Err(StructurerError::Unavailable))
            .unwrap();
        send(&worker, "outra nota: migração");
        let p = wait(&events, "Missing", |e| match e {
            Event::Provider(p @ ProviderHealth::Missing { .. }) => Some(p),
            _ => None,
        });
        assert_eq!(
            p,
            ProviderHealth::Missing {
                provider: "claude".into()
            }
        );
    }

    #[test]
    fn the_outage_ends_when_its_only_note_is_purged() {
        let r = rig();
        r.send("cliente pediu export em csv #api");
        let id = r.captured().message.id;
        r.started();
        r.answer(Reply::Err(StructurerError::Offline));
        r.finished();
        let mut seen = provider(&r);
        if seen == ProviderHealth::Ready {
            seen = provider(&r);
        }
        assert!(matches!(seen, ProviderHealth::Offline { .. }));
        r.worker.send(Job::Purge(id)).unwrap();
        assert_eq!(provider(&r), ProviderHealth::Ready, "nothing more to show");
    }

    #[test]
    fn without_a_provider_setting_it_reports_not_configured() {
        let mut backend = TestBackend::new(store(), FixedClock::at(AT), None);
        backend.configured = false;
        let (tx, events) = channel();
        let (_worker, events) = spawned(backend, tx, events);
        let p = wait(&events, "Provider", |e| match e {
            Event::Provider(p) => Some(p),
            _ => None,
        });
        assert_eq!(p, ProviderHealth::NotConfigured);
    }

    #[test]
    fn try_now_with_nothing_left_to_try_ends_the_banner_before_it_answers() {
        let r = rig();
        r.send("cliente pediu export em csv #api");
        let id = r.captured().message.id;
        r.started();
        r.answer(Reply::Err(StructurerError::Offline));
        r.finished();
        let mut seen = provider(&r);
        if seen == ProviderHealth::Ready {
            seen = provider(&r);
        }
        assert!(matches!(seen, ProviderHealth::Offline { .. }));
        // Organized by another path (the CLI): no stalled note is left.
        block_on(
            r.store
                .set_message_state(id, MessageState::Structured, FixedClock::at(AT).now()),
        )
        .unwrap();
        let asked = r.worker.send(Job::RetryNow).unwrap();
        let order = std::cell::RefCell::new(Vec::new());
        wait(&r.events, "Done", |e| match e {
            Event::Provider(p) => {
                order.borrow_mut().push(format!("{p:?}"));
                None
            }
            Event::Done(s) if s == asked => Some(()),
            _ => None,
        });
        assert_eq!(
            order.into_inner(),
            ["Ready"],
            "ready before the end of the request"
        );
        assert_eq!(
            r.calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "did not call again"
        );
    }

    #[test]
    fn try_now_retries_at_once_without_waiting_for_the_next_probe() {
        let store = store();
        let clock = FixedClock::at(AT);
        let id = block_on(capture(&*store, &clock, "sem rede: ação", vec![])).unwrap();
        let unavailable = MessageState::Unstructured(StructureFailure::ProviderUnavailable);
        block_on(store.set_message_state(id, unavailable, clock.now())).unwrap();
        let r = rig_on(store);
        assert_eq!(r.changed().message.id, id);
        r.started();
        r.answer(Reply::Err(StructurerError::Unavailable));
        r.finished();
        // Down for less than a minute: the 60 s request would not try; the person asks.
        let asked = r.worker.send(Job::RetryNow).unwrap();
        assert_eq!(r.changed().message.id, id, "the person asked: tries again");
        r.started();
        r.answer(task("Ação"));
        assert_eq!(r.finished().state, MessageState::Structured);
        wait(&r.events, "Done", |e| {
            matches!(e, Event::Done(s) if s == asked).then_some(())
        });
    }

    #[test]
    fn try_now_does_not_push_the_automatic_probe_back() {
        let at = |m: i64| FixedClock::at(AT).now() + chrono::Duration::minutes(m);
        let mut h = super::Health::default();
        h.failed(StructureFailure::ProviderOffline, at(0));
        // Three "Tentar agora" in the first minute: each one tries, none counts as a probe.
        for _ in 0..3 {
            assert!(h.try_one(true, at(0)), "the person asked: tries");
        }
        assert!(!h.try_one(false, at(0)), "1 minute has not passed yet");
        assert!(h.try_one(false, at(1)), "the first probe stays at 1 minute");
        assert!(!h.try_one(false, at(2)), "the next one waits 2 minutes");
        assert!(h.try_one(false, at(3)));
    }

    /// The fake `gh`: records its own pid (one per call) and sleeps 30 s, ignoring SIGTERM.
    fn sleeping_gh(dir: &std::path::Path) -> ibid_github::GhHost {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("gh");
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\ntrap '' TERM\necho $$ >> '{}/pids'\nexec sleep 30\n",
                dir.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        ibid_github::GhHost::find_in(&[dir.to_path_buf()]).expect("o gh falso")
    }

    /// Alive and not a zombie.
    fn alive(pid: &str) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
            s.rsplit_once(')')
                .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
        })
    }

    #[test]
    fn closing_during_a_reading_kills_gh_reads_nothing_more_and_records_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = store();
        linked(&store);
        let mut host = TestHost::new(FakeHost::new());
        host.gh = Some(sleeping_gh(dir.path()));
        let mut backend = TestBackend::new(store.clone(), FixedClock::at(AT), None);
        backend.host = Some(host.clone());
        let (tx, events) = channel();
        let (worker, events) = spawned(backend, tx, events);
        worker.send(Job::ReadHost).unwrap();
        wait(&events, "Lendo", |e| {
            matches!(e, Event::Host(HostHealth::Reading)).then_some(())
        });
        let pids = dir.path().join("pids");
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while !std::fs::read_to_string(&pids).is_ok_and(|s| s.ends_with('\n')) {
            assert!(
                std::time::Instant::now() < until,
                "the fake gh did not start"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // Requested during the read: it stays in the read thread's queue.
        worker.send(Job::ReadHost).unwrap();
        let t = std::time::Instant::now();
        worker.close();
        let took = t.elapsed();
        let pid = std::fs::read_to_string(&pids)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .to_owned();
        let until = std::time::Instant::now() + Duration::from_secs(2);
        while alive(&pid) && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        let left = alive(&pid);
        if left {
            // Does not leave the mutant's `sleep` behind.
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid])
                .status();
        }
        assert!(!left, "gh {pid} was left running");
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert_eq!(
            host.fake.calls(),
            [format!("open_items {REPO}")],
            "a read requested after the cut does not run"
        );
        assert_eq!(
            block_on(ibid_core::ports::Repos::last_read(&*store, &repo())).unwrap(),
            None
        );
    }
}
