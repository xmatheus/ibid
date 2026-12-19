//! «Cancelar» uma organização e o fechar da janela: exatamente um resultado por nota, e nenhum
//! programa do modelo fica para trás.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ibid_core::ids::MessageId;
use ibid_core::model::{MessageState, StructureFailure};
use ibid_core::ports::Store;
use pollster::block_on;

use super::Job;
use super::tests::{Rig, rig, rig_on, rig_with, store, task};

const CANCELLED: MessageState = MessageState::Unstructured(StructureFailure::Cancelled);

impl Rig {
    fn state_of(&self, id: MessageId) -> MessageState {
        block_on(self.store.message_state(id)).unwrap()
    }

    fn claims(&self, id: MessageId) -> usize {
        block_on(self.store.claims_of_message(id)).unwrap().len()
    }
}

#[test]
fn cancel_during_the_call_writes_nothing_and_marks_cancelled() {
    let r = rig();
    r.send("o cache do build quebrou de novo, terceira vez na semana");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.worker.cancel(a);
    let done = r.finished();
    assert_eq!(done.message.id, a);
    assert_eq!(done.state, CANCELLED);
    assert!(done.lines.is_empty());
    assert_eq!(r.claims(a), 0);
    assert_eq!(r.calls.load(Ordering::SeqCst), 1);
    // O pedido pela fila de trabalhos faz o mesmo, sem esperar atrás de outros.
    r.send("migração do banco");
    let b = r.captured().message.id;
    assert_eq!(r.started(), b);
    r.worker.send(Job::Cancel(b)).unwrap();
    assert_eq!(r.finished().state, CANCELLED);
}

#[test]
fn a_response_that_lands_before_the_cancel_wins() {
    let r = rig();
    r.send("ação: rever o deploy");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.answer(task("Rever o deploy"));
    let done = r.finished();
    assert_eq!(done.state, MessageState::Structured);
    // Tarde demais: a resposta já foi guardada.
    r.worker.cancel(a);
    // Um «Cancelar» que chegou entre a resposta e o fim da chamada deixa a bandeira de pé: a
    // próxima chamada começa com ela baixada.
    r.worker.running.model.cancel();
    r.send("migração do banco");
    let b = r.captured().message.id;
    assert_eq!(r.started(), b);
    // O modelo já está esperando: com a bandeira de pé, ele seria cortado aqui.
    r.quiet(60);
    r.answer(task("Migração"));
    let next = r.finished();
    assert_eq!(next.message.id, b);
    assert_eq!(next.state, MessageState::Structured);
    assert_eq!(r.state_of(a), MessageState::Structured);
    assert_eq!(r.claims(a), 1);
    assert_eq!(r.calls.load(Ordering::SeqCst), 2, "nenhuma segunda chamada");
}

/// A resposta e o «Cancelar» chegam juntos, nas duas ordens: sempre um resultado só, nunca uma
/// nota presa em "Organizando" nem uma segunda chamada.
#[test]
fn a_response_and_a_cancel_at_the_same_moment_give_exactly_one_outcome() {
    let r = rig();
    for round in 0..20u64 {
        r.send(&format!("nota {round}: água viva"));
        let id = r.captured().message.id;
        assert_eq!(r.started(), id);
        let cut = |r: &Rig| r.worker.cancel(id);
        if round % 2 == 0 {
            r.answer(task("Água viva"));
            cut(&r);
        } else {
            cut(&r);
            r.answer(task("Água viva"));
        }
        let done = r.finished();
        assert_eq!(done.message.id, id);
        match done.state {
            MessageState::Structured => assert_eq!(r.claims(id), 1, "rodada {round}"),
            CANCELLED => {
                assert_eq!(r.claims(id), 0, "rodada {round}");
                // A resposta que ficou no canal do modelo de mentira vai para uma nota à parte.
                r.send("leva a resposta que sobrou");
                let extra = r.captured().message.id;
                assert_eq!(r.started(), extra);
                r.finished();
            }
            s => panic!("rodada {round}: {s:?}"),
        }
        assert_eq!(r.state_of(id), done.state);
    }
}

#[test]
fn cancel_for_a_note_in_line_does_nothing() {
    let r = rig();
    r.send("primeira: ação");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.send("segunda: migração");
    let b = r.captured().message.id;
    r.worker.cancel(b);
    r.quiet(100);
    r.answer(task("Ação"));
    assert_eq!(r.finished().state, MessageState::Structured);
    assert_eq!(r.started(), b);
    r.answer(task("Migração"));
    let done = r.finished();
    assert_eq!(done.message.id, b);
    assert_eq!(done.state, MessageState::Structured);
}

