//! A thread de organizar: procura o modelo, decide o que vai a ele e organiza a fila, uma
//! mensagem por vez. É a única que chama o modelo.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use ibid_core::ids::MessageId;
use ibid_core::model::StructureFailure;
use ibid_core::ports::{Clock, Store, StoreError, Structurer};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    StructureOutcome, card_of, gone, mark_cancelled, mark_internal, retry, sidebar,
    stalled as upkeep_stalled, structure_message,
};
use pollster::block_on;

use super::host::Health;
use super::{Backend, Event, JobError, Poke, RETRY_SCAN, Report, Running, take};
use crate::health::{Plan, Poked, give_up, keep_draining, plan, recovered};

/// O que a thread de organizar divide com as outras.
pub(super) struct Lanes<'a> {
    pub(super) turn: &'a Mutex<()>,
    /// Um ajuste de modelo mudou: esquece o modelo antes da próxima nota.
    pub(super) forget: &'a AtomicBool,
    /// A nota com o modelo agora e a bandeira de cortar a chamada.
    pub(super) running: &'a Running,
    /// A janela está fechando: nenhuma chamada nova ao modelo começa.
    pub(super) closing: &'a AtomicBool,
}

/// A thread de organizar: a cada aviso, procura o modelo se ainda não achou, decide (`plan`) o
/// que vai ao modelo e organiza a fila até ela acabar ou o modelo cair. Um erro do banco para a
/// volta; o próximo aviso (um trabalho ou o pedido de 60 s) começa outra.
pub(super) fn organizer<D: Backend>(
    deps: &D,
    report: &Report,
    woken: Receiver<Poke>,
    lanes: &Lanes<'_>,
) {
    let Lanes { turn, forget, .. } = *lanes;
    let mut model: Option<D::Model> = None;
    let mut told: Option<Option<String>> = None;
    let mut tries: HashMap<MessageId, u32> = HashMap::new();
    let mut errors: HashMap<MessageId, u32> = HashMap::new();
    let mut health = Health::default();
    while let Ok(first) = woken.recv() {
        // Vários avisos juntos valem um.
        let mut retry = false;
        let mut asked = Vec::new();
        for p in std::iter::once(first).chain(woken.try_iter()) {
            match p {
                Poke::Organize => {}
                Poke::Stalled => retry = true,
                Poke::Now(seq) => {
                    retry = true;
                    asked.push(seq);
                }
            }
        }
        if !asked.is_empty() {
            tries.clear();
        }
        // O programa ou o modelo foi trocado nos ajustes: procura de novo antes desta nota.
        if forget.swap(false, Ordering::SeqCst) {
            model = None;
        }
        if model.is_none() {
            // Um «Cancelar» que ficou de pé não corta o `--version` da procura; o fechar, sim.
            {
                let _current = lanes
                    .running
                    .current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if !lanes.closing.load(Ordering::SeqCst) {
                    lanes.running.model.clear();
                }
            }
            model = catch_unwind(AssertUnwindSafe(|| deps.find_model(&lanes.running.model)))
                .ok()
                .flatten();
            let provider = model.as_ref().map(|m| m.identity().0);
            if told.as_ref() != Some(&provider) {
                report(Event::Model(provider.clone()));
                told = Some(provider.clone());
            }
            health.configured = provider.or_else(|| {
                catch_unwind(AssertUnwindSafe(|| deps.configured_provider()))
                    .ok()
                    .flatten()
            });
        }
        health.tell(report, model.is_some());
        if let Some(m) = &model {
            let round = catch_unwind(AssertUnwindSafe(|| -> Result<(), StoreError> {
                // Nenhuma nota parada por falta de resposta (apagadas): a faixa não teria o que
                // mostrar.
                // (Fora do ar por outra causa, as que demoraram não contam.)
                let st = stalled(deps)?;
                let only_down = !health.slow();
                if health.down() && st.iter().all(|(_, slow)| only_down && *slow) {
                    health.answered();
                    health.tell(report, true);
                }
                let parked: Vec<MessageId> = st.into_iter().map(|(id, _)| id).collect();
                let now = deps.clock().now();
                let poked = Poked {
                    down: health.down(),
                    waiting: block_on(deps.store().oldest_waiting())?.is_some(),
                    stalled: &parked,
                    retry,
                    // Fora do ar, a pessoa pede na hora; o pedido de 60 s espera 1, 2, 5 e
                    // depois 15 minutos.
                    probe: retry && health.down() && health.try_one(!asked.is_empty(), now),
                };
                let mut probe = false;
                match plan(&poked, &mut tries) {
                    Plan::Stop => return Ok(()),
                    Plan::Requeue(ids) => back_to_queue(deps, report, turn, &ids)?,
                    Plan::Probe(id) => {
                        probe = true;
                        back_to_queue(deps, report, turn, id.as_slice())?;
                    }
                }
                loop {
                    let was_down = health.down();
                    // Trocado no meio: esta volta para; o aviso que veio junto começa outra.
                    while keep_draining(health.down(), probe)
                        && !forget.load(Ordering::SeqCst)
                        && organize_one(deps, m, report, lanes, &mut health, &mut errors)?
                    {
                        probe = false;
                    }
                    // Voltou: as que desistiram são organizadas agora, sem esperar.
                    if !(was_down && !health.down()) {
                        break;
                    }
                    let back = recovered(&stalled(deps)?, &mut tries);
                    if back.is_empty() {
                        break;
                    }
                    back_to_queue(deps, report, turn, &back)?;
                }
                Ok(())
            }));
            match round {
                Ok(Ok(())) => {}
                Ok(Err(e)) => report(Event::Failed(None, JobError::Store(e))),
                Err(_) => report(Event::Failed(None, JobError::Panicked)),
            }
            // Indisponível: o programa pode ter sido desinstalado ou trocado pela CLI; o próximo
            // aviso procura de novo (e, sem ele, a faixa diz que falta).
            if health.unavailable() {
                model = None;
            }
        }
        for seq in asked {
            report(Event::Done(seq));
        }
    }
}

