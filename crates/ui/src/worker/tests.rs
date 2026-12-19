use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use ibid_core::card::Card;
use ibid_core::ids::{DeviceId, MessageId};
use ibid_core::mentions::Offer;
use ibid_core::model::{MessageState, StructureFailure};
use ibid_core::ports::{Clock, Store, StructurerError};
use ibid_core::testing::{FixedClock, MemStore};
use ibid_core::usecases::{NameError, capture};
use pollster::block_on;

use super::{Event, Job, JobError, Worker};
use crate::sample::{item, reply};
use crate::testing::{Reply, Scripted, TestBackend};

pub(super) const AT: &str = "2026-12-18T14:02:00Z";

pub(super) struct Rig {
    pub(super) worker: Worker,
    pub(super) events: Receiver<Event>,
    model: Sender<Reply>,
    pub(super) calls: Arc<std::sync::atomic::AtomicUsize>,
    pub(super) store: Arc<MemStore>,
    /// O relógio do trabalhador: o teste anda com ele.
    pub(super) clock: Arc<FixedClock>,
}

/// Um trabalhador sobre `store` com o modelo de mentira, contando o que acontece num canal.
pub(super) fn rig_on(store: Arc<MemStore>) -> Rig {
    rig_with(store, |_| {})
}

/// Como `rig_on`, com o que `f` muda no trabalhador de teste antes de começar.
pub(super) fn rig_with(store: Arc<MemStore>, f: impl FnOnce(&mut TestBackend<MemStore>)) -> Rig {
    let (model, replies, calls) = Scripted::new();
    let (tx, events) = channel();
    let mut backend = TestBackend::new(store.clone(), FixedClock::at(AT), Some(model));
    f(&mut backend);
    let clock = backend.clock.clone();
    let (worker, events) = spawned(backend, tx, events);
    Rig {
        worker,
        events,
        model: replies,
        calls,
        store,
        clock,
    }
}

/// O trabalhador sobre `backend`, contando o que acontece no canal `tx`.
pub(super) fn spawned(
    backend: TestBackend<MemStore>,
    tx: Sender<Event>,
    events: Receiver<Event>,
) -> (Worker, Receiver<Event>) {
    let tx = std::sync::Mutex::new(tx);
    let worker = Worker::spawn(backend, move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    })
    .expect("as threads do trabalhador");
    (worker, events)
}

pub(super) fn store() -> Arc<MemStore> {
    Arc::new(MemStore::new(DeviceId::new(FixedClock::at(AT).now())))
}

pub(super) fn rig() -> Rig {
    rig_on(store())
}

impl Rig {
    pub(super) fn send(&self, text: &str) {
        send(&self.worker, text);
    }

    pub(super) fn next(&self) -> Event {
        next(&self.events)
    }

    pub(super) fn quiet(&self, ms: u64) {
        quiet(&self.events, ms)
    }

    pub(super) fn captured(&self) -> Card {
        match self.next() {
            Event::Captured(_, c) => c,
            ev => panic!("esperava Captured, veio {}", name(&ev)),
        }
    }

    pub(super) fn started(&self) -> MessageId {
        match self.next() {
            Event::Started(id) => id,
            ev => panic!("esperava Started, veio {}", name(&ev)),
        }
    }

    pub(super) fn finished(&self) -> Card {
        match self.next() {
            Event::Finished(c, _) => c,
            ev => panic!("esperava Finished, veio {}", name(&ev)),
        }
    }

    pub(super) fn changed(&self) -> Card {
        match self.next() {
            Event::Changed(c) => c,
            ev => panic!("esperava Changed, veio {}", name(&ev)),
        }
    }

    pub(super) fn answer(&self, r: Reply) {
        self.model.send(r).unwrap();
    }

    fn state(&self, id: MessageId) -> MessageState {
        block_on(self.store.message_state(id)).unwrap()
    }
}

pub(super) fn send(worker: &Worker, text: &str) {
    worker
        .send(Job::Send {
            text: text.into(),
            images: vec![],
        })
        .unwrap();
}