#[test]
fn a_cancelled_note_is_not_retried_by_the_timer_or_at_the_next_start() {
    let store = store();
    let r = rig_on(store.clone());
    r.send("o cache do build quebrou");
    let a = r.captured().message.id;
    r.started();
    r.worker.cancel(a);
    assert_eq!(r.finished().state, CANCELLED);
    r.clock.advance(crate::events::RETRY_EVERY as i64 + 1);
    r.worker.send(Job::RetryStalled).unwrap();
    r.worker.send(Job::RetryNow).unwrap();
    r.quiet(150);
    assert_eq!(r.calls.load(Ordering::SeqCst), 1);
    r.worker.close();
    // A próxima abertura também não organiza sozinha.
    let again = rig_on(store);
    again.quiet(150);
    assert_eq!(again.calls.load(Ordering::SeqCst), 0);
    assert_eq!(again.state_of(a), CANCELLED);
    // «Organizar»: a pessoa pede, e ela é organizada.
    again.worker.send(Job::Retry(a)).unwrap();
    assert_eq!(again.changed().state, MessageState::Waiting);
    assert_eq!(again.started(), a);
    again.answer(task("Limpar o cache do build"));
    assert_eq!(again.finished().state, MessageState::Structured);
}

#[test]
fn a_cancelled_call_does_not_change_the_provider_health() {
    let r = rig();
    let mut health = Vec::new();
    let mut started = false;
    // O próximo `Started` ou `Finished`, anotando cada mudança de saúde depois da primeira nota.
    let mut wait = |r: &Rig| loop {
        match r
            .events
            .recv_timeout(Duration::from_secs(5))
            .expect("evento")
        {
            super::Event::Provider(p) if started => health.push(p),
            super::Event::Started(id) => {
                started = true;
                return Ok(id);
            }
            super::Event::Finished(c, _) => return Err(Box::new(c)),
            _ => {}
        }
    };
    // Duas seguidas: se contassem como falha, seria uma queda.
    for text in ["primeira: ação", "segunda: migração"] {
        r.send(text);
        let id = wait(&r).expect("Started");
        r.worker.cancel(id);
        assert_eq!(wait(&r).expect_err("Finished").state, CANCELLED);
    }
    r.send("terceira: água viva");
    let c = wait(&r).expect("Started");
    r.answer(task("Água viva"));
    let done = wait(&r).expect_err("Finished");
    assert_eq!((done.message.id, done.state), (c, MessageState::Structured));
    assert!(health.is_empty(), "a saúde mudou: {health:?}");
}

/// O `claude` falso: grava o próprio pid e o de um neto, ignora o SIGTERM e dorme 30 s.
fn sleeping_model(dir: &std::path::Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("claude-falso");
    let d = dir.display();
    std::fs::write(
        &p,
        format!(
            "#!/bin/sh\ntrap '' TERM\necho $$ > '{d}/pid'\nsleep 30 &\necho $! > '{d}/grandchild'\nwait\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn pid_in(dir: &std::path::Path, name: &str) -> String {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if let Ok(s) = std::fs::read_to_string(dir.join(name))
            && !s.trim().is_empty()
        {
            return s.trim().to_owned();
        }
        assert!(Instant::now() < until, "o programa falso não gravou {name}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Vivo e não zumbi.
fn alive(pid: &str) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
        s.rsplit_once(')')
            .is_some_and(|(_, rest)| !rest.trim_start().starts_with('Z'))
    })
}

#[test]
fn closing_during_a_call_leaves_the_note_waiting_and_no_process() {
    let dir = tempfile::tempdir().unwrap();
    let program = sleeping_model(dir.path());
    let r = rig_with(store(), |b| {
        b.model.lock().unwrap().as_mut().unwrap().program = Some(program);
    });
    r.send("o cache do build quebrou de novo");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    let (child, grandchild) = (pid_in(dir.path(), "pid"), pid_in(dir.path(), "grandchild"));
    let Rig { worker, store, .. } = r;
    let t = Instant::now();
    worker.close();
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    let until = Instant::now() + Duration::from_secs(2);
    while (alive(&child) || alive(&grandchild)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!alive(&child), "o modelo {child} sobrou");
    assert!(!alive(&grandchild), "o neto {grandchild} sobrou");
    assert_eq!(
        block_on(store.message_state(a)).unwrap(),
        MessageState::Waiting,
        "organizada na próxima abertura"
    );
}

#[test]
fn cancelling_the_real_adapter_kills_the_model_and_marks_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let program = sleeping_model(dir.path());
    let r = rig_with(store(), |b| {
        b.model.lock().unwrap().as_mut().unwrap().program = Some(program);
    });
    r.send("migração do banco");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    let (child, grandchild) = (pid_in(dir.path(), "pid"), pid_in(dir.path(), "grandchild"));
    r.worker.cancel(a);
    assert_eq!(r.finished().state, CANCELLED);
    let until = Instant::now() + Duration::from_secs(2);
    while (alive(&child) || alive(&grandchild)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!alive(&child) && !alive(&grandchild));
}

