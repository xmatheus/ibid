//! O trabalhador: a nota é guardada na hora e organizada em segundo plano, fora da thread da
//! janela. Duas threads: uma faz, na ordem em que chegam, os trabalhos curtos (guardar, criar,
//! ler); a outra só organiza, uma mensagem por vez, e é a única que chama o modelo. Assim uma
//! nota enviada enquanto o modelo pensa é guardada na hora, e as organizações saem em ordem.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ibid_core::card::Card;
use ibid_core::ids::{MessageId, QuestionId};
use ibid_core::mentions::{MentionSource, Offer};
use ibid_core::model::{MessageState, StructureFailure};
use ibid_core::ports::{Clock, Repos, Store, StoreError, Structurer};
use ibid_core::usecases::{
    NameError, SidebarRow, StructureOutcome, UndoError, answer, capture, card_of, create_person,
    create_project, dismiss, mention_source, purge, redo_message, retry, sidebar, structure_next,
    undo_message,
};
use pollster::block_on;

use crate::load::{PAGE, load_chat, load_older};
use crate::state::Chat;

/// O que a janela pede. Respostas, desfazer, apagar e ler o GitHub ganham botões nas etapas 8 e 9.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// Guarda a nota; `images` são pares (mime, bytes), vazios até a etapa 7.
    Send {
        text: String,
        images: Vec<(String, Vec<u8>)>,
    },
    /// "Tentar de novo": volta a mensagem para a fila e organiza.
    Retry(MessageId),
    Answer(QuestionId, String),
    Dismiss(QuestionId),
    Undo(MessageId),
    Redo(MessageId),
    Purge(MessageId),
    CreateProject(String),
    CreatePerson(String),
    /// As mensagens anteriores a esta.
    LoadOlder(MessageId),
    /// O que a lista de `#` e `@` oferece, com os projetos já marcados no campo.
    LoadSource(Vec<String>),
    /// Tenta de novo as que ficaram sem resposta do modelo (indisponível ou demorou demais), no
    /// máximo `MAX_RETRIES` vezes cada uma por sessão. Roda ao começar; a janela pede a cada 60 s.
    RetryStalled,
    /// O chat inteiro: mensagens, barra lateral, lista de `#` e `@` e quem organiza.
    Reload,
}

/// O que o trabalhador conta à janela.
pub enum Event {
    Loaded(Box<Chat>),
    /// A nota foi guardada; vem antes de qualquer chamada ao modelo.
    Captured(Card),
    /// O modelo começou a organizar esta mensagem.
    Started(MessageId),
    /// Terminou (organizada ou não), e quanto o modelo levou.
    Finished(Card, Duration),
    /// A mensagem mudou por outro motivo (tentar de novo, resposta, desfazer).
    Changed(Card),
    Removed(MessageId),
    Older(Vec<Card>),
    /// As abertas de "Notas sem projeto" e os projetos.
    Sidebar(usize, Vec<SidebarRow>),
    Source(MentionSource),
    /// O projeto ou a pessoa de "Criar" existe agora.
    Created(Offer),
    Failed(JobError),
}

/// Por que um trabalho não deu. O texto para a pessoa fica em `i18n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobError {
    /// A nota não foi guardada: o texto continua no campo.
    Note,
    /// Guardada, mas a leitura dela falhou.
    NotShown,
    Project(NameError),
    Person(NameError),
    /// As mensagens anteriores não vieram.
    Older,
    Undo(UndoError),
    Store(StoreError),
    /// Um erro do próprio ibid no meio do trabalho; o trabalhador segue.
    Panicked,
}

/// Quantas vezes por sessão uma mensagem sem resposta do modelo é tentada de novo sozinha.
pub const MAX_RETRIES: u32 = 5;
/// Quantas mensagens recentes `RetryStalled` olha.
// shortcut: a Store não sabe listar por estado; olha só as últimas 200. Com uma consulta por
// estado na porta, olharia todas.
const RETRY_SCAN: usize = 200;