/// O próximo evento que não seja da barra lateral, da lista de `#` e `@`, de quem organiza
/// nem um "terminou bem".
pub(super) fn next(events: &Receiver<Event>) -> Event {
    loop {
        match events.recv_timeout(Duration::from_secs(5)) {
            Ok(
                Event::Sidebar(..)
                | Event::Source(_)
                | Event::Model(_)
                | Event::Done(_)
                | Event::Provider(_)
                | Event::Host(_)
                | Event::Stale(_),
            ) => {}
            Ok(ev) => return ev,
            Err(_) => panic!("nenhum evento em 5 s"),
        }
    }
}

/// Nada além disso nesse tempo.
pub(super) fn quiet(events: &Receiver<Event>, ms: u64) {
    let until = std::time::Instant::now() + Duration::from_millis(ms);
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        match events.recv_timeout(left) {
            Ok(
                Event::Sidebar(..)
                | Event::Source(_)
                | Event::Model(_)
                | Event::Done(_)
                | Event::Provider(_)
                | Event::Host(_)
                | Event::Stale(_),
            ) => {}
            Ok(ev) => panic!("evento inesperado: {}", name(&ev)),
            Err(_) => return,
        }
    }
}

pub(super) fn name(ev: &Event) -> &'static str {
    match ev {
        Event::Loaded(_) => "Loaded",
        Event::Model(_) => "Model",
        Event::Captured(..) => "Captured",
        Event::Done(_) => "Done",
        Event::Started(_) => "Started",
        Event::ImagesNotRead(_) => "ImagesNotRead",
        Event::Thumb(..) => "Thumb",
        Event::Finished(..) => "Finished",
        Event::Changed(_) => "Changed",
        Event::Removed(_) => "Removed",
        Event::Older(_) => "Older",
        Event::Sidebar(..) => "Sidebar",
        Event::Source(_) => "Source",
        Event::Created(_) => "Created",
        Event::Failed(..) => "Failed",
        Event::Preview(..) => "Preview",
        Event::Provider(_) => "Provider",
        Event::Host(_) => "Host",
        Event::Stale(_) => "Stale",
        Event::Project(..) => "Project",
        Event::Settings(..) => "Settings",
        Event::Installed(_) => "Installed",
        Event::Saved(..) => "Saved",
        Event::FirstRun(_) => "FirstRun",
        Event::Repos(..) => "Repos",
        Event::Imported { .. } => "Imported",
        Event::Linked { .. } => "Linked",
        Event::FirstRunSkipped => "FirstRunSkipped",
        Event::Found(..) => "Found",
        Event::Moved { .. } => "Moved",
        Event::Item(..) => "Item",
    }
}

pub(super) fn task(text: &str) -> Reply {
    Reply::Ok(reply(&[item("task", text, &[])], &[], None))
}

#[test]
fn send_reports_captured_before_the_model_is_released() {
    let r = rig();
    r.send("migração do banco não é só trocar");
    let card = r.captured();
    assert_eq!(card.message.text, "migração do banco não é só trocar");
    assert_eq!(card.state, MessageState::Waiting);
    assert_eq!(r.started(), card.message.id);
    r.quiet(100);
    assert_eq!(r.state(card.message.id), MessageState::Waiting, "guardada");
    r.answer(task("Rever a migração"));
    let done = r.finished();
    assert_eq!(done.message.id, card.message.id);
    assert_eq!(done.state, MessageState::Structured);
    assert_eq!(done.lines[0].claim.text, "Rever a migração");
}

#[test]
fn two_sends_during_one_call_are_stored_before_it_ends_and_organized_in_order() {
    let r = rig();
    r.send("primeira: ação");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.send("segunda: migração");
    let b = r.captured().message.id;
    r.send("terceira: água viva");
    let c = r.captured().message.id;
    assert!(
        r.calls.load(Ordering::SeqCst) <= 1,
        "o modelo ainda na primeira"
    );
    assert_eq!(r.state(b), MessageState::Waiting);
    assert_eq!(r.state(c), MessageState::Waiting);
    for (id, text) in [(a, "Ação"), (b, "Migração"), (c, "Água viva")] {
        if id != a {
            assert_eq!(r.started(), id);
        }
        r.answer(task(text));
        let done = r.finished();
        assert_eq!(done.message.id, id, "em ordem");
        assert_eq!(done.lines[0].claim.text, text);
    }
}

