//! Completing a task from its row, without opening the item: the request, the 8 s «Desfazer» over
//! the field and what the page says when it did not work. With the panel on the item, its own
//! strip (`screens::item`) says it.

use std::collections::BTreeMap;

use ibid_core::ids::ClaimId;
use ibid_core::item_page::ItemAction;
use ibid_core::model::ClaimKind;
use rune::{KeyEvent, LiveRegion, Tx};

use crate::i18n::T;
use crate::screens::picker::{Moved, Took, UNDO_FOR};
use crate::screens::project::{RowKey, choose, list_of, step};
use crate::state::{Screen, State};
use crate::worker::{Job, JobError, Seq};

/// The strip's «Desfazer».
pub const STRIP_UNDO: &str = "task-strip-undo";

#[derive(Debug, Default)]
pub struct Completing {
    asks: BTreeMap<Seq, Ask>,
    /// The last request that did not work.
    pub refused: Option<(ClaimId, ItemAction, JobError)>,
}

#[derive(Debug)]
struct Ask {
    claim: ClaimId,
    what: ItemAction,
    /// The page's row after this one, which takes the focus when this one leaves the list.
    next: Option<RowKey>,
}

/// The key of the box on row `row`.
pub fn check_key(row: &str) -> String {
    format!("{row}-check")
}

/// A request about `claim` is still unanswered.
pub fn busy(s: &State, claim: ClaimId) -> bool {
    s.completing.asks.values().any(|a| a.claim == claim)
}

fn ask(s: &mut State, claim: ClaimId, what: ItemAction) {
    if busy(s, claim) {
        return;
    }
    let next = list_of(&mut s.screen).and_then(|(all, _)| {
        let at = RowKey::Item(claim);
        [true, false]
            .into_iter()
            .filter_map(|down| step(&all, Some(&at), down))
            .find(|r| *r != at)
    });
    s.completing.refused = None;
    if let Some(Ok(seq)) = s.worker.as_ref().map(|w| w.send(Job::ItemAct(claim, what))) {
        s.completing.asks.insert(seq, Ask { claim, what, next });
    }
}

/// The box of task `claim`, or Space on its row.
pub fn complete(s: &mut State, claim: ClaimId) {
    ask(s, claim, ItemAction::Complete);
}

/// «Tentar de novo» on the line that says the last request did not work.
pub fn retry(s: &mut State) {
    if let Some((claim, what, _)) = s.completing.refused.take() {
        ask(s, claim, what);
    }
}

/// The 8 s after completing a task, while no panel shows it.
pub fn strip(s: &State) -> Option<&Moved> {
    s.moved
        .as_ref()
        .filter(|m| m.what == Took::Completion && s.panel.as_ref().is_none_or(|p| p.id != m.now))
}

/// The strip's «Desfazer» (or `Ctrl Z` in its 8 s): the task is open again.
pub fn undo_strip(s: &mut State) {
    if let Some(claim) = strip(s).map(|m| m.now) {
        ask(s, claim, ItemAction::Reopen);
    }
}

/// `Ctrl Z` while the strip shows; a field with something written keeps the key for its text.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &Tx) -> bool {
    let field = tx.text_focused()
        && (tx.focused() != Some("field") || crate::view::actions::writing(&s.chat));
    let acts = ev.is_command('z')
        && !ev.mods.shift
        && !ev.mods.alt
        && !field
        && !crate::screens::item::has_focus(s, tx)
        && !matches!(s.screen, Screen::Settings(_))
        && strip(s).is_some();
    if acts {
        undo_strip(s);
    }
    acts
}

/// Request `seq` finished well; says whether it was one of these.
pub fn done(s: &mut State, tx: &mut Tx, seq: Seq) -> bool {
    let Some(Ask { claim, what, next }) = s.completing.asks.remove(&seq) else {
        return false;
    };
    let tr = T(s.lang);
    if what == ItemAction::Complete {
        // The latest action takes the 8 s: the row has left the list, nothing else undoes it.
        s.moved = Some(Moved {
            was: claim,
            now: claim,
            until: tx.clock() + UNDO_FOR,
            what: Took::Completion,
        });
        let row = RowKey::Item(claim).key();
        let had_focus = tx
            .focused()
            .is_some_and(|f| f == row || f == check_key(&row));
        if let (true, Some(next), Some((_, selected))) = (had_focus, next, list_of(&mut s.screen)) {
            choose(selected, tx, next);
        }
    } else {
        s.moved
            .take_if(|m| m.what == Took::Completion && m.now == claim);
    }
    s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
    tx.announce(
        crate::view::item::said_done(&tr, what, ClaimKind::Task),
        LiveRegion::Polite,
    );
    true
}

/// Request `seq` was refused; says whether it was one of these. The line over the field says why,
/// and the page reads again: the item may have changed.
pub fn failed(s: &mut State, tx: &mut Tx, seq: Seq, e: &JobError) -> bool {
    let Some(Ask { claim, what, .. }) = s.completing.asks.remove(&seq) else {
        return false;
    };
    s.completing.refused = Some((claim, what, e.clone()));
    let (label, why, _) = crate::view::complete::refusal(&T(s.lang), what, e);
    tx.announce(format!("{label}: {why}"), LiveRegion::Assertive);
    crate::screens::project::refresh(s);
    if matches!(s.screen, Screen::Todo(_)) {
        crate::screens::todo::ask(s);
    }
    true
}
