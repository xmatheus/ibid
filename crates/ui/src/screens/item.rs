//! The item panel (board `item/01`, option A): the item, the note it came from, the history and the
//! actions the core says fit it. It opens from a row of the project page, from the text of a row of
//! an open card and from the search; `Esc` closes it and returns the focus to whoever opened it.

use ibid_core::ids::{ClaimId, MessageId};
use ibid_core::item_page::{ItemAction, ItemPage, moved_from};
use ibid_core::ports::StoreError;
use ibid_core::usecases::ItemError;
use rune::{Key, KeyEvent, LiveRegion, Tx};

use crate::i18n::T;
use crate::screens::picker::{Moved, Took, UNDO_FOR};
use crate::screens::project::{self, RowKey};
use crate::state::{Screen, State};
use crate::worker::{Job, JobError, Seq};

/// The key of the panel: it gets the focus on opening.
pub const KEY: &str = "item-panel";

/// The key of an action button in the panel footer.
pub fn action_key(a: ItemAction) -> String {
    let name = match a {
        ItemAction::Complete => "complete",
        ItemAction::Move => "move",
        ItemAction::Undo => "undo",
        ItemAction::Unreplace => "unreplace",
        ItemAction::Reopen => "reopen",
        ItemAction::Redo => "redo",
    };
    format!("item-act-{name}")
}

pub struct ItemPanel {
    pub id: ClaimId,
    /// What the worker read; `None` before it arrives.
    pub page: Option<ItemPage>,
    /// The panel's request still without an answer.
    pub asked: Option<Seq>,
    /// The action requested and still without an answer: the others stay disabled.
    pub acting: Option<(Seq, ItemAction)>,
    /// The last action that failed, and why; the item stays as it was.
    pub error: Option<(ItemAction, JobError)>,
    /// The note it came from, shown whole («Mostrar tudo»).
    pub origin_full: bool,
    /// The key that gets the focus on closing (the row, link or control that opened it).
    pub back_to: String,
    /// The neighbouring row of `back_to` when an action was requested: it gets the focus if the row
    /// left the list (completed, undone, moved).
    pub after: Option<String>,
}

/// Opens the panel on item `id` over the current screen, with the focus on it; on closing, the
/// focus goes back to `back_to`. From the database error screen, nothing.
pub fn open(s: &mut State, tx: &mut Tx, id: ClaimId, back_to: &str) {
    if !s.screen.live() {
        return;
    }
    s.picker = None;
    // Opened from inside the panel (a link, the search): on closing, the focus goes back to whoever
    // opened the first.
    let back_to = match &s.panel {
        Some(p) if back_to.starts_with("item-") => p.back_to.clone(),
        _ => back_to.to_owned(),
    };
    s.panel = Some(ItemPanel {
        id,
        page: None,
        asked: None,
        acting: None,
        error: None,
        origin_full: false,
        back_to,
        after: None,
    });
    ask(s);
    tx.focus_when_shown(KEY, false);
}

/// Swaps the open panel's item (the arrows on the page, a link in the panel), keeping the focus.
pub fn follow(s: &mut State, id: ClaimId, back_to: Option<String>) {
    let Some(p) = &mut s.panel else {
        return;
    };
    if p.id != id {
        p.id = id;
        p.page = None;
        p.acting = None;
        p.error = None;
        p.origin_full = false;
    }
    if let Some(k) = back_to {
        p.back_to = k;
    }
    ask(s);
}

/// Closes the panel; the focus goes back to whoever opened it. If it was a page row that left the
/// list, it goes to the neighbour (or the chosen one, or the first); never to the field below.
pub fn close(s: &mut State, tx: &mut Tx) {
    let Some(p) = s.panel.take() else {
        return;
    };
    let to = match &s.screen {
        Screen::Project(pg) if p.back_to.starts_with("row-") => {
            let rows: Vec<String> = project::rows(pg).iter().map(RowKey::key).collect();
            let listed = |k: &String| rows.contains(k);
            Some(p.back_to)
                .filter(listed)
                .or(p.after.filter(listed))
                .or(pg.selected.as_ref().map(RowKey::key).filter(listed))
                .or(rows.first().cloned())
        }
        _ => Some(p.back_to),
    };
    if let Some(k) = to {
        tx.focus(k, true);
    }
}

/// The row after (or, for the last, before) `key` on the open page.
fn neighbour(s: &State, key: &str) -> Option<String> {
    let Screen::Project(pg) = &s.screen else {
        return None;
    };
    let rows: Vec<String> = project::rows(pg).iter().map(RowKey::key).collect();
    let at = rows.iter().position(|k| k == key)?;
    rows.get(at + 1)
        .or_else(|| at.checked_sub(1).and_then(|i| rows.get(i)))
        .cloned()
}

