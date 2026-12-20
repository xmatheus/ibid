//! Look for the model programs and the first start, in a separate task: a slow `--version`
//! (up to 10 s per program) does not delay saving a note.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use ibid_core::usecases::{provider, save_model, save_provider};
use ibid_providers::{DEFAULT_MODEL, ProviderKind};
use pollster::block_on;

use super::{Backend, Event, JobError, Poke, Report, Seq};
use crate::state::FirstRun;

/// `Job::Detect`: the three programs, found or not; `again` (`Job::DetectAgain`) runs each one
/// again instead of reusing a recent answer. A search that breaks says so as request `seq`'s
/// failure, so the settings stop searching.
pub(super) fn detect<D: Backend>(deps: Arc<D>, report: Report, seq: Seq, again: bool) {
    let _ = rune::task::spawn("ibid-procurar", move || {
        let search = || {
            if again {
                deps.forget_versions();
            }
            deps.installed()
        };
        match catch_unwind(AssertUnwindSafe(search)) {
            Ok(list) => report(Event::Installed(list)),
            Err(_) => report(Event::Failed(Some(seq), JobError::Panicked)),
        }
    });
}

/// `Job::FirstRun`: with no saved program, Claude Code if installed, with the default model;
/// the organizer forgets what it found and looks again. With one saved, nothing.
pub(super) fn first_run<D: Backend>(
    deps: Arc<D>,
    report: Report,
    forget: Arc<AtomicBool>,
    wake: Sender<Poke>,
) {
    /// Says «nothing decided» unless disarmed: a search that panics or cannot start still stops
    /// the window's «Verificar de novo» spinner.
    struct Skipped(Option<Report>);
    impl Drop for Skipped {
        fn drop(&mut self) {
            if let Some(report) = self.0.take() {
                report(Event::FirstRunSkipped);
            }
        }
    }
    let mut skipped = Skipped(Some(report.clone()));
    let started = rune::task::spawn("ibid-primeira-abertura", move || {
        let mut skipped = Skipped(Some(report.clone()));
        let (store, clock) = (deps.store(), deps.clock());
        // Without an answer from the database, nothing is decided: the next start tries again. The
        // window knows, and «Verificar de novo» stops searching.
        if !matches!(block_on(provider(store)), Ok(None)) {
            return;
        }
        let claude = deps
            .installed()
            .into_iter()
            .any(|i| i.kind == ProviderKind::Claude && i.found && i.usable);
        // The search can take seconds: a program the person chose meanwhile stays.
        if !matches!(block_on(provider(store)), Ok(None)) {
            return;
        }
        skipped.0 = None;
        if !claude {
            report(Event::FirstRun(FirstRun::NoneInstalled));
            return;
        }
        let name = ProviderKind::Claude.name();
        let saved = block_on(save_provider(store, clock, name))
            .and_then(|()| block_on(save_model(store, clock, DEFAULT_MODEL)));
        if saved.is_ok() {
            // First the choice, then the organizer wakes: the window listens in that order.
            report(Event::FirstRun(FirstRun::Chosen {
                provider: name.into(),
                model: DEFAULT_MODEL.into(),
            }));
            forget.store(true, Ordering::SeqCst);
            let _ = wake.send(Poke::Organize);
        } else {
            report(Event::FirstRunSkipped);
        }
    });
    if started.is_ok() {
        skipped.0 = None;
    }
}
