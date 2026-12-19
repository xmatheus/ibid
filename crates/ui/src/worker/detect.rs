//! Look for the model programs and the first start, in a separate task: a slow `--version`
//! (up to 10 s per program) does not delay saving a note.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use ibid_core::usecases::{provider, save_model, save_provider};
use ibid_providers::{DEFAULT_MODEL, ProviderKind};
use pollster::block_on;

use super::{Backend, Event, Poke, Report};
use crate::state::FirstRun;

/// `Job::Detect`: the three programs, found or not.
pub(super) fn detect<D: Backend>(deps: Arc<D>, report: Report) {
    let _ = rune::task::spawn("ibid-procurar", move || {
        report(Event::Installed(deps.installed()));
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
    let _ = rune::task::spawn("ibid-primeira-abertura", move || {
        let (store, clock) = (deps.store(), deps.clock());
        // Without an answer from the database, nothing is decided: the next start tries again. The
        // window knows, and «Procurar de novo» stops searching.
        if !matches!(block_on(provider(store)), Ok(None)) {
            report(Event::FirstRunSkipped);
            return;
        }
        let claude = deps
            .installed()
            .into_iter()
            .any(|i| i.kind == ProviderKind::Claude && i.found && i.usable);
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
}