/// O que os trabalhos usam: `SqliteStore` e o modelo configurado no app, `MemStore` e um modelo
/// de mentira nos testes.
pub trait Backend: Send + Sync + 'static {
    type Store: Store + Repos;
    type Model: Structurer;
    type Clock: Clock;
    fn store(&self) -> &Self::Store;
    fn clock(&self) -> &Self::Clock;
    /// O modelo configurado e encontrado. `None`: as notas ficam guardadas, "Na fila".
    fn model(&self) -> Option<&Self::Model>;
}

type Report = Arc<dyn Fn(Event) + Send + Sync>;

/// Um trabalho curto inteiro, ou a escolha da próxima a organizar: a janela sempre ouve
/// `Captured` ou `Changed` de uma mensagem antes do `Started` dela.
type Turn = Arc<Mutex<()>>;

fn take(turn: &Mutex<()>) -> std::sync::MutexGuard<'_, ()> {
    turn.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Worker {
    jobs: Sender<Job>,
}

impl Worker {
    /// Começa as duas threads. Ao começar, organiza o que ficou na fila de uma execução anterior
    /// e tenta de novo, uma vez, as que ficaram sem resposta do modelo.
    pub fn spawn<D: Backend>(deps: D, report: impl Fn(Event) + Send + Sync + 'static) -> Worker {
        let deps = Arc::new(deps);
        let report: Report = Arc::new(report);
        let (wake, woken) = channel::<()>();
        let (jobs, inbox) = channel::<Job>();
        let turn: Turn = Arc::default();
        {
            let (deps, report, turn) = (deps.clone(), report.clone(), turn.clone());
            std::thread::Builder::new()
                .name("ibid-organizar".into())
                .spawn(move || organizer(&*deps, &report, &turn, woken))
                .expect("thread de organizar");
        }
        std::thread::Builder::new()
            .name("ibid-guardar".into())
            .spawn(move || {
                let mut quick = Quick {
                    deps: &*deps,
                    report: &report,
                    turn: &turn,
                    wake,
                    tries: HashMap::new(),
                };
                quick.run(Job::RetryStalled);
                // A fila de antes, mesmo sem nada para tentar de novo.
                let _ = quick.wake.send(());
                for job in inbox {
                    quick.run(job);
                }
            })
            .expect("thread de guardar");
        Worker { jobs }
    }

    pub fn send(&self, job: Job) {
        // Sem a thread (o app está fechando), não há a quem contar.
        let _ = self.jobs.send(job);
    }
}

/// A thread dos trabalhos curtos.
struct Quick<'a, D: Backend> {
    deps: &'a D,
    report: &'a Report,
    turn: &'a Mutex<()>,
    /// Acorda a thread de organizar.
    wake: Sender<()>,
    /// Quantas vezes `RetryStalled` tentou cada mensagem nesta sessão.
    tries: HashMap<MessageId, u32>,
}

