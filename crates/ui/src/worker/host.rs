//! A leitura do GitHub (a terceira thread) e o que a thread de organizar sabe de quem organiza.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use chrono::{DateTime, Utc};

use ibid_core::host::RepoRef;
use ibid_core::model::StructureFailure;
use ibid_core::ports::{Cancel, Clock, Repos, StoreError};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    ImportError, ListError, import_and_read, importable, link_and_read, oldest_read, read_host,
    sidebar, unlink_repo,
};
use pollster::block_on;

use super::{Backend, Event, Job, JobError, Report, ReposError, Seq};
use crate::health::{Down, HostHealth, ProviderHealth, after_failure, probe_gap, provider_health};

/// O que a thread de organizar sabe de quem organiza: a queda em curso (se há) e as tentativas
/// feitas nela. Não guarda uma lista: o tamanho não cresce com o tempo fora do ar.
#[derive(Default)]
pub(super) struct Health {
    down: Option<Down>,
    probes: u32,
    probed_at: Option<DateTime<Utc>>,
    /// Quando o modelo demorou demais, se a falha mais recente foi essa (a primeira de seguida).
    timed_out: Option<DateTime<Utc>>,
    /// O provedor nas configurações (o do modelo achado, quando há).
    pub(super) configured: Option<String>,
    told: Option<ProviderHealth>,
}

impl Health {
    fn now(&self, found: bool) -> ProviderHealth {
        provider_health(self.down, self.configured.as_deref(), found)
    }

    /// Sem resposta do modelo agora (sem login, sem rede ou sem causa conhecida).
    pub(super) fn down(&self) -> bool {
        self.down.is_some()
    }

    /// Fora do ar porque o modelo demora demais: cada chamada leva o tempo todo, então só a
    /// sondagem chama, e as que demoraram contam como paradas pela queda.
    pub(super) fn slow(&self) -> bool {
        self.down
            .is_some_and(|d| d.why == StructureFailure::Timeout)
    }

    /// A falha mais recente da queda foi "indisponível": o programa pode ter saído do `PATH`.
    pub(super) fn unavailable(&self) -> bool {
        self.down
            .is_some_and(|d| d.why == StructureFailure::ProviderUnavailable)
    }

    /// Uma falha de organizar em `at`.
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

    /// O modelo respondeu, ou não há mais nota que mostre que ele não responde.
    pub(super) fn answered(&mut self) {
        self.down = None;
        self.timed_out = None;
        self.probes = 0;
        self.probed_at = None;
    }

    /// Fora do ar há tempo bastante desde a última tentativa (ou desde o começo da queda).
    pub(super) fn probe_due(&self, now: DateTime<Utc>) -> bool {
        self.down
            .is_some_and(|d| now - self.probed_at.unwrap_or(d.since) >= probe_gap(self.probes))
    }

    /// Uma nota vai agora, para ver se voltou: quando a pessoa pede (`asked`) ou quando é hora
    /// da sondagem. Só a sondagem conta no espaçamento: "Tentar agora" não adia a próxima.
    pub(super) fn try_one(&mut self, asked: bool, now: DateTime<Utc>) -> bool {
        if self.probe_due(now) {
            self.probes += 1;
            self.probed_at = Some(now);
            return true;
        }
        asked
    }

    /// Conta à janela, se mudou.
    pub(super) fn tell(&mut self, report: &Report, found: bool) {
        let now = self.now(found);
        if self.told.as_ref() != Some(&now) {
            report(Event::Provider(now.clone()));
            self.told = Some(now);
        }
    }
}

