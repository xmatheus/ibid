//! The organizer thread: looks for the model, decides what goes to it and organizes the queue, one
//! message at a time. It is the only one that calls the model.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use ibid_core::ids::{EntityId, MessageId};
use ibid_core::model::StructureFailure;
use ibid_core::ports::{Clock, Store, StoreError, Structurer};
use ibid_core::project_view::stale_notes;
use ibid_core::usecases::{
    StructureOutcome, card_of, gone, mark_cancelled, mark_internal, retry, sidebar_rows,
    stalled as upkeep_stalled, structure_message,
};
use pollster::block_on;

use super::host::Health;
use super::{Backend, Event, JobError, Poke, RETRY_SCAN, Report, Running, take};
use crate::health::{Plan, Poked, give_up, keep_draining, plan, recovered};

/// What the organizer thread shares with the others.
pub(super) struct Lanes<'a> {
    pub(super) turn: &'a Mutex<()>,
    /// A model setting changed: forget the model before the next note.
    pub(super) forget: &'a AtomicBool,
    /// The note with the model now, and the flag to cut the call.
    pub(super) running: &'a Running,
    /// The window is closing: no new call to the model starts.
    pub(super) closing: &'a AtomicBool,
    /// Notes waiting for their cited issues and PRs to be read.
    pub(super) held: &'a super::Held,
}

/// The organizer thread: on each wake-up, looks for the model if it has not found it yet, decides
/// (`plan`) what goes to the model and organizes the queue until it ends or the model goes down. A
/// database error stops the round; the next wake-up (a job or the 60 s request) starts another.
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
        // Several wake-ups together count as one.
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
        // The program or the model was changed in the settings: search again before this note.
        if forget.swap(false, Ordering::SeqCst) {
            model = None;
        }
        if model.is_none() {
            // A «Cancelar» left standing does not cut the search's `--version`; closing does.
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
                // No note stalled for lack of an answer (deleted): the banner would have nothing to
                // show. (Down for another reason, the ones that took too long do not count.)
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
                    // Down, the person asks right away; the 60 s request waits 1, 2, 5 and then 15
                    // minutes.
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
                    // Changed midway: this round stops; the wake-up that came along starts another.
                    while keep_draining(health.down(), probe)
                        && !forget.load(Ordering::SeqCst)
                        && organize_one(deps, m, report, lanes, &mut health, &mut errors)?
                    {
                        probe = false;
                    }
                    // Back: the ones that gave up are organized now, without waiting.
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
            // Unavailable: the program may have been uninstalled or swapped by the CLI; the next
            // wake-up searches again (and, without it, the banner says it is missing).
            if health.unavailable() {
                model = None;
            }
        }
        for seq in asked {
            report(Event::Done(seq));
        }
    }
}

/// The recent ones left without an answer from the model, oldest to newest, and whether the most
/// recent failure of each was taking too long.
fn stalled<D: Backend>(deps: &D) -> Result<Vec<(MessageId, bool)>, StoreError> {
    Ok(block_on(upkeep_stalled(deps.store(), RETRY_SCAN))?
        .into_iter()
        .map(|(id, why)| (id, why == StructureFailure::Timeout))
        .collect())
}

/// These go back to the queue, and their cards say so (on the window's turn, so it hears `Changed`
/// before `Started`).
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

/// Organizes the oldest in the queue; `false` if there was none (or the window is closing). If
/// organizing breaks, or the database fails twice saving the answer (`give_up`), the message stays
/// "Não organizada" because of an ibid error and leaves the queue. Cancelled by the person, it
/// stays "Não organizada" because they cancelled; cut by closing, it stays in the queue.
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
        // Its cited items are still being read: the read thread wakes the organizer after them.
        if next.as_ref().is_some_and(|m| lanes.held.holds(m.id)) {
            return Ok(false);
        }
        if let Some(m) = &next {
            let mut current = current();
            // Closing: the note stays in the queue, for the next start.
            if lanes.closing.load(Ordering::SeqCst) {
                return Ok(false);
            }
            // Before `Started`: a «Cancelar» from the window already finds the note. One from an
            // earlier call does not apply to this one.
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
    // From here on a «Cancelar» does nothing: the answer (or the failure) has already arrived.
    *current() = None;
    match done {
        // Deleted while the model was thinking: not an error, the queue goes on.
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
            // Does not count toward the organizer's health: the model did not fail.
            StructureOutcome::Cancelled { .. } => {
                if lanes.closing.load(Ordering::SeqCst) {
                    return Ok(false);
                }
                match block_on(mark_cancelled(store, clock, id)) {
                    // Deleted while the model was thinking: not an error, the queue goes on.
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
    // On the window's turn, reads and reports together: a write from the other lanes cannot land
    // between this read and its report, so an older sidebar never arrives last.
    {
        let _turn = take(turn);
        // The projects of the note's items and of those they replace or conclude: only their
        // sidebar lines change.
        let mut projects: Vec<EntityId> = Vec::new();
        if let Some(card) = block_on(card_of(store, id))? {
            projects.extend(
                card.lines
                    .iter()
                    .flat_map(|l| l.project_ids.iter().copied()),
            );
            // The cards whose items the new ones replace or conclude change along, as in undo.
            let mut touched: Vec<MessageId> = card
                .lines
                .iter()
                .flat_map(|l| l.replaces.iter().chain(&l.concludes))
                .map(|c| c.message)
                .filter(|m| *m != id)
                .collect();
            report(Event::Finished(card, took));
            touched.sort_by_key(|m| m.0);
            touched.dedup();
            for m in touched {
                if let Some(c) = block_on(card_of(store, m))? {
                    projects.extend(c.lines.iter().flat_map(|l| l.project_ids.iter().copied()));
                    report(Event::Changed(c));
                }
            }
        }
        // The new items may cite an item that has already closed.
        report(Event::Stale(block_on(stale_notes(store))?));
        projects.sort_by_key(|p| p.0);
        projects.dedup();
        let (inbox, rows) = block_on(sidebar_rows(store, &projects))?;
        report(Event::SidebarRows(inbox, rows));
        report(Event::Questions(block_on(store.open_questions())?));
    }
    health.tell(report, true);
    Ok(true)
}