impl<D: Backend> Quick<'_, D> {
    fn run(&mut self, job: Job) {
        let report = self.report.clone();
        let turn = self.turn;
        let _turn = take(turn);
        let done = catch_unwind(AssertUnwindSafe(|| self.serve(job)));
        match done {
            Ok(Ok(())) => {}
            Ok(Err(e)) => report(Event::Failed(e)),
            Err(_) => report(Event::Failed(JobError::Panicked)),
        }
    }

    fn serve(&mut self, job: Job) -> Result<(), JobError> {
        let (store, clock) = (self.deps.store(), self.deps.clock());
        let report = self.report;
        let card = |id| -> Result<Card, JobError> {
            block_on(card_of(store, id))
                .map_err(JobError::Store)?
                .ok_or(JobError::Store(StoreError::NotFound))
        };
        let sidebar_now = || -> Result<(), JobError> {
            let (inbox, rows) = block_on(sidebar(store)).map_err(JobError::Store)?;
            report(Event::Sidebar(inbox, rows));
            Ok(())
        };
        match job {
            Job::Send { text, images } => {
                let id =
                    block_on(capture(store, clock, &text, images)).map_err(|_| JobError::Note)?;
                let shown = card(id).map_err(|_| JobError::NotShown);
                if let Ok(c) = &shown {
                    report(Event::Captured(c.clone()));
                }
                self.organize();
                shown.map(drop)
            }
            Job::Retry(id) => {
                block_on(retry(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Changed(card(id)?));
                self.organize();
                Ok(())
            }
            Job::Answer(q, text) => {
                let message = block_on(store.question(q))
                    .map_err(JobError::Store)?
                    .message;
                block_on(answer(store, clock, q, &text)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                self.organize();
                Ok(())
            }
            Job::Dismiss(q) => {
                let message = block_on(store.question(q))
                    .map_err(JobError::Store)?
                    .message;
                block_on(dismiss(store, clock, q)).map_err(JobError::Store)?;
                report(Event::Changed(card(message)?));
                sidebar_now()
            }
            Job::Undo(id) => {
                block_on(undo_message(store, clock, id)).map_err(JobError::Undo)?;
                report(Event::Changed(card(id)?));
                sidebar_now()
            }
            Job::Redo(id) => {
                block_on(redo_message(store, clock, id)).map_err(JobError::Undo)?;
                report(Event::Changed(card(id)?));
                sidebar_now()
            }
            Job::Purge(id) => {
                block_on(purge(store, clock, id)).map_err(JobError::Store)?;
                report(Event::Removed(id));
                sidebar_now()
            }
            Job::CreateProject(name) => {
                block_on(create_project(store, clock, &name)).map_err(JobError::Project)?;
                report(Event::Created(Offer::CreateProject(name)));
                sidebar_now()
            }
            Job::CreatePerson(name) => {
                block_on(create_person(store, clock, &name)).map_err(JobError::Person)?;
                report(Event::Created(Offer::CreatePerson(name)));
                Ok(())
            }
            Job::LoadOlder(before) => {
                let older = load_older(store, before, PAGE).map_err(|_| JobError::Older)?;
                report(Event::Older(older));
                Ok(())
            }
            Job::LoadSource(tagged) => {
                // Sem resposta, a lista fica com o que já tinha.
                if let Ok(src) = block_on(mention_source(store, &tagged)) {
                    report(Event::Source(src));
                }
                Ok(())
            }
            Job::RetryStalled => self.retry_stalled(),
            Job::Reload => {
                let mut chat = load_chat(store, clock, PAGE).map_err(JobError::Store)?;
                chat.source = block_on(mention_source(store, &[])).unwrap_or_default();
                let model = self.deps.model();
                chat.provider = model.map(|m| m.identity().0);
                chat.queued = model.is_none();
                report(Event::Loaded(Box::new(chat)));
                Ok(())
            }
        }
    }

    /// As recentes que ficaram sem resposta do modelo voltam para a fila, até `MAX_RETRIES` vezes.
    fn retry_stalled(&mut self) -> Result<(), JobError> {
        if self.deps.model().is_none() {
            return Ok(());
        }
        let (store, clock) = (self.deps.store(), self.deps.clock());
        let recent = block_on(store.messages_before(None, RETRY_SCAN)).map_err(JobError::Store)?;
        let mut any = false;
        for m in recent {
            let stalled = matches!(
                block_on(store.message_state(m.id)).map_err(JobError::Store)?,
                MessageState::Unstructured(
                    StructureFailure::ProviderUnavailable | StructureFailure::Timeout
                )
            );
            let tries = self.tries.entry(m.id).or_default();
            if !stalled || *tries >= MAX_RETRIES {
                continue;
            }
            *tries += 1;
            block_on(retry(store, clock, m.id)).map_err(JobError::Store)?;
            if let Some(card) = block_on(card_of(store, m.id)).map_err(JobError::Store)? {
                (self.report)(Event::Changed(card));
            }
            any = true;
        }
        if any {
            self.organize();
        }
        Ok(())
    }

    fn organize(&self) {
        let _ = self.wake.send(());
    }
}

/// A thread de organizar: a cada aviso, organiza até não haver mais nada esperando.
fn organizer<D: Backend>(deps: &D, report: &Report, turn: &Mutex<()>, woken: Receiver<()>) {
    while woken.recv().is_ok() {
        // Vários avisos juntos valem um.
        while woken.try_recv().is_ok() {}
        let Some(model) = deps.model() else {
            continue;
        };
        loop {
            let step = catch_unwind(AssertUnwindSafe(|| organize_one(deps, model, report, turn)));
            match step {
                Ok(Ok(true)) => {}
                Ok(Ok(false)) => break,
                Ok(Err(e)) => {
                    report(Event::Failed(JobError::Store(e)));
                    break;
                }
                Err(_) => {
                    report(Event::Failed(JobError::Panicked));
                    break;
                }
            }
        }
    }
}

/// Organiza a mais antiga na fila; `false` se não havia nenhuma.
fn organize_one<D: Backend>(
    deps: &D,
    model: &D::Model,
    report: &Report,
    turn: &Mutex<()>,
) -> Result<bool, StoreError> {
    let (store, clock) = (deps.store(), deps.clock());
    let next = {
        let _turn = take(turn);
        let next = block_on(store.oldest_waiting())?;
        if let Some(m) = &next {
            report(Event::Started(m.id));
        }
        next
    };
    let Some(next) = next else {
        return Ok(false);
    };
    let began = Instant::now();
    let outcome = block_on(structure_next(store, model, clock))?;
    let took = began.elapsed();
    let id = match outcome {
        StructureOutcome::Stored { message, .. } | StructureOutcome::Failed { message, .. } => {
            message
        }
        StructureOutcome::Nothing => next.id,
    };
    if let Some(card) = block_on(card_of(store, id))? {
        report(Event::Finished(card, took));
    }
    let (inbox, rows) = block_on(sidebar(store))?;
    report(Event::Sidebar(inbox, rows));
    Ok(true)
}

#[cfg(test)]
mod tests {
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

    use super::{Event, Job, JobError, MAX_RETRIES, Worker};
    use crate::sample::{item, reply};
    use crate::testing::{Reply, Scripted, TestBackend};

    const AT: &str = "2026-12-18T14:02:00Z";

    struct Rig {
        worker: Worker,
        events: Receiver<Event>,
        model: Sender<Reply>,
        calls: Arc<std::sync::atomic::AtomicUsize>,
        store: Arc<MemStore>,
    }

    /// Um trabalhador sobre `store` com o modelo de mentira, contando o que acontece num canal.
    fn rig_on(store: Arc<MemStore>) -> Rig {
        let (model, replies, calls) = Scripted::new();
        let (tx, events) = channel();
        let backend = TestBackend {
            store: store.clone(),
            clock: FixedClock::at(AT),
            model: Some(model),
        };
        let tx = std::sync::Mutex::new(tx);
        let worker = Worker::spawn(backend, move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        });
        Rig {
            worker,
            events,
            model: replies,
            calls,
            store,
        }
    }

    fn store() -> Arc<MemStore> {
        Arc::new(MemStore::new(DeviceId::new(FixedClock::at(AT).now())))
    }

    fn rig() -> Rig {
        rig_on(store())
    }

    impl Rig {
        fn send(&self, text: &str) {
            self.worker.send(Job::Send {
                text: text.into(),
                images: vec![],
            });
        }

        /// O próximo evento que não seja da barra lateral nem da lista de `#` e `@`.
        fn next(&self) -> Event {
            loop {
                match self.events.recv_timeout(Duration::from_secs(5)) {
                    Ok(Event::Sidebar(..) | Event::Source(_)) => {}
                    Ok(ev) => return ev,
                    Err(_) => panic!("nenhum evento em 5 s"),
                }
            }
        }

        /// Nada além da barra lateral nesse tempo.
        fn quiet(&self, ms: u64) {
            let until = std::time::Instant::now() + Duration::from_millis(ms);
            while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
                match self.events.recv_timeout(left) {
                    Ok(Event::Sidebar(..) | Event::Source(_)) => {}
                    Ok(ev) => panic!("evento inesperado: {}", name(&ev)),
                    Err(_) => return,
                }
            }
        }

        fn captured(&self) -> Card {
            match self.next() {
                Event::Captured(c) => c,
                ev => panic!("esperava Captured, veio {}", name(&ev)),
            }
        }

        fn started(&self) -> MessageId {
            match self.next() {
                Event::Started(id) => id,
                ev => panic!("esperava Started, veio {}", name(&ev)),
            }
        }

        fn finished(&self) -> Card {
            match self.next() {
                Event::Finished(c, _) => c,
                ev => panic!("esperava Finished, veio {}", name(&ev)),
            }
        }

        fn changed(&self) -> Card {
            match self.next() {
                Event::Changed(c) => c,
                ev => panic!("esperava Changed, veio {}", name(&ev)),
            }
        }

        fn answer(&self, r: Reply) {
            self.model.send(r).unwrap();
        }

        fn state(&self, id: MessageId) -> MessageState {
            block_on(self.store.message_state(id)).unwrap()
        }
    }

    fn name(ev: &Event) -> &'static str {
        match ev {
            Event::Loaded(_) => "Loaded",
            Event::Captured(_) => "Captured",
            Event::Started(_) => "Started",
            Event::Finished(..) => "Finished",
            Event::Changed(_) => "Changed",
            Event::Removed(_) => "Removed",
            Event::Older(_) => "Older",
            Event::Sidebar(..) => "Sidebar",
            Event::Source(_) => "Source",
            Event::Created(_) => "Created",
            Event::Failed(_) => "Failed",
        }
    }

    fn task(text: &str) -> Reply {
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

    #[test]
    fn a_model_error_finishes_unorganized_and_the_next_job_runs() {
        let r = rig();
        r.send("deploy na Fly falhou");
        let a = r.captured().message.id;
        r.started();
        r.answer(Reply::Err(StructurerError::Unavailable));
        let done = r.finished();
        assert_eq!(done.message.id, a);
        assert_eq!(
            done.state,
            MessageState::Unstructured(StructureFailure::ProviderUnavailable)
        );
        r.send("ação seguinte");
        let b = r.captured().message.id;
        assert_eq!(r.started(), b);
        r.answer(task("Ação seguinte"));
        assert_eq!(r.finished().state, MessageState::Structured);
    }

    #[test]
    fn a_job_that_panics_reports_failed_and_the_next_one_runs() {
        let r = rig();
        r.send("nota que quebra o modelo");
        let a = r.captured().message.id;
        r.started();
        r.answer(Reply::Panic);
        assert!(matches!(r.next(), Event::Failed(JobError::Panicked)));
        r.send("nota depois do pânico");
        // A que ficou na fila é organizada de novo, antes; a nova é guardada na hora.
        let mut b = None;
        let mut again = false;
        while b.is_none() || !again {
            match r.next() {
                Event::Captured(c) => b = Some(c.message.id),
                Event::Started(id) => again = id == a,
                ev => panic!("evento inesperado: {}", name(&ev)),
            }
        }
        let b = b.unwrap();
        r.answer(task("Primeira"));
        assert_eq!(r.finished().message.id, a);
        assert_eq!(r.started(), b);
        r.answer(task("Segunda"));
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
        r.worker.send(Job::Retry(a));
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
        for round in 0..MAX_RETRIES {
            if round > 0 {
                r.worker.send(Job::RetryStalled);
            }
            assert_eq!(r.changed().message.id, stalled, "rodada {round}");
            assert_eq!(r.started(), stalled);
            r.answer(Reply::Err(StructurerError::Unavailable));
            assert_eq!(r.finished().state, unavailable);
        }
        r.worker.send(Job::RetryStalled);
        r.quiet(150);
        assert_eq!(r.calls.load(Ordering::SeqCst), MAX_RETRIES as usize);
        assert_eq!(
            r.state(unreadable),
            bad,
            "resposta ilegível não volta sozinha"
        );
    }

    #[test]
    fn without_a_model_notes_are_stored_and_wait_queued() {
        let (tx, events) = channel();
        let tx = std::sync::Mutex::new(tx);
        let worker = Worker::spawn(
            TestBackend::<MemStore> {
                store: store(),
                clock: FixedClock::at(AT),
                model: None,
            },
            move |ev| {
                let _ = tx.lock().unwrap().send(ev);
            },
        );
        worker.send(Job::Send {
            text: "sem modelo: ação".into(),
            images: vec![],
        });
        worker.send(Job::Reload);
        let mut got = Vec::new();
        while let Ok(ev) = events.recv_timeout(Duration::from_millis(300)) {
            got.push(ev);
        }
        assert!(matches!(&got[0], Event::Captured(c) if c.state == MessageState::Waiting));
        let Some(Event::Loaded(chat)) = got.iter().find(|e| matches!(e, Event::Loaded(_))) else {
            panic!("sem Loaded");
        };
        assert!(chat.queued);
        assert_eq!(chat.provider, None);
        assert!(!got.iter().any(|e| matches!(e, Event::Started(_))));
    }

    #[test]
    fn reload_names_the_provider() {
        let r = rig();
        r.worker.send(Job::Reload);
        match r.next() {
            Event::Loaded(chat) => {
                assert_eq!(chat.provider.as_deref(), Some("claude"));
                assert!(!chat.queued);
            }
            ev => panic!("esperava Loaded, veio {}", name(&ev)),
        }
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
        r.worker.send(Job::Answer(q, "muda só em api".into()));
        assert_eq!(r.changed().state, MessageState::Waiting);
        r.started();
        r.answer(task("Auth via device flow em api"));
        assert_eq!(r.finished().state, MessageState::Structured);

        r.worker.send(Job::Undo(a));
        assert!(r.changed().undone);
        r.worker.send(Job::Redo(a));
        assert!(!r.changed().undone);
        r.worker.send(Job::Undo(a));
        r.changed();
        r.worker.send(Job::Undo(a));
        assert!(matches!(r.next(), Event::Failed(JobError::Undo(_))));

        r.send("outra pergunta");
        let b = r.captured().message.id;
        r.started();
        r.answer(Reply::Ok(reply(
            &[],
            &[],
            Some(("Em que projeto?", &["notas", "api"])),
        )));
        let q = r.finished().question.unwrap().id;
        r.worker.send(Job::Dismiss(q));
        assert_eq!(r.changed().state, MessageState::Structured);

        r.worker.send(Job::Purge(b));
        assert!(matches!(r.next(), Event::Removed(id) if id == b));
        assert!(block_on(r.store.message(b)).is_err());
    }

    #[test]
    fn create_project_and_person_report_created_or_why_not() {
        let r = rig();
        r.worker.send(Job::CreateProject("água viva".into()));
        assert!(matches!(r.next(), Event::Created(Offer::CreateProject(n)) if n == "água viva"));
        r.worker.send(Job::CreateProject("Água Viva".into()));
        assert!(matches!(
            r.next(),
            Event::Failed(JobError::Project(NameError::Taken))
        ));
        r.worker.send(Job::CreatePerson("João".into()));
        assert!(matches!(r.next(), Event::Created(Offer::CreatePerson(n)) if n == "João"));
        r.worker.send(Job::CreatePerson(" ".into()));
        assert!(matches!(
            r.next(),
            Event::Failed(JobError::Person(NameError::Empty))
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
        r.worker.send(Job::LoadOlder(ids[10]));
        match r.next() {
            Event::Older(cards) => {
                let got: Vec<_> = cards.iter().map(|c| c.message.id).collect();
                assert_eq!(got, ids[..10]);
            }
            ev => panic!("esperava Older, veio {}", name(&ev)),
        }
    }
}