/// A thread de ler o GitHub: um pedido de cada vez, na ordem em que chegaram; os `ReadHost` que
/// chegam durante uma leitura viram um só. Nunca escreve no GitHub (`read_host`, `importable`,
/// `import_and_read` e `link_and_read` só leem lá).
/// Cortada (`cancel`, a janela fechando), não lê mais nada.
pub(super) fn reader<D: Backend>(
    deps: &D,
    report: &Report,
    inbox: Receiver<(Seq, Job)>,
    cancel: &Cancel,
) {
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
                    // Sem resposta do banco, ou um erro do ibid: a linha diz que não leu (nunca
                    // fica vazia).
                    report(Event::Host(match done {
                        Ok(Ok(now)) => now,
                        Ok(Err(_)) | Err(_) => HostHealth::NotRead,
                    }));
                }
                job => {
                    let done = catch_unwind(AssertUnwindSafe(|| {
                        repos_job(deps, report, seq, job, cancel)
                    }));
                    if done.is_err() {
                        // Os projetos criados (ou ligados) antes do erro chegam à barra lateral.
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

/// «Novo projeto» e «Ligar repositórios»: a lista, criar a partir dela ou ligar. Sem `gh`, nada é
/// criado nem ligado, e a resposta diz que ele falta.
fn repos_job<D: Backend>(deps: &D, report: &Report, seq: Seq, job: Job, cancel: &Cancel) {
    let (store, clock) = (deps.store(), deps.clock());
    let Some(host) = deps.find_host(cancel) else {
        report(Event::Repos(seq, Err(ReposError::NoGh)));
        return;
    };
    // Os projetos novos (ou o ícone do ligado) na barra lateral e o que vence com a leitura.
    let tell = || {
        if let Ok((inbox, rows)) = block_on(sidebar(store)) {
            report(Event::Sidebar(inbox, rows));
        }
        if let Ok(stale) = block_on(stale_notes(store)) {
            report(Event::Stale(stale));
        }
    };
    match job {
        Job::Repos(project) => {
            let rows = block_on(importable(store, &host, project)).map_err(|e| match e {
                ListError::Host(e) => ReposError::Host(e),
                ListError::Store(_) => ReposError::Store,
            });
            report(Event::Repos(seq, rows));
        }
        Job::Import(repos) => {
            let (mut made, mut not_made) = (Vec::new(), Vec::new());
            for repo in repos {
                match block_on(import_and_read(store, &host, clock, &repo)) {
                    Ok((id, _)) => made.push((id, repo.name().to_owned())),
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
        Job::Link {
            project,
            repos,
            unlink,
        } => {
            let mut not_linked = Vec::new();
            let mut done = crate::health::ProjectRead::default();
            let total = repos.len() + unlink.len();
            // Desligar primeiro: uma linha no banco do ibid; o `gh` não é chamado para isso.
            for repo in unlink {
                match block_on(unlink_repo(store, clock, project, &repo)) {
                    Ok(()) => done.dropped.push(repo),
                    Err(e) => not_linked.push((repo, ImportError::Repo(e))),
                }
            }
            for repo in repos {
                match block_on(link_and_read(store, &host, clock, project, &repo)) {
                    // A ligação fica; o que a leitura não leu é dito (aqui e na linha do GitHub).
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
            done.of = block_on(store.linked_repos()).map_or(0, |l| l.len());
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

/// Uma leitura: sem `gh` ou sem repositório ligado, não chama nada.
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
    // Refeito pelo cache inteiro: o que fechou agora entra, o que reabriu sai.
    report(Event::Stale(block_on(stale_notes(store))?));
    if done.failed.is_empty() {
        return Ok(HostHealth::Read { at: clock.now() });
    }
    // Os repositórios que falharam têm o cache da última leitura deles: a mais antiga vale, e
    // um nunca lido deixa sem data.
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

    // ---- GitHub e quem organiza ----

    const REPO: &str = "cooperativa-sul/site-institucional-da-cooperativa-2027";

    fn repo() -> ibid_core::host::RepoRef {
        REPO.parse().unwrap()
    }

    /// O primeiro evento que `pick` aceita, em até 5 s.
    fn wait<T>(events: &Receiver<Event>, what: &str, pick: impl Fn(Event) -> Option<T>) -> T {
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

    /// O próximo estado da leitura que não seja "Lendo".
    fn read_result(events: &Receiver<Event>) -> HostHealth {
        wait(events, "o fim da leitura", |e| match e {
            Event::Host(HostHealth::Reading) => None,
            Event::Host(h) => Some(h),
            _ => None,
        })
    }

    /// O projeto do site com o repositório ligado.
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
        // Um terceiro, nunca lido, também falha: a última leitura dos que falharam não existe.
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
        // O app é lido às 15h; depois os dois falham: vale a leitura mais antiga, a da api.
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
            ev => panic!("esperava Captured, veio {}", name(&ev)),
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
        assert_eq!(host.fake.calls().len(), 1, "uma leitura de cada vez");
        release.send(()).unwrap();
        read_result(&events);
        release.send(()).unwrap();
        read_result(&events);
        drop(release);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            host.fake.calls().len(),
            2,
            "as duas que esperavam viram uma"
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
        // Escrita depois de a issue fechar: já sabia, não venceu.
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
        // Desfeita: o aviso sai; refeita, volta.
        worker.send(Job::Undo(id)).unwrap();
        assert_eq!(stale(&events), []);
        worker.send(Job::Redo(id)).unwrap();
        assert_eq!(stale(&events), [(closed.clone(), vec![id])]);
        // Depois de reiniciar, sem ler o GitHub: o aviso vem do cache.
        worker.close();
        let chat = crate::load::load_chat(notes.store(), notes.clock(), crate::load::PAGE).unwrap();
        assert_eq!(chat.shell.stale, [(closed, vec![id])]);
    }

    /// O próximo estado de quem organiza.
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
            // O primeiro é o de quando o modelo foi achado.
            let mut seen = provider(&r);
            if seen == ProviderHealth::Ready {
                seen = provider(&r);
            }
            assert_eq!(seen, want, "{err:?}");
            // Fora do ar, a nota nova espera; "Tentar agora" a leva.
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
        // Ao abrir as duas voltam para a fila; a primeira chamada começa a queda, às 14h02, e a
        // outra espera a sondagem.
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
        // A cada pedido de 60 s; tentativa só aos 1, 3 (1 + 2), 8 (+ 5) e 23 (+ 15) minutos. A
        // primeira leva a que esperava na fila; depois, a parada mais nova volta para a fila.
        let mut minute = 0;
        for probe_at in [1, 3, 8, 23] {
            while minute + 1 < probe_at {
                tick(&r, 60);
                minute += 1;
                let before = calls(&r);
                r.quiet(80);
                assert_eq!(calls(&r), before, "aos {minute} min, nada");
            }
            tick(&r, 60);
            minute += 1;
            if probe_at > 1 {
                assert_eq!(
                    r.changed().message.id,
                    new,
                    "aos {minute} min, só a mais nova"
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
        // Voltou: a outra é organizada em seguida, sem esperar o próximo pedido.
        assert_eq!(r.changed().message.id, old);
        assert_eq!(r.started(), old);
        r.answer(task("Primeira"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    /// A rede caída sem o Claude Code saber: cada nota leva 90 s e acaba em "demorou". Duas
    /// seguidas começam a queda; depois disso só a sondagem chama o modelo, e quando ele responde
    /// as três são organizadas sem clique.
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
            "sem resposta, sem causa conhecida"
        );
        r.quiet(150);
        assert_eq!(calls(&r), 2, "a terceira não vai: 90 s cada");
        // O pedido de 60 s antes de 1 minuto não chama nada.
        r.clock.advance(30);
        r.worker.send(Job::RetryStalled).unwrap();
        r.quiet(150);
        assert_eq!(calls(&r), 2, "aos 30 s, nada");
        // Ao 1 minuto, uma sondagem leva a que esperava na fila; sem resposta de novo, continua
        // a queda.
        r.clock.advance(30);
        r.worker.send(Job::RetryStalled).unwrap();
        assert_eq!(r.started(), ids[2]);
        r.answer(Reply::Err(StructurerError::Timeout));
        r.finished();
        r.quiet(150);
        assert_eq!(calls(&r), 3, "uma sondagem só");
        // Aos 3 minutos, a sondagem recebe resposta: tudo é organizado, sem clique.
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
        assert_eq!(calls(&r), 6, "a sondagem que respondeu e as outras duas");
    }

    /// Ao abrir sem rede, as paradas voltam para a fila, mas só a primeira chama o modelo: a
    /// queda começa nela e as outras esperam a sondagem.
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
            "1, não 8"
        );
    }

    /// Duas notas lentas começam a queda; uma nota curta enviada depois vai na próxima
    /// sondagem, antes de qualquer lenta.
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
        assert_eq!(calls(&r), 2, "fora do ar, a nota nova espera a sondagem");
        r.clock.advance(60);
        r.worker.send(Job::RetryStalled).unwrap();
        assert_eq!(r.started(), short, "a sondagem leva a que espera");
        r.answer(task("Conferir a rede"));
        let done = r.finished();
        assert_eq!(done.message.id, short);
        assert_eq!(done.state, MessageState::Structured);
        // De volta: as que demoraram voltam à fila, com as tentativas que já gastaram.
        let next = loop {
            match r.next() {
                Event::Started(id) => break id,
                // Os cartões das que voltam à fila mudam de estado antes.
                Event::Changed(_) => {}
                ev => panic!("esperava Started, veio {}", crate::worker::tests::name(&ev)),
            }
        };
        assert_ne!(next, short, "depois da sondagem, uma das que demoraram");
    }

    /// Indisponível: o modelo é procurado de novo; desinstalado, a faixa diz que falta o programa.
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
        // Desinstalado enquanto pensava.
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
        assert_eq!(provider(&r), ProviderHealth::Ready, "nada mais a mostrar");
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
        // Organizada por outro caminho (a CLI): não sobra nota parada.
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
            "pronto antes do fim do pedido"
        );
        assert_eq!(
            r.calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "não chamou de novo"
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
        // Fora do ar há menos de um minuto: o pedido de 60 s não tentaria; a pessoa pede.
        let asked = r.worker.send(Job::RetryNow).unwrap();
        assert_eq!(r.changed().message.id, id, "a pessoa pediu: tenta de novo");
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
        // Três "Tentar agora" no primeiro minuto: cada um tenta, nenhum conta como sondagem.
        for _ in 0..3 {
            assert!(h.try_one(true, at(0)), "a pessoa pediu: tenta");
        }
        assert!(!h.try_one(false, at(0)), "ainda não deu 1 minuto");
        assert!(
            h.try_one(false, at(1)),
            "a primeira sondagem continua em 1 minuto"
        );
        assert!(!h.try_one(false, at(2)), "a próxima espera 2 minutos");
        assert!(h.try_one(false, at(3)));
    }

    /// O `gh` falso: anota o próprio pid (um por chamada) e dorme 30 s, ignorando o SIGTERM.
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

    /// Vivo e não zumbi.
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
            assert!(std::time::Instant::now() < until, "o gh falso não começou");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Pedida durante a leitura: fica na fila da thread de ler.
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
            // Não deixa o `sleep` do mutante para trás.
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &pid])
                .status();
        }
        assert!(!left, "o gh {pid} sobrou");
        assert!(took < Duration::from_secs(2), "{took:?}");
        assert_eq!(
            host.fake.calls(),
            [format!("open_items {REPO}")],
            "a leitura pedida depois do corte não roda"
        );
        assert_eq!(
            block_on(ibid_core::ports::Repos::last_read(&*store, &repo())).unwrap(),
            None
        );
    }
}