/// As recentes que ficaram sem resposta do modelo, da mais antiga para a mais nova, e se a falha
/// mais recente de cada uma foi demorar demais.
fn stalled<D: Backend>(deps: &D) -> Result<Vec<(MessageId, bool)>, StoreError> {
    Ok(block_on(upkeep_stalled(deps.store(), RETRY_SCAN))?
        .into_iter()
        .map(|(id, why)| (id, why == StructureFailure::Timeout))
        .collect())
}

/// Estas voltam para a fila, e os cartões delas dizem isso (na vez da janela, para ela ouvir o
/// `Changed` antes do `Started`).
fn back_to_queue<D: Backend>(
    deps: &D,
    report: &Report,
    turn: &Mutex<()>,
    ids: &[MessageId],
) -> Result<(), StoreError> {
    let (store, clock) = (deps.store(), deps.clock());
    for &id in ids {
        let _turn = take(turn);
        block_on(retry(store, clock, id))?;
        if let Some(card) = block_on(card_of(store, id))? {
            report(Event::Changed(card));
        }
    }
    Ok(())
}

/// Organiza a mais antiga na fila; `false` se não havia nenhuma (ou a janela está fechando). Se
/// a organização quebra, ou o banco falha duas vezes ao guardar a resposta (`give_up`), a
/// mensagem fica "Não organizada" por um erro do ibid e sai da fila. Cancelada pela pessoa, fica
/// "Não organizada" porque ela cancelou; cortada pelo fechar, fica na fila.
fn organize_one<D: Backend>(
    deps: &D,
    model: &D::Model,
    report: &Report,
    lanes: &Lanes<'_>,
    health: &mut Health,
    errors: &mut HashMap<MessageId, u32>,
) -> Result<bool, StoreError> {
    let (store, clock) = (deps.store(), deps.clock());
    let (turn, running) = (lanes.turn, lanes.running);
    let current = || running.current.lock().unwrap_or_else(|e| e.into_inner());
    let next = {
        let _turn = take(turn);
        let next = block_on(store.oldest_waiting())?;
        if let Some(m) = &next {
            let mut current = current();
            // Fechando: a nota fica na fila, para a próxima abertura.
            if lanes.closing.load(Ordering::SeqCst) {
                return Ok(false);
            }
            // Antes do `Started`: um «Cancelar» da janela já acha a nota. Um de uma chamada
            // anterior não vale para esta.
            running.model.clear();
            *current = Some(m.id);
            report(Event::Started(m.id));
        }
        next
    };
    let Some(next) = next else {
        return Ok(false);
    };
    let id = next.id;
    if !next.attachments.is_empty() && !model.accepts_images() {
        report(Event::ImagesNotRead(id));
    }
    let began = Instant::now();
    let done = catch_unwind(AssertUnwindSafe(|| {
        block_on(structure_message(store, model, clock, next))
    }));
    let took = began.elapsed();
    // Daqui em diante um «Cancelar» não faz nada: a resposta (ou a falha) já chegou.
    *current() = None;
    match done {
        // Apagada enquanto o modelo pensava: não é erro, a fila segue.
        Ok(Err(StoreError::NotFound)) if matches!(block_on(gone(store, id)), Ok(true)) => {
            return Ok(true);
        }
        Ok(Err(e)) => {
            if !give_up(errors, id) {
                return Err(e);
            }
            block_on(mark_internal(store, clock, id))?;
        }
        Ok(Ok(outcome)) => match outcome {
            StructureOutcome::Failed { why, .. } => health.failed(why, clock.now()),
            StructureOutcome::Stored { .. } => health.answered(),
            StructureOutcome::Nothing => {}
            // Não conta para a saúde de quem organiza: o modelo não falhou.
            StructureOutcome::Cancelled { .. } => {
                if lanes.closing.load(Ordering::SeqCst) {
                    return Ok(false);
                }
                match block_on(mark_cancelled(store, clock, id)) {
                    // Apagada enquanto o modelo pensava: não é erro, a fila segue.
                    Err(StoreError::NotFound) if matches!(block_on(gone(store, id)), Ok(true)) => {
                        return Ok(true);
                    }
                    done => done?,
                }
            }
        },
        Err(_) => {
            block_on(mark_internal(store, clock, id))?;
        }
    }
    errors.remove(&id);
    {
        let _turn = take(turn);
        if let Some(card) = block_on(card_of(store, id))? {
            report(Event::Finished(card, took));
        }
    }
    // Os itens novos podem citar um item que já fechou.
    report(Event::Stale(block_on(stale_notes(store))?));
    health.tell(report, true);
    let (inbox, rows) = block_on(sidebar(store))?;
    report(Event::Sidebar(inbox, rows));
    Ok(true)
}