/// Asks the worker for the panel again (on opening, after each action, when the sidebar changes);
/// without a worker (scenes), nothing.
pub fn ask(s: &mut State) {
    let State {
        panel,
        worker,
        page_asks,
        ..
    } = s;
    let (Some(p), Some(w)) = (panel.as_mut(), worker.as_ref()) else {
        return;
    };
    if let Ok(seq) = w.send(Job::Item(p.id)) {
        p.asked = Some(seq);
        page_asks.insert(seq);
    }
}

/// The answer to request `seq`: it only goes in if it is the panel's last request. Without an item
/// (the note was deleted for good), the panel closes.
pub fn landed(s: &mut State, tx: &mut Tx, seq: Seq, page: Option<ItemPage>) {
    let Some(p) = s.panel.as_mut().filter(|p| p.asked == Some(seq)) else {
        return;
    };
    p.asked = None;
    match page {
        Some(page) => p.page = Some(page),
        None => close(s, tx),
    }
}

/// The request to read the panel failed: it stays with what it already showed.
pub fn not_read(s: &mut State, seq: Seq) {
    if let Some(p) = s.panel.as_mut().filter(|p| p.asked == Some(seq)) {
        p.asked = None;
    }
}

/// Footer action `a`: one at a time, only those the core offered on the last read. «Mover» opens
/// the project list under the button.
pub fn act(s: &mut State, tx: &mut Tx, a: ItemAction) {
    let completing = completion_window(s);
    let Some(p) = &mut s.panel else {
        return;
    };
    let Some(page) = &p.page else {
        return;
    };
    let offered = page.actions.contains(&a) || (a == ItemAction::Reopen && completing);
    if p.acting.is_some() || !offered || page.line.claim.id != p.id {
        return;
    }
    let back_to = p.back_to.clone();
    let after = neighbour(s, &back_to);
    let Some(p) = &mut s.panel else {
        return;
    };
    p.after = after;
    let Some(page) = &p.page else {
        return;
    };
    if a == ItemAction::Move {
        p.error = None;
        let line = page.line.clone();
        crate::screens::picker::open(s, tx, &line, &action_key(a));
        return;
    }
    let Some(w) = &s.worker else {
        return;
    };
    if let Ok(seq) = w.send(Job::ItemAct(p.id, a)) {
        p.acting = Some((seq, a));
        p.error = None;
    }
}

/// The 8 s of «Desfazer» after completing the panel's item.
pub fn completion_window(s: &State) -> bool {
    match (&s.moved, &s.panel) {
        (Some(m), Some(p)) => m.what == Took::Completion && m.now == p.id,
        _ => false,
    }
}

/// Action request `seq` finished well; says whether it was the panel's. Completing opens the 8 s
/// of «Desfazer»; the panel reads the item again, and the screen reader hears the result.
pub fn done(s: &mut State, tx: &mut Tx, seq: Seq) -> bool {
    let tr = T(s.lang);
    let clock = s.chat.shell.clock;
    let Some(p) = s
        .panel
        .as_mut()
        .filter(|p| p.acting.is_some_and(|(q, _)| q == seq))
    else {
        return false;
    };
    let (_, a) = p.acting.take().expect("the request's action");
    let kind = p.page.as_ref().map(|pg| pg.line.claim.kind);
    let id = p.id;
    // «Desfazer» on a moved copy undid the move: the panel goes back to the item, which holds again
    // where it was.
    let back = p
        .page
        .as_ref()
        .filter(|_| a == ItemAction::Undo)
        .and_then(|pg| moved_from(&pg.line))
        .map(|c| (c.id, c.entities.clone()));
    if let Some((original, entities)) = back {
        // The projects it went back to, by their names in the sidebar (the notes box is not one).
        let to: Vec<String> = entities
            .iter()
            .filter_map(|e| s.chat.shell.projects.iter().find(|r| r.id == *e))
            .map(|r| r.name.clone())
            .collect();
        s.moved.take_if(|m| m.what == Took::Move && m.now == id);
        s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
        tx.announce(tr.move_undone_to(&to), LiveRegion::Polite);
        follow(s, original, None);
        return true;
    }
    match a {
        // The 8 s of a move still standing stay: completing does not erase them.
        ItemAction::Complete if !s.moved.as_ref().is_some_and(|m| m.what == Took::Move) => {
            s.moved = Some(Moved {
                was: id,
                now: id,
                until: clock + UNDO_FOR,
                what: Took::Completion,
            });
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            tx.focus_when_shown(action_key(ItemAction::Reopen), true);
        }
        ItemAction::Reopen => {
            s.moved
                .take_if(|m| m.what == Took::Completion && m.now == id);
        }
        _ => {}
    }
    if let Some(k) = kind {
        tx.announce(crate::view::item::said_done(&tr, a, k), LiveRegion::Polite);
    }
    ask(s);
    true
}