/// Apagada enquanto o modelo pensava e depois cancelada: não é erro, a fila segue.
#[test]
fn cancelling_a_note_purged_during_the_call_is_not_an_error_and_the_queue_moves_on() {
    let r = rig();
    r.send("vai ser apagada e cancelada");
    let a = r.captured().message.id;
    assert_eq!(r.started(), a);
    r.send("a seguinte: migração");
    let b = r.captured().message.id;
    r.worker.send(Job::Purge(a)).unwrap();
    assert!(matches!(r.next(), super::Event::Removed(id) if id == a));
    r.worker.cancel(a);
    assert_eq!(r.started(), b, "sem Failed, a fila segue");
    r.answer(task("Migração"));
    let done = r.finished();
    assert_eq!((done.message.id, done.state), (b, MessageState::Structured));
}

/// A janela fechou enquanto o modelo era procurado: nenhuma chamada começa depois.
#[test]
fn after_closing_no_call_to_the_model_begins() {
    let store = store();
    let clock = ibid_core::testing::FixedClock::at(super::tests::AT);
    let id = block_on(ibid_core::usecases::capture(
        &*store,
        &clock,
        "ficou na fila: ação",
        vec![],
    ))
    .unwrap();
    let (release, gate) = std::sync::mpsc::channel();
    let r = rig_with(store, |b| b.gate = Some(std::sync::Mutex::new(gate)));
    let Rig {
        worker,
        events,
        calls,
        store,
        ..
    } = r;
    worker.close();
    release.send(()).unwrap();
    // A procura terminou (o modelo foi achado) e nada mais acontece.
    loop {
        match events
            .recv_timeout(Duration::from_secs(5))
            .expect("o modelo")
        {
            super::Event::Model(Some(_)) => break,
            super::Event::Started(_) => panic!("começou depois do fechar"),
            _ => {}
        }
    }
    super::tests::quiet(&events, 150);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        block_on(store.message_state(id)).unwrap(),
        MessageState::Waiting
    );
}

/// Espera `n` procuras do modelo terminarem.
fn searched(searches: &std::sync::atomic::AtomicUsize, n: usize) {
    let until = Instant::now() + Duration::from_secs(5);
    while searches.load(Ordering::SeqCst) < n {
        assert!(Instant::now() < until, "sem a procura {n}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Um «Cancelar» que ficou de pé (chegou depois da resposta) não corta o `--version` da próxima
/// procura do modelo: o modelo é achado e a nota é organizada.
#[test]
fn a_leftover_cancel_does_not_cut_the_next_model_search() {
    let mut slot = None;
    let mut searches = None;
    let r = rig_with(store(), |b| {
        b.version_obeys_flag = true;
        slot = Some(b.model.clone());
        searches = Some(b.searches.clone());
        *b.model.lock().unwrap() = None;
    });
    let (slot, searches) = (slot.unwrap(), searches.unwrap());
    searched(&searches, 1);
    r.worker.running.model.cancel();
    let (model, replies, _) = crate::testing::Scripted::new();
    *slot.lock().unwrap() = Some(model);
    r.send("ação: rever o deploy da migração");
    let a = r.captured().message.id;
    loop {
        match r.events.recv_timeout(Duration::from_secs(5)) {
            Ok(super::Event::Model(p)) => {
                assert_eq!(p.as_deref(), Some("claude"), "a procura foi cortada");
                break;
            }
            Ok(_) => {}
            Err(_) => panic!("sem Model: a procura foi cortada"),
        }
    }
    assert_eq!(r.started(), a);
    replies.send(task("Rever o deploy")).unwrap();
    assert_eq!(r.finished().state, MessageState::Structured);
}

/// Fechando, a bandeira fica de pé: a procura do modelo é cortada e nada começa.
#[test]
fn while_closing_the_model_search_is_cut() {
    let mut slot = None;
    let mut searches = None;
    let r = rig_with(store(), |b| {
        b.version_obeys_flag = true;
        slot = Some(b.model.clone());
        searches = Some(b.searches.clone());
        *b.model.lock().unwrap() = None;
    });
    let (slot, searches) = (slot.unwrap(), searches.unwrap());
    searched(&searches, 1);
    // O primeiro passo de `Worker::close`, sem fechar os canais: a nota ainda chega e acorda
    // quem organiza.
    {
        let _current = r.worker.running.current.lock().unwrap();
        r.worker.closing.store(true, Ordering::SeqCst);
        r.worker.running.model.cancel();
    }
    let (model, _replies, _) = crate::testing::Scripted::new();
    *slot.lock().unwrap() = Some(model);
    r.send("chegou fechando: ação");
    let a = r.captured().message.id;
    searched(&searches, 2);
    let until = Instant::now() + Duration::from_millis(150);
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        if let Ok(ev) = r.events.recv_timeout(left) {
            assert!(
                !matches!(ev, super::Event::Model(Some(_)) | super::Event::Started(_)),
                "a procura não foi cortada"
            );
        }
    }
    assert!(
        r.worker.running.model.cancelled(),
        "a bandeira continua de pé"
    );
    assert_eq!(r.state_of(a), MessageState::Waiting);
}
