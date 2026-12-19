//! Procurar os programas de modelo e a primeira abertura, numa tarefa à parte: um `--version`
//! demorado (até 10 s por programa) não atrasa guardar uma nota.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;

use ibid_core::usecases::{provider, save_model, save_provider};
use ibid_providers::{DEFAULT_MODEL, ProviderKind};
use pollster::block_on;

use super::{Backend, Event, Poke, Report};
use crate::state::FirstRun;

/// `Job::Detect`: os três programas, achados ou não.
pub(super) fn detect<D: Backend>(deps: Arc<D>, report: Report) {
    let _ = rune::task::spawn("ibid-procurar", move || {
        report(Event::Installed(deps.installed()));
    });
}

/// `Job::FirstRun`: sem programa guardado, o Claude Code se estiver instalado, com o modelo
/// padrão; quem organiza esquece o que achou e procura de novo. Com um guardado, nada.
pub(super) fn first_run<D: Backend>(
    deps: Arc<D>,
    report: Report,
    forget: Arc<AtomicBool>,
    wake: Sender<Poke>,
) {
    let _ = rune::task::spawn("ibid-primeira-abertura", move || {
        let (store, clock) = (deps.store(), deps.clock());
        // Sem resposta do banco, nada é decidido: a próxima abertura tenta de novo. A janela
        // sabe, e «Procurar de novo» para de procurar.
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
            // Primeiro a escolha, depois quem organiza acorda: a janela ouve nessa ordem.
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