/// Action request `seq` failed; says whether it was the panel's. The item stays as it was: the
/// panel says why and reads the item again (it may have been changed by another note).
pub fn failed(s: &mut State, tx: &mut Tx, seq: Seq, e: &JobError) -> bool {
    let Some(p) = s
        .panel
        .as_mut()
        .filter(|p| p.acting.is_some_and(|(q, _)| q == seq))
    else {
        return false;
    };
    let (_, a) = p.acting.take().expect("the request's action");
    // It was saved and only the later read failed: nothing to say as a failure; the panel reads
    // again.
    // The item no longer exists (note deleted for good): reading again closes the panel.
    let quiet = matches!(
        e,
        JobError::Store(_) | JobError::Item(ItemError::Store(StoreError::NotFound))
    );
    if !quiet {
        p.error = Some((a, e.clone()));
        tx.announce(
            crate::view::item::said_failed(s, a, e),
            LiveRegion::Assertive,
        );
    }
    ask(s);
    true
}

/// The move request of the panel's item (through the project list) failed: the panel says so.
pub fn move_failed(s: &mut State, tx: &mut Tx, claim: ClaimId, e: &JobError) {
    if let Some(p) = s.panel.as_mut().filter(|p| p.id == claim) {
        p.error = Some((ItemAction::Move, e.clone()));
        tx.announce(
            crate::view::item::said_failed(s, ItemAction::Move, e),
            LiveRegion::Assertive,
        );
    }
}

/// The panel's item was moved: the panel follows the copy in the new project, focus on «Mover».
pub fn moved(s: &mut State, tx: &mut Tx, was: ClaimId, now: ClaimId) {
    if s.panel.as_ref().is_some_and(|p| p.id == was) {
        follow(s, now, None);
        tx.focus_when_shown(action_key(ItemAction::Move), true);
    }
}

/// Message `id` was deleted for good: the panel of an item of it closes.
pub fn removed(s: &mut State, tx: &mut Tx, id: MessageId) {
    let of_it = s.panel.as_ref().is_some_and(|p| {
        p.page
            .as_ref()
            .is_some_and(|pg| pg.origin.id == id || pg.line.claim.message == id)
    });
    if of_it {
        s.moved.take_if(|m| m.what == Took::Completion);
        close(s, tx);
    }
}

/// The focus is inside the panel.
pub fn has_focus(s: &State, tx: &Tx) -> bool {
    s.panel.is_some() && tx.focused().is_some_and(|k| k.starts_with("item-"))
}

/// The keys with the panel open (`nav::keys`, before the page's): on a project page, ↑ ↓ walk the
/// list's items and the panel follows; with the focus in the panel, no
/// page key acts on it.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // `Ctrl Z` within the 8 s after completing undoes the completion.
    if ev.is_command('z') && !ev.mods.shift && !ev.mods.alt && completion_window(s) {
        if tx.text_focused() {
            return false;
        }
        act(s, tx, ItemAction::Reopen);
        return true;
    }
    if s.panel.is_none() || !ev.mods.is_empty() || tx.text_focused() {
        return false;
    }
    if !matches!(ev.key, Key::Up | Key::Down) {
        return false;
    }
    let id = s.panel.as_ref().map(|p| p.id);
    let Screen::Project(p) = &mut s.screen else {
        return false;
    };
    let items: Vec<RowKey> = project::rows(p)
        .into_iter()
        .filter(|r| matches!(r, RowKey::Item(_)))
        .collect();
    let from = id.map(RowKey::Item).filter(|r| items.contains(r));
    let Some(next) = project::step(
        &items,
        from.as_ref().or(p.selected.as_ref()),
        ev.key == Key::Down,
    ) else {
        return false;
    };
    let RowKey::Item(next_id) = next else {
        return false;
    };
    let key = next.key();
    let on_row = tx.focused().is_some_and(|k| k.starts_with("row-"));
    if on_row {
        project::choose(p, tx, next);
    } else {
        p.selected = Some(next);
        tx.scroll_into_view(key.clone());
    }
    follow(s, next_id, Some(key));
    true
}