/// O banco não guarda o que o modelo respondeu: na segunda vez a nota fica "Não organizada"
/// por um erro do ibid, e a fila segue.
#[test]
fn a_store_that_fails_twice_after_the_answer_stops_calling_the_model_for_that_note() {
    let store = store();
    store.fail_commits(2);
    let r = rig_on(store);
    r.send("migração do banco");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.send("ação seguinte");
    let b = r.captured().message.id;
    r.answer(task("Migrar o banco"));
    assert!(matches!(r.next(), Event::Failed(None, JobError::Store(_))));
    // O próximo aviso começa outra volta (o envio de `b` pode já ter avisado).
    r.worker.send(Job::RetryStalled).unwrap();
    assert_eq!(r.started(), a, "a primeira ainda espera");
    r.answer(task("Migrar o banco"));
    let failed = r.finished();
    assert_eq!(failed.message.id, a);
    assert_eq!(
        failed.state,
        MessageState::Unstructured(StructureFailure::Internal)
    );
    assert_eq!(r.started(), b, "a fila segue");
    r.answer(task("Ação seguinte"));
    assert_eq!(r.finished().state, MessageState::Structured);
    assert_eq!(
        r.calls.load(Ordering::SeqCst),
        3,
        "2 chamadas para a primeira"
    );
}

/// Uma nota organizada pode citar um item que já fechou: o aviso é refeito.
#[test]
fn organizing_a_note_redoes_the_stale_warning() {
    let r = rig();
    r.send("revisar acme/site#14 na migração");
    r.captured();
    r.started();
    r.answer(task("Revisar a migração"));
    r.finished();
    let until = std::time::Instant::now() + Duration::from_secs(2);
    let mut stale = false;
    while !stale && let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        stale = matches!(r.events.recv_timeout(left), Ok(Event::Stale(_)));
    }
    assert!(stale, "o aviso de possivelmente vencido refeito");
}

#[test]
fn a_model_error_finishes_unorganized_and_the_next_job_runs() {
    let r = rig();
    r.send("deploy na Fly falhou");
    let a = r.captured().message.id;
    r.started();
    // Uma resposta que não se lê é uma resposta: não começa queda nenhuma.
    r.answer(Reply::Err(StructurerError::Failed("quebrou".into())));
    let done = r.finished();
    assert_eq!(done.message.id, a);
    assert_eq!(
        done.state,
        MessageState::Unstructured(StructureFailure::InvalidResponse)
    );
    r.send("ação seguinte");
    let b = r.captured().message.id;
    assert_eq!(r.started(), b);
    r.answer(task("Ação seguinte"));
    assert_eq!(r.finished().state, MessageState::Structured);
}

#[test]
fn a_note_whose_organizing_panics_is_left_not_organized_and_the_next_one_is_organized() {
    let r = rig();
    r.send("nota que quebra o modelo");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.send("nota depois do pânico: migração");
    let b = r.captured().message.id;
    r.answer(Reply::Panic);
    let done = r.finished();
    assert_eq!(done.message.id, a);
    let internal = MessageState::Unstructured(StructureFailure::Internal);
    assert_eq!(done.state, internal, "sai da fila: Não organizada");
    assert_eq!(r.started(), b);
    r.answer(task("Migração"));
    let done = r.finished();
    assert_eq!(done.message.id, b);
    assert_eq!(done.state, MessageState::Structured);
    // Um erro do ibid não é tentado de novo sozinho.
    r.worker.send(Job::RetryStalled).unwrap();
    r.quiet(150);
    assert_eq!(r.calls.load(Ordering::SeqCst), 2);
    assert_eq!(r.state(a), internal);
}

#[test]
fn a_store_error_stops_organizing_until_the_next_tick() {
    let store = store();
    let clock = FixedClock::at(AT);
    let id = block_on(capture(&*store, &clock, "ficou na fila: ação", vec![])).unwrap();
    store.fail_queue(1);
    let r = rig_on(store);
    assert!(matches!(r.next(), Event::Failed(None, JobError::Store(_))));
    r.quiet(150);
    assert_eq!(r.state(id), MessageState::Waiting);
    // O pedido de 60 s acorda quem organiza.
    r.worker.send(Job::RetryStalled).unwrap();
    assert_eq!(r.started(), id);
    r.answer(task("Ação"));
    assert_eq!(r.finished().state, MessageState::Structured);
}

