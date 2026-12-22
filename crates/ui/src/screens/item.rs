//! The item panel (board `item/01`, option A): the item, the note it came from, the history and the
//! actions the core says fit it. It opens from a row of the project page, from the text of a row of
//! an open card and from the search; `Esc` closes it and returns the focus to whoever opened it.

use ibid_core::ids::{ClaimId, MessageId};
use ibid_core::item_page::{ItemAction, ItemPage};
use ibid_core::ports::StoreError;
use ibid_core::state::Standing;
use ibid_core::usecases::{EditError, ItemError};
use rune::{Key, KeyEvent, LiveRegion, TextEdit, Tx};

use crate::i18n::T;
use crate::screens::picker::{Moved, Took, UNDO_FOR};
use crate::screens::project::{self, RowKey};
use crate::state::{Screen, State};
use crate::worker::{Job, JobError, Seq};

/// The key of the panel: it gets the focus on opening.
pub const KEY: &str = "item-panel";

/// «Abrir em página» in the panel's bar, and «Mostrar ao lado» in the page's.
pub const EXPAND: &str = "item-expand";
pub const COLLAPSE: &str = "item-collapse";

/// The item's text that opens «Editar» when pressed.
pub const TEXT_BOX: &str = "item-text-box";

/// The «Desfazer» of the 8 s strip at the foot.
pub const STRIP_UNDO: &str = "item-strip-undo";

/// The key of the field that rewrites the item's text.
pub const EDIT_FIELD: &str = "item-edit-field";

/// The key of an action button in the panel footer.
pub fn action_key(a: ItemAction) -> String {
    let name = match a {
        ItemAction::Complete => "complete",
        ItemAction::Move => "move",
        ItemAction::Edit => "edit",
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
    /// «Editar» is open: the item's text is a field.
    pub editing: Option<Editing>,
    /// Shown as a page in the content area, in place of the screen it opened from (which stays
    /// as it was underneath: `Esc` and «Voltar» go back to it).
    pub as_page: bool,
}

/// The text being rewritten in the panel.
pub struct Editing {
    pub field: TextEdit,
    /// The save request still without an answer.
    pub asked: Option<Seq>,
    /// The save failed; the typed text stays.
    pub failed: bool,
    /// The item stopped being in effect while the field was open (replaced, completed or undone).
    pub replaced: bool,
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
        editing: None,
        as_page: s.chat.shell.item_opening == ibid_core::usecases::ItemOpening::Page,
    });
    ask(s);
    tx.focus_when_shown(KEY, false);
}

/// «Abrir em página» in the side panel: this item as a page, once (the setting stays); the focus
/// goes to «Mostrar ao lado», in the same place of the bar.
pub fn expand(s: &mut State, tx: &mut Tx) {
    if let Some(p) = s.panel.as_mut().filter(|p| !p.as_page) {
        p.as_page = true;
        s.picker = None;
        tx.focus_when_shown(COLLAPSE, true);
    }
}

/// «Mostrar ao lado» on the page: the screen it came from comes back, with the item beside it.
pub fn collapse(s: &mut State, tx: &mut Tx) {
    if let Some(p) = s.panel.as_mut().filter(|p| p.as_page) {
        p.as_page = false;
        s.picker = None;
        tx.focus_when_shown(EXPAND, true);
    }
}

