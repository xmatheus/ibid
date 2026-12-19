//! A thread de buscar: o que a paleta (`Ctrl K`) pede. Das consultas que chegam enquanto uma
//! busca roda, só a mais nova roda depois: as do meio já não servem a ninguém.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use ibid_core::usecases::find;
use pollster::block_on;

use super::{Backend, Event, Job, JobError, Report, Seq};

/// Uma busca de cada vez; a resposta leva o número do pedido, e a janela larga a que não é a do
/// último. Um erro do ibid no meio da busca vira `Failed` e a thread segue.
pub(super) fn lane<D: Backend>(deps: &D, report: &Report, inbox: Receiver<(Seq, Job)>) {
    while let Ok(mut next) = inbox.recv() {
        while let Ok(newer) = inbox.try_recv() {
            next = newer;
        }
        let (seq, Job::Find(q)) = next else {
            continue;
        };
        match catch_unwind(AssertUnwindSafe(|| block_on(find(deps.store(), &q)))) {
            Ok(Ok(found)) => report(Event::Found(seq, Box::new(found))),
            Ok(Err(e)) => report(Event::Failed(Some(seq), JobError::Store(e))),
            Err(_) => report(Event::Failed(Some(seq), JobError::Panicked)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::channel;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use ibid_core::palette::PaletteQuery;
    use ibid_core::testing::FixedClock;

    use super::super::tests::{AT, name, store};
    use super::super::{Event, Job, JobError, Worker};
    use crate::testing::SlowSearch;
    use crate::testing::TestBackend;

    fn query(text: &str) -> Job {
        Job::Find(PaletteQuery {
            text: text.into(),
            person: None,
        })
    }

    /// Um trabalhador sem modelo sobre a busca lenta, e o canal do que ele conta (só o que
    /// interessa aqui: notas guardadas, buscas e falhas).
    fn rig(slow: Arc<SlowSearch>) -> (Worker, std::sync::mpsc::Receiver<Event>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        let backend = TestBackend::new(slow, FixedClock::at(AT), None);
        let worker = Worker::spawn(backend, move |ev| {
            if matches!(
                ev,
                Event::Captured(..) | Event::Found(..) | Event::Failed(Some(_), _)
            ) {
                let _ = tx.lock().unwrap().send(ev);
            }
        })
        .expect("as threads do trabalhador");
        (worker, rx)
    }

    fn next(rx: &std::sync::mpsc::Receiver<Event>) -> Event {
        rx.recv_timeout(Duration::from_secs(5))
            .expect("nenhum evento em 5 s")
    }

    fn wait_calls(slow: &SlowSearch, n: usize) {
        let limit = std::time::Instant::now() + Duration::from_secs(5);
        while slow.calls.load(Ordering::SeqCst) < n {
            assert!(std::time::Instant::now() < limit, "a busca não começou");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_slow_search_delays_neither_typing_nor_storing_a_note() {
        let (slow, release) = SlowSearch::new(store());
        let (worker, rx) = rig(slow.clone());
        let first = worker.send(query("m")).unwrap();
        wait_calls(&slow, 1);
        // A busca está parada: a nota é guardada mesmo assim.
        super::super::tests::send(&worker, "migração não é só trocar o banco");
        match next(&rx) {
            Event::Captured(_, card) => {
                assert_eq!(card.message.text, "migração não é só trocar o banco")
            }
            ev => panic!("esperava Captured, veio {}", name(&ev)),
        }
        // Dez consultas enquanto a primeira espera: pedir não espera nada.
        let words = [
            "ma",
            "mar",
            "marc",
            "març",
            "março",
            "março ",
            "março d",
            "março de",
            "março de ",
            "março de 2027",
        ];
        let mut last = 0;
        for w in words {
            last = worker.send(query(w)).unwrap();
        }
        drop(release);
        let seqs: Vec<_> = (0..2)
            .map(|_| match next(&rx) {
                Event::Found(seq, _) => seq,
                ev => panic!("esperava Found, veio {}", name(&ev)),
            })
            .collect();
        assert_eq!(seqs, [first, last], "a primeira e a última, só");
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        assert_eq!(
            *slow.asked.lock().unwrap(),
            ["m", "março de 2027"],
            "as do meio nunca rodam"
        );
    }

    #[test]
    fn a_panic_in_find_reports_failed_and_the_lane_keeps_serving() {
        let (slow, release) = SlowSearch::new(store());
        drop(release);
        slow.panic_next.store(true, Ordering::SeqCst);
        let (worker, rx) = rig(slow);
        let broken = worker.send(query("migração")).unwrap();
        match next(&rx) {
            Event::Failed(Some(seq), JobError::Panicked) => assert_eq!(seq, broken),
            ev => panic!("esperava Failed, veio {}", name(&ev)),
        }
        let again = worker.send(query("migração")).unwrap();
        match next(&rx) {
            Event::Found(seq, _) => assert_eq!(seq, again),
            ev => panic!("esperava Found, veio {}", name(&ev)),
        }
    }
}