#[test]
fn retry_of_a_failed_message_organizes_it() {
    let r = rig();
    r.send("o cache do build quebrou de novo");
    let a = r.captured().message.id;
    r.started();
    r.answer(Reply::Err(StructurerError::Timeout));
    r.finished();
    r.worker.send(Job::Retry(a)).unwrap();
    assert_eq!(r.changed().state, MessageState::Waiting);
    assert_eq!(r.started(), a);
    r.answer(task("Limpar o cache do build"));
    assert_eq!(r.finished().state, MessageState::Structured);
}

#[test]
fn start_organizes_a_message_left_waiting() {
    let store = store();
    let clock = FixedClock::at(AT);
    let id = block_on(capture(&*store, &clock, "ficou na fila: migração", vec![])).unwrap();
    let r = rig_on(store);
    assert_eq!(r.started(), id);
    r.answer(task("Migração"));
    assert_eq!(r.finished().state, MessageState::Structured);
}

#[test]
fn stalled_messages_are_retried_at_start_and_on_request_at_most_five_times() {
    let store = store();
    let clock = FixedClock::at(AT);
    let stalled = block_on(capture(&*store, &clock, "sem resposta: ação", vec![])).unwrap();
    let unreadable = block_on(capture(&*store, &clock, "resposta ruim", vec![])).unwrap();
    let unavailable = MessageState::Unstructured(StructureFailure::ProviderUnavailable);
    block_on(store.set_message_state(stalled, unavailable, clock.now())).unwrap();
    let bad = MessageState::Unstructured(StructureFailure::InvalidResponse);
    block_on(store.set_message_state(unreadable, bad, clock.now())).unwrap();
    let r = rig_on(store);
    for round in 0..5 {
        if round > 0 {
            r.worker.send(Job::RetryStalled).unwrap();
        }
        assert_eq!(r.changed().message.id, stalled, "rodada {round}");
        assert_eq!(r.started(), stalled);
        // Demorou demais uma vez só: outra nota recebe resposta logo depois, então não é
        // queda (duas seguidas seriam).
        r.answer(Reply::Err(StructurerError::Timeout));
        assert_eq!(
            r.finished().state,
            MessageState::Unstructured(StructureFailure::Timeout)
        );
        r.send("o modelo respondeu esta");
        r.captured();
        r.started();
        r.answer(task("Responder"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }
    r.worker.send(Job::RetryStalled).unwrap();
    r.quiet(150);
    assert_eq!(
        r.calls.load(Ordering::SeqCst),
        10,
        "cinco tentativas da parada, nenhuma sexta (e as cinco que responderam)"
    );
    assert_eq!(
        r.state(unreadable),
        bad,
        "resposta ilegível não volta sozinha"
    );
}

#[test]
fn without_a_model_notes_are_stored_and_wait_queued() {
    let (tx, events) = channel();
    let backend = TestBackend::new(store(), FixedClock::at(AT), None);
    let (worker, events) = spawned(backend, tx, events);
    send(&worker, "sem modelo: ação");
    worker.send(Job::Reload).unwrap();
    let mut got = Vec::new();
    while let Ok(ev) = events.recv_timeout(Duration::from_millis(300)) {
        got.push(ev);
    }
    assert!(
        got.iter()
            .any(|e| matches!(e, Event::Captured(_, c) if c.state == MessageState::Waiting))
    );
    assert!(got.iter().any(|e| matches!(e, Event::Loaded(_))));
    assert!(got.iter().any(|e| matches!(e, Event::Model(None))));
    assert!(!got.iter().any(|e| matches!(e, Event::Started(_))));
}

#[test]
fn a_model_configured_with_the_window_open_is_found_on_the_tick_and_on_reload() {
    for job in [Job::RetryStalled, Job::Reload] {
        // Na fila de antes: nenhum trabalho acorda quem organiza além do pedido testado.
        let store = store();
        let clock = FixedClock::at(AT);
        block_on(capture(
            &*store,
            &clock,
            "na fila até haver modelo: ação",
            vec![],
        ))
        .unwrap();
        let (tx, events) = channel();
        let backend = TestBackend::new(store, clock, None);
        let slot = backend.model.clone();
        let (worker, events) = spawned(backend, tx, events);
        loop {
            match events.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Model(None)) => break,
                Ok(_) => {}
                Err(_) => panic!("sem Model(None)"),
            }
        }
        let (model, replies, _) = Scripted::new();
        *slot.lock().unwrap() = Some(model);
        let what = format!("{job:?}");
        worker.send(job).unwrap();
        let found = loop {
            match events.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Model(p)) => break p,
                Ok(_) => {}
                Err(_) => panic!("{what}: sem Model"),
            }
        };
        assert_eq!(found.as_deref(), Some("claude"), "{what}");
        let ev = next(&events);
        assert!(matches!(ev, Event::Started(_)), "{what}: {}", name(&ev));
        replies.send(task("Ação")).unwrap();
        assert!(matches!(next(&events), Event::Finished(..)), "{what}");
    }
}