/// The item is shown as a page.
pub fn as_page(s: &State) -> bool {
    s.panel.as_ref().is_some_and(|p| p.as_page)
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
        p.editing = None;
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
        Some(page) => {
            // Replaced while the field was open: the text stays, and «Salvar» cannot save it.
            if let Some(e) = &mut p.editing
                && page.line.standing != Standing::Current
            {
                e.replaced = true;
            }
            p.page = Some(page);
        }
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
    if a == ItemAction::Edit {
        p.error = None;
        // `TextEdit::new` leaves the caret at the end.
        p.editing = Some(Editing {
            field: TextEdit::new(page.line.claim.text.clone()),
            asked: None,
            failed: false,
            replaced: false,
        });
        tx.focus_when_shown(EDIT_FIELD, false);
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
    strip(s).is_some_and(|m| m.what == Took::Completion)
}

/// The 8 s after an action on the item shown (completed, moved, edited or deleted): the strip at
/// the foot says so, with «Desfazer».
pub fn strip(s: &State) -> Option<&Moved> {
    let p = s.panel.as_ref()?;
    s.moved.as_ref().filter(|m| m.now == p.id)
}

/// The strip's «Desfazer» (or `Ctrl Z`): the completion reopens, the deleted item is restored, and
/// a move or an edit is taken back, the panel going back to the item as it was.
pub fn undo_strip(s: &mut State, tx: &mut Tx) {
    let Some(m) = strip(s).cloned() else {
        return;
    };
    match m.what {
        Took::Completion => act(s, tx, ItemAction::Reopen),
        Took::Delete => act(s, tx, ItemAction::Redo),
        Took::Move | Took::Edit => {
            let Some(pg) = s.panel.as_ref().and_then(|p| p.page.as_ref()) else {
                return;
            };
            let message = pg.line.claim.message;
            // The projects it goes back to, by their names in the sidebar (the notes box is not
            // one).
            let to: Vec<String> = ibid_core::item_page::moved_from(&pg.line)
                .map(|c| {
                    c.entities
                        .iter()
                        .filter_map(|e| s.chat.shell.projects.iter().find(|r| r.id == *e))
                        .map(|r| r.name.clone())
                        .collect()
                })
                .unwrap_or_default();
            crate::screens::picker::undo(s, message, m.now);
            s.moved = None;
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            let tr = T(s.lang);
            let said = if m.what == Took::Edit {
                tr.step_reopened(crate::i18n::Reopened::Edit).to_owned()
            } else {
                tr.move_undone_to(&to)
            };
            tx.announce(said, LiveRegion::Polite);
            follow(s, m.was, None);
            tx.focus_when_shown(KEY, false);
        }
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
    // Another item's 8 s (a move from the chat) is not cut short by this one.
    let free = s
        .moved
        .as_ref()
        .is_none_or(|m| m.now == id && !matches!(m.what, Took::Move | Took::Edit));
    let window = |what| {
        free.then_some(Moved {
            was: id,
            now: id,
            until: clock + UNDO_FOR,
            what,
        })
    };
    match a {
        ItemAction::Complete if free => {
            s.moved = window(Took::Completion);
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            // The ring only for who is on the keyboard: after a click the button takes the focus quietly.
            tx.focus_when_shown(STRIP_UNDO, tx.focus_visible());
        }
        // «Excluir»: the item stays shown, deleted, with 8 s to take it back.
        ItemAction::Undo if free => {
            s.moved = window(Took::Delete);
            s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
            // The ring only for who is on the keyboard: after a click the button takes the focus quietly.
            tx.focus_when_shown(STRIP_UNDO, tx.focus_visible());
        }
        ItemAction::Reopen => {
            s.moved
                .take_if(|m| m.what == Took::Completion && m.now == id);
        }
        ItemAction::Redo => {
            s.moved.take_if(|m| m.what == Took::Delete && m.now == id);
        }
        _ => {}
    }
    if let Some(k) = kind {
        tx.announce(crate::view::item::said_done(&tr, a, k), LiveRegion::Polite);
    }
    ask(s);
    true
}

/// The edit's field is open in the panel.
pub fn editing(s: &State) -> bool {
    s.panel.as_ref().is_some_and(|p| p.editing.is_some())
}

/// «Salvar» can save: a request is not on its way, the item is still in effect and the trimmed
/// text is neither empty nor the item's own.
pub fn can_save(p: &ItemPanel) -> bool {
    let (Some(e), Some(page)) = (&p.editing, &p.page) else {
        return false;
    };
    let text = e.field.text.trim();
    e.asked.is_none() && !e.replaced && !text.is_empty() && text != page.line.claim.text.trim()
}

/// «Salvar» (or `Ctrl ↵`): asks the worker for the new text, once.
pub fn save_edit(s: &mut State) {
    let State { panel, worker, .. } = s;
    let (Some(p), Some(w)) = (panel.as_mut(), worker.as_ref()) else {
        return;
    };
    if !can_save(p) {
        return;
    }
    let Some(e) = &mut p.editing else {
        return;
    };
    let job = Job::Edit {
        claim: p.id,
        text: e.field.text.clone(),
    };
    if let Ok(seq) = w.send(job) {
        e.asked = Some(seq);
        e.failed = false;
    }
}

/// «Cancelar» (or `Esc`): the field closes without saving and the focus goes back to «Editar».
/// While the save is on its way, nothing (like the disabled «Cancelar»): the reply decides.
pub fn cancel_edit(s: &mut State, tx: &mut Tx) {
    if let Some(p) = &mut s.panel
        && p.editing.as_ref().is_some_and(|e| e.asked.is_none())
        && p.editing.take().is_some()
    {
        tx.focus_when_shown(action_key(ItemAction::Edit), true);
    }
}

/// The new text was saved: the 8 s «Desfazer» starts and the screen reader hears it; a
/// panel still showing the item follows the new one. Every reply is a save the person made, so it
/// is never silent, even when the panel moved on.
pub fn edited(s: &mut State, tx: &mut Tx, _seq: Seq, was: ClaimId, now: ClaimId) {
    let shown = s.panel.as_ref().is_some_and(|p| p.id == was);
    s.moved = Some(Moved {
        was,
        now,
        until: tx.clock() + UNDO_FOR,
        what: Took::Edit,
    });
    s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
    tx.announce(T(s.lang).item_edited(), LiveRegion::Polite);
    if shown {
        follow(s, now, None);
        tx.focus_when_shown(action_key(ItemAction::Edit), true);
    }
}

/// The save request `seq` failed; says whether it was the panel's. The text stays in the field:
/// the panel says it was not saved, or that the item was replaced meanwhile.
fn edit_failed(s: &mut State, tx: &mut Tx, seq: Seq, e: &JobError) -> bool {
    let tr = T(s.lang);
    let Some(p) = s.panel.as_mut() else {
        return false;
    };
    let Some(ed) = p.editing.as_mut().filter(|ed| ed.asked == Some(seq)) else {
        return false;
    };
    ed.asked = None;
    let said = if matches!(e, JobError::Edit(EditError::NotCurrent)) {
        ed.replaced = true;
        tr.no_longer_holds_while_editing().to_owned()
    } else {
        ed.failed = true;
        format!("{} {}", tr.edit_not_saved(), tr.text_still_here())
    };
    tx.announce(said, LiveRegion::Assertive);
    ask(s);
    true
}

/// Action request `seq` failed; says whether it was the panel's. The item stays as it was: the
/// panel says why and reads the item again (it may have been changed by another note).
pub fn failed(s: &mut State, tx: &mut Tx, seq: Seq, e: &JobError) -> bool {
    if edit_failed(s, tx, seq, e) {
        return true;
    }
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
        s.moved
            .take_if(|m| matches!(m.what, Took::Completion | Took::Delete));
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
    // `Ctrl ↵` in the edit's field saves the new text.
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    if ev.key == Key::Enter && ctrl && !ev.mods.alt && !ev.mods.shift && editing(s) {
        if tx.focused() != Some(EDIT_FIELD) {
            return false;
        }
        save_edit(s);
        return true;
    }
    // `Ctrl Z` within the 8 s after an action on the item takes it back.
    if ev.is_command('z') && !ev.mods.shift && !ev.mods.alt && strip(s).is_some() {
        if tx.text_focused() {
            return false;
        }
        undo_strip(s, tx);
        return true;
    }
    // As a page, the list it came from is not in view: the arrows do not walk it.
    if s.panel.is_none() || as_page(s) || !ev.mods.is_empty() || tx.text_focused() {
        return false;
    }
    if !matches!(ev.key, Key::Up | Key::Down) {
        return false;
    }
    let id = s.panel.as_ref().map(|p| p.id);
    let Some((all, selected)) = project::list_of(&mut s.screen) else {
        return false;
    };
    let items: Vec<RowKey> = all
        .into_iter()
        .filter(|r| matches!(r, RowKey::Item(_)))
        .collect();
    let from = id.map(RowKey::Item).filter(|r| items.contains(r));
    let Some(next) = project::step(
        &items,
        from.as_ref().or(selected.as_ref()),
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
        project::choose(selected, tx, next);
    } else {
        *selected = Some(next);
        tx.scroll_into_view(key.clone());
    }
    follow(s, next_id, Some(key));
    true
}
