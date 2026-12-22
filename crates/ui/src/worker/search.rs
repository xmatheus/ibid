//! The search thread: what the palette (`Ctrl K`) asks for, and «Pendências», which reads every
//! project. Of the requests of each that arrive while one runs, only the newest runs afterwards:
//! the ones in the middle no longer serve anyone.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use ibid_core::usecases::{find, todo};
use pollster::block_on;

use super::{Backend, Event, Job, JobError, Report, Seq};

/// One search at a time; the reply carries the request number, and the window drops any that is
/// not the latest. An ibid error mid-search becomes `Failed` and the thread goes on.
pub(super) fn lane<D: Backend>(deps: &D, report: &Report, inbox: Receiver<(Seq, Job)>) {
    while let Ok(first) = inbox.recv() {
        let (mut search, mut page) = (None, None);
        for (seq, job) in std::iter::once(first).chain(inbox.try_iter()) {
            match job {
                Job::Find(q) => search = Some((seq, q)),
                Job::Todo(want) => page = Some((seq, want)),
                _ => {}
            }
        }
        // The search first: the person is typing.
        if let Some((seq, q)) = search {
            match catch_unwind(AssertUnwindSafe(|| block_on(find(deps.store(), &q)))) {
                Ok(Ok(found)) => report(Event::Found(seq, Box::new(found))),
                Ok(Err(e)) => report(Event::Failed(Some(seq), JobError::Store(e))),
                Err(_) => report(Event::Failed(Some(seq), JobError::Panicked)),
            }
        }
        if let Some((seq, want)) = page {
            let read = catch_unwind(AssertUnwindSafe(|| block_on(todo(deps.store(), &want))));
            report(Event::Todo(seq, read.ok().and_then(Result::ok)));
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

    /// A worker without a model over the slow search, and the channel of what it reports (only what
    /// matters here: saved notes, searches and failures).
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
        .expect("the worker threads");
        (worker, rx)
    }

    fn next(rx: &std::sync::mpsc::Receiver<Event>) -> Event {
        rx.recv_timeout(Duration::from_secs(5))
            .expect("no event within 5 s")
    }

    fn wait_calls(slow: &SlowSearch, n: usize) {
        let limit = std::time::Instant::now() + Duration::from_secs(5);
        while slow.calls.load(Ordering::SeqCst) < n {
            assert!(
                std::time::Instant::now() < limit,
                "the search did not start"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn a_slow_search_delays_neither_typing_nor_storing_a_note() {
        let (slow, release) = SlowSearch::new(store());
        let (worker, rx) = rig(slow.clone());
        let first = worker.send(query("m")).unwrap();
        wait_calls(&slow, 1);
        // The search is stalled: the note is saved anyway.
        super::super::tests::send(&worker, "migração não é só trocar o banco");
        match next(&rx) {
            Event::Captured(_, card) => {
                assert_eq!(card.message.text, "migração não é só trocar o banco")
            }
            ev => panic!("expected Captured, got {}", name(&ev)),
        }
        // Ten queries while the first one waits: asking waits for nothing.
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
                ev => panic!("expected Found, got {}", name(&ev)),
            })
            .collect();
        assert_eq!(seqs, [first, last], "only the first and the last");
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        assert_eq!(
            *slow.asked.lock().unwrap(),
            ["m", "março de 2027"],
            "the middle ones never run"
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
            ev => panic!("expected Failed, got {}", name(&ev)),
        }
        let again = worker.send(query("migração")).unwrap();
        match next(&rx) {
            Event::Found(seq, _) => assert_eq!(seq, again),
            ev => panic!("expected Found, got {}", name(&ev)),
        }
    }
}