#[test]
fn while_closing_reads_are_skipped_and_writes_are_carried_out() {
    let store = store();
    let backend = TestBackend::new(store.clone(), FixedClock::at(AT), None);
    let (wake, _woken) = channel();
    let (tx, events) = channel();
    let tx = std::sync::Mutex::new(tx);
    let report: super::Report = Arc::new(move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    });
    let closing = std::sync::atomic::AtomicBool::new(true);
    let backend = Arc::new(backend);
    let quick = super::quick::Quick {
        deps: &backend,
        report: &report,
        turn: &std::sync::Mutex::new(()),
        wake,
        closing: &closing,
        forget: &Arc::default(),
    };
    quick.run(1, Job::Reload);
    quick.run(2, Job::LoadSource(vec![]));
    quick.run(3, Job::CreateProject("água viva".into()));
    quick.run(
        4,
        Job::Send {
            text: "ao fechar: ação".into(),
            images: vec![],
        },
    );
    let got: Vec<&str> = events.try_iter().map(|e| name(&e)).collect();
    assert_eq!(
        got,
        ["Created", "Sidebar", "Done", "Captured", "Done"],
        "sem ler o chat nem a lista; o projeto e a nota, sim"
    );
    assert_eq!(block_on(store.messages_before(None, 10)).unwrap().len(), 1);
}

#[test]
fn only_jobs_the_person_asked_for_report_done() {
    let r = rig();
    r.send("nota da migração");
    let first = r.captured().message.id;
    while r.events.recv_timeout(Duration::from_millis(300)).is_ok() {}
    r.worker.send(Job::LoadSource(vec![])).unwrap();
    r.worker.send(Job::RetryStalled).unwrap();
    r.worker.send(Job::Thumbs(vec!["0".repeat(64)])).unwrap();
    r.worker.send(Job::Reload).unwrap();
    r.worker.send(Job::LoadOlder(first)).unwrap();
    let asked = r.worker.send(Job::CreatePerson("João".into())).unwrap();
    let mut done = Vec::new();
    let mut older = false;
    while let Ok(ev) = r.events.recv_timeout(Duration::from_millis(300)) {
        match ev {
            Event::Done(seq) => done.push(seq),
            Event::Older(_) => older = true,
            _ => {}
        }
    }
    assert!(older, "as mais antigas foram lidas, sem erro");
    assert_eq!(
        done,
        [asked],
        "a lista de # e @, o pedido de 60 s, as miniaturas e recarregar não contam"
    );
}

#[test]
fn the_model_found_is_reported_by_its_own_event() {
    let r = rig();
    loop {
        match r.events.recv_timeout(Duration::from_secs(5)) {
            Ok(Event::Model(p)) => {
                assert_eq!(p.as_deref(), Some("claude"));
                break;
            }
            Ok(_) => {}
            Err(_) => panic!("sem Model"),
        }
    }
}

/// Um trabalhador cuja procura do modelo (um `--version` demorado) espera o sinal `release`.
fn slow_detection() -> (
    Worker,
    Receiver<Event>,
    Sender<()>,
    Sender<Reply>,
    Arc<MemStore>,
) {
    let (model, replies, _) = Scripted::new();
    let (release, gate) = channel();
    let store = store();
    let mut backend = TestBackend::new(store.clone(), FixedClock::at(AT), Some(model));
    backend.gate = Some(std::sync::Mutex::new(gate));
    let (tx, events) = channel();
    let (worker, events) = spawned(backend, tx, events);
    (worker, events, release, replies, store)
}

