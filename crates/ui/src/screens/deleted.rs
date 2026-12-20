//! «Excluídos»: the notes and single items the person deleted, newest first, each with
//! «Restaurar» and, for a whole note, «Apagar definitivamente…» (the existing dialog). The same
//! read gives the sidebar's count.

use ibid_core::deleted::Deleted;
use ibid_core::item_page::ItemAction;
use rune::{Key, KeyEvent, Tx};

use crate::state::{Screen, State};
use crate::worker::{Job, Seq};

/// The list's key.
pub const LIST: &str = "deleted-rows";

#[derive(Default)]
pub struct DeletedScreen {
    /// What the worker read; `None` before it arrives.
    pub rows: Option<Vec<Deleted>>,
    /// The page's request still without an answer.
    pub asked: Option<Seq>,
    pub failed: bool,
    /// The chosen row's key.
    pub selected: Option<String>,
    /// The new name typed for an excluded project whose name another project took meanwhile.
    pub new_names: std::collections::HashMap<ibid_core::ids::EntityId, rune::TextEdit>,
}

/// The key of a row: `deleted-note-<uuid>` or `deleted-item-<uuid>`.
pub fn row_key(d: &Deleted) -> String {
    match d {
        Deleted::Note(n) => format!("deleted-note-{}", n.message.id.0),
        Deleted::Item(i) => format!("deleted-item-{}", i.line.claim.id.0),
        Deleted::Project(p) => format!("deleted-project-{}", p.project.id.0),
    }
}

fn open(s: &mut State) -> Option<&mut DeletedScreen> {
    match &mut s.screen {
        Screen::Deleted(p) => Some(p),
        _ => None,
    }
}

/// Reads the list again: for the sidebar's count (on start and whenever the sidebar changes) and,
/// with the page open, for its rows. Without a worker (scenes), nothing.
pub fn ask(s: &mut State) {
    let State {
        screen,
        worker,
        page_asks,
        ..
    } = s;
    let Some(w) = worker.as_ref() else {
        return;
    };
    let Ok(seq) = w.send(Job::Deleted) else {
        return;
    };
    if let Screen::Deleted(p) = screen {
        p.asked = Some(seq);
        p.failed = false;
        page_asks.insert(seq);
    }
}

/// The answer to request `seq`: the count always (the worker answers in order); the rows only if
/// it is the open page's last request.
pub fn landed(s: &mut State, seq: Seq, rows: Vec<Deleted>) {
    s.chat.shell.deleted = rows.len();
    if let Some(p) = open(s).filter(|p| p.asked == Some(seq)) {
        p.asked = None;
        p.failed = false;
        p.rows = Some(rows);
    }
}

/// Request `seq` failed; the page says so if it was its own.
pub fn failed(s: &mut State, seq: Seq) {
    if let Some(p) = open(s).filter(|p| p.asked == Some(seq)) {
        p.asked = None;
        p.failed = true;
    }
}

/// «Restaurar» of a row: the note's redo or the item's restore, through the chat's request of its
/// note (one at a time per note; its error shows on the row).
pub fn restore(s: &mut State, d: &Deleted) {
    let (message, job) = match d {
        Deleted::Project(p) => {
            crate::screens::project_acts::restore(s, p.project.id);
            return;
        }
        Deleted::Note(n) => (n.message.id, Job::Redo(n.message.id)),
        Deleted::Item(i) => (
            i.line.claim.message,
            Job::ItemAct(i.line.claim.id, ItemAction::Redo),
        ),
    };
    crate::view::message::act(s, message, job);
}

/// Enter on a row: the item opens (beside or as a page, as chosen); a note opens in the chat.
pub fn enter(s: &mut State, tx: &mut Tx, d: &Deleted) {
    match d {
        Deleted::Note(n) => crate::nav::go(s, tx, crate::nav::Dest::ChatAt(n.message.id)),
        Deleted::Item(i) => crate::screens::item::open(s, tx, i.line.claim.id, &row_key(d)),
        // Its items come back with it: nothing to open while it is excluded.
        Deleted::Project(_) => {}
    }
}

/// ↑ ↓ walk the rows and Enter opens the focused one; with the focus elsewhere, nothing.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !ev.mods.is_empty() || s.chat.stream.purge.is_some() || s.chat.stream.menu.is_some() {
        return false;
    }
    let Screen::Deleted(p) = &mut s.screen else {
        return false;
    };
    let Some(rows) = &p.rows else {
        return false;
    };
    let keys: Vec<String> = rows.iter().map(row_key).collect();
    let Some(at) = tx.focused().and_then(|k| keys.iter().position(|x| x == k)) else {
        return false;
    };
    match ev.key {
        Key::Up | Key::Down => {
            let next = if ev.key == Key::Down {
                (at + 1).min(keys.len() - 1)
            } else {
                at.saturating_sub(1)
            };
            p.selected = Some(keys[next].clone());
            tx.focus(keys[next].clone(), true);
            tx.scroll_into_view(keys[next].clone());
            true
        }
        Key::Enter => {
            let d = rows[at].clone();
            enter(s, tx, &d);
            true
        }
        _ => false,
    }
}

/// «Renomear e restaurar»: the name typed for the excluded project, then its restore.
pub fn rename_and_restore(s: &mut State, project: ibid_core::ids::EntityId) {
    let name = match &s.screen {
        Screen::Deleted(p) => p.new_names.get(&project).map(|f| f.text.trim().to_owned()),
        _ => None,
    };
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        crate::screens::project_acts::rename_and_restore(s, project, name);
    }
}