#[test]
fn loading_and_storing_do_not_wait_for_the_model_to_be_found() {
    let (worker, events, release, replies, _store) = slow_detection();
    worker.send(Job::Reload).unwrap();
    assert!(matches!(next(&events), Event::Loaded(_)), "o chat primeiro");
    send(&worker, "guardada antes de achar o modelo: ação");
    let a = match next(&events) {
        Event::Captured(_, c) => c.message.id,
        ev => panic!("esperava Captured, veio {}", name(&ev)),
    };
    release.send(()).unwrap();
    assert!(matches!(next(&events), Event::Started(id) if id == a));
    replies.send(task("Ação")).unwrap();
    assert!(matches!(next(&events), Event::Finished(..)));
}

#[test]
fn closing_writes_the_queued_notes_in_order() {
    let (worker, _events, release, _replies, store) = slow_detection();
    for text in ["primeira: ação", "segunda: migração", "terceira: água viva"] {
        send(&worker, text);
    }
    worker.close();
    let stored: Vec<String> = block_on(store.messages_before(None, 10))
        .unwrap()
        .into_iter()
        .map(|m| m.text)
        .collect();
    assert_eq!(
        stored,
        ["primeira: ação", "segunda: migração", "terceira: água viva"]
    );
    drop(release);
}

#[test]
fn answer_dismiss_undo_redo_and_purge_change_the_card() {
    let r = rig();
    r.send("no #api vamos trocar a auth");
    let a = r.captured().message.id;
    r.started();
    r.answer(Reply::Ok(reply(
        &[item("decision", "Auth via device flow", &[])],
        &[],
        Some(("Vale para notas também?", &["Sim", "Não"])),
    )));
    let asked = r.finished();
    assert_eq!(asked.state, MessageState::AwaitingAnswer);
    let q = asked.question.unwrap().id;
    r.worker
        .send(Job::Answer(q, "muda só em api".into()))
        .unwrap();
    assert_eq!(r.changed().state, MessageState::Waiting);
    r.started();
    r.answer(task("Auth via device flow em api"));
    assert_eq!(r.finished().state, MessageState::Structured);

    r.worker.send(Job::Undo(a)).unwrap();
    assert!(r.changed().undone);
    r.worker.send(Job::Redo(a)).unwrap();
    assert!(!r.changed().undone);
    r.worker.send(Job::Undo(a)).unwrap();
    r.changed();
    r.worker.send(Job::Undo(a)).unwrap();
    assert!(matches!(
        r.next(),
        Event::Failed(Some(_), JobError::Undo(_))
    ));

    r.send("outra pergunta");
    let b = r.captured().message.id;
    r.started();
    r.answer(Reply::Ok(reply(
        &[],
        &[],
        Some(("Em que projeto?", &["notas", "api"])),
    )));
    let q = r.finished().question.unwrap().id;
    r.worker.send(Job::Dismiss(q)).unwrap();
    assert_eq!(r.changed().state, MessageState::Structured);

    r.worker.send(Job::Purge(b)).unwrap();
    assert!(matches!(r.next(), Event::Removed(id) if id == b));
    assert!(block_on(r.store.message(b)).is_err());
}

#[test]
fn undo_redo_and_purge_also_redraw_the_card_whose_decision_comes_back() {
    use ibid_core::state::Standing;
    let notes = crate::sample::Notes::new();
    notes.project("notas");
    let old = notes.note(
        "banco vai ser postgres #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: Postgres", &["notas"])],
            &[],
            None,
        ))),
    );
    let new = notes.note(
        "mudamos pra sqlite #notas",
        Some(Ok(reply(
            &[item("decision", "Banco: SQLite", &["notas"])],
            &[("supersedes", 0, "k1")],
            None,
        ))),
    );
    let r = rig_on(notes.shared());
    let standing = |c: Card| (c.message.id, c.lines[0].standing);
    r.worker.send(Job::Undo(new)).unwrap();
    assert!(r.changed().undone);
    assert_eq!(standing(r.changed()), (old, Standing::Current));
    r.worker.send(Job::Redo(new)).unwrap();
    r.changed();
    assert!(matches!(standing(r.changed()), (id, Standing::SupersededBy(_)) if id == old));

    r.worker.send(Job::Preview(new)).unwrap();
    match r.next() {
        Event::Preview(id, p) => {
            assert_eq!(id, new);
            assert_eq!((p.items, p.images), (1, 0));
            assert_eq!(p.comes_back[0].text, "Banco: Postgres");
        }
        ev => panic!("esperava Preview, veio {}", name(&ev)),
    }
    r.worker.send(Job::Purge(new)).unwrap();
    assert!(matches!(r.next(), Event::Removed(id) if id == new));
    assert_eq!(standing(r.changed()), (old, Standing::Current));
}

#[test]
fn purging_a_note_while_it_is_organized_is_not_an_error_and_the_queue_moves_on() {
    let r = rig();
    r.send("vai ser apagada enquanto organiza");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.send("a seguinte: migração");
    let b = r.captured().message.id;
    r.worker.send(Job::Purge(a)).unwrap();
    assert!(matches!(r.next(), Event::Removed(id) if id == a));
    r.answer(task("Apagada"));
    assert_eq!(r.started(), b, "sem Failed, a fila segue");
    r.answer(task("Migração"));
    let done = r.finished();
    assert_eq!(done.message.id, b);
    assert_eq!(done.state, MessageState::Structured);
    r.quiet(100);
}

#[test]
fn create_project_and_person_report_created_or_why_not() {
    let r = rig();
    r.worker
        .send(Job::CreateProject("água viva".into()))
        .unwrap();
    assert!(matches!(r.next(), Event::Created(Offer::CreateProject(n)) if n == "água viva"));
    let taken = r
        .worker
        .send(Job::CreateProject("Água Viva".into()))
        .unwrap();
    assert!(matches!(
        r.next(),
        Event::Failed(Some(seq), JobError::Project(NameError::Taken)) if seq == taken
    ));
    r.worker.send(Job::CreatePerson("João".into())).unwrap();
    assert!(matches!(r.next(), Event::Created(Offer::CreatePerson(n)) if n == "João"));
    r.worker.send(Job::CreatePerson(" ".into())).unwrap();
    assert!(matches!(
        r.next(),
        Event::Failed(Some(_), JobError::Person(NameError::Empty))
    ));
}

#[test]
fn load_older_brings_the_previous_page() {
    let store = store();
    let clock = FixedClock::at(AT);
    let ids: Vec<_> = (0..60)
        .map(|i| {
            clock.advance(1);
            block_on(capture(&*store, &clock, &format!("nota {i}: ação"), vec![])).unwrap()
        })
        .collect();
    // Organizadas antes: o trabalhador não tem nada a organizar ao começar.
    for id in &ids {
        block_on(store.set_message_state(*id, MessageState::Structured, clock.now())).unwrap();
    }
    let r = rig_on(store);
    r.worker.send(Job::LoadOlder(ids[10])).unwrap();
    match r.next() {
        Event::Older(cards) => {
            let got: Vec<_> = cards.iter().map(|c| c.message.id).collect();
            assert_eq!(got, ids[..10]);
        }
        ev => panic!("esperava Older, veio {}", name(&ev)),
    }
}

/// A página de um projeto é lida na thread de guardar, na hora, mesmo com o modelo parado no
/// meio de uma nota; um projeto que não existe (e "Notas sem projeto" que ainda não existe)
/// chega sem página.
#[test]
fn a_project_page_is_read_on_the_quick_lane_while_the_model_is_busy() {
    let r = rig();
    r.send("primeira: ação");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a, "o modelo está com a primeira");
    let id = block_on(ibid_core::usecases::create_project(
        &*r.store,
        &*r.clock,
        "água viva",
    ))
    .unwrap();
    let seq = r.worker.send(Job::Project(id)).unwrap();
    match r.next() {
        Event::Project(s, Some(page)) => {
            assert_eq!(s, seq);
            assert_eq!(page.project.name, "água viva");
            assert!(!page.inbox);
        }
        ev => panic!("esperava a página, veio {}", name(&ev)),
    }
    let unknown = ibid_core::ids::EntityId::new(r.clock.now());
    let seq = r.worker.send(Job::Project(unknown)).unwrap();
    assert!(matches!(r.next(), Event::Project(s, None) if s == seq));
    let seq = r.worker.send(Job::Inbox).unwrap();
    assert!(matches!(r.next(), Event::Project(s, None) if s == seq));
    assert!(
        r.calls.load(Ordering::SeqCst) <= 1,
        "o modelo ainda na primeira"
    );
    r.answer(task("Ação"));
    assert_eq!(r.finished().message.id, a);
}
