//! «Pendências»: the open tasks of every project by when they are due, and the open questions. The
//! same read gives the sidebar's number. It has no field: the notes are written in the chat.

use std::collections::{BTreeMap, BTreeSet};

use ibid_core::ids::MessageId;
use ibid_core::model::ClaimKind;
use ibid_core::project_page::SECTION_FIRST;
use ibid_core::state::Standing;
use ibid_core::usecases::{TodoGroup, TodoSection, TodoWant, todo_due};
use rune::{Key, KeyEvent, Tx};

use super::project::{RowKey, choose, step};
use crate::state::{Screen, State};
use crate::worker::{Job, Seq};

#[derive(Default)]
pub struct TodoScreen {
    /// What the worker read; `None` before it arrives.
    pub sections: Option<Vec<TodoSection>>,
    /// The page's request still without an answer.
    pub asked: Option<Seq>,
    pub failed: bool,
    pub closed: BTreeSet<TodoGroup>,
    /// Rows of each group beyond the first ones.
    pub more: BTreeMap<TodoGroup, usize>,
    pub selected: Option<RowKey>,
    /// The note whose question is open under its item.
    pub answering: Option<MessageId>,
}

impl TodoScreen {
    /// How many of the group's rows show: those asked for and already read.
    pub fn visible(&self, s: &TodoSection) -> usize {
        if self.closed.contains(&s.group) {
            return 0;
        }
        let asked = SECTION_FIRST + self.more.get(&s.group).copied().unwrap_or(0);
        asked.min(s.rows.len())
    }
}

/// The group in the keys of its pieces: `todo-<group>-…`.
pub fn group_key(g: TodoGroup) -> &'static str {
    match g {
        TodoGroup::Overdue => "overdue",
        TodoGroup::Today => "today",
        TodoGroup::Week => "week",
        TodoGroup::Later => "later",
        TodoGroup::NoDue => "no-due",
        TodoGroup::Questions => "questions",
    }
}

fn open(s: &mut State) -> Option<&mut TodoScreen> {
    match &mut s.screen {
        Screen::Todo(p) => Some(p),
        _ => None,
    }
}

/// Every row in view, top to bottom, the group heads among them.
pub fn rows(p: &TodoScreen) -> Vec<RowKey> {
    let mut out = Vec::new();
    for s in p.sections.iter().flatten() {
        out.push(RowKey::TodoHead(s.group));
        let seen = &s.rows[..p.visible(s)];
        out.extend(seen.iter().map(|l| RowKey::Item(l.claim.id)));
    }
    out
}

/// Reads again: for the sidebar's number (on start, when the sidebar or the day changes) and, with
/// the page open, for its rows. Without a worker (scenes), nothing.
pub fn ask(s: &mut State) {
    let shell = &s.chat.shell;
    let counts = TodoWant::counts(shell.now.with_timezone(&shell.tz).date_naive());
    let want = match &s.screen {
        Screen::Todo(p) => TodoWant {
            closed: p.closed.clone(),
            more: p.more.clone(),
            ..counts
        },
        _ => counts,
    };
    let Some(Ok(seq)) = s.worker.as_ref().map(|w| w.send(Job::Todo(want))) else {
        return;
    };
    if let Some(p) = open(s) {
        p.asked = Some(seq);
        p.failed = false;
    }
}

/// The answer to request `seq` (`None`: the database did not answer): the number always (the worker
/// answers in order); the rows only if it is the open page's last request.
pub fn landed(s: &mut State, seq: Seq, read: Option<Vec<TodoSection>>) {
    if let Some(all) = &read {
        s.chat.shell.todo = todo_due(all);
    }
    if let Some(p) = open(s).filter(|p| p.asked == Some(seq)) {
        p.asked = None;
        p.failed = read.is_none();
        if read.is_some() {
            p.sections = read;
        }
    }
}

/// Closes (`closed`) or opens group `g`; an opened one has its rows read.
fn set_closed(s: &mut State, g: TodoGroup, closed: bool) {
    let Some(p) = open(s) else {
        return;
    };
    if closed {
        p.closed.insert(g);
        if p.selected.as_ref().is_some_and(|r| !rows(p).contains(r)) {
            p.selected = Some(RowKey::TodoHead(g));
        }
    } else if p.closed.remove(&g) {
        ask(s);
    }
}

pub fn toggle(s: &mut State, g: TodoGroup) {
    if let Some(closed) = open(s).map(|p| !p.closed.contains(&g)) {
        set_closed(s, g, closed);
    }
}

/// «Mostrar mais»: `add` more rows of group `g`.
pub fn show_more(s: &mut State, g: TodoGroup, add: usize) {
    if let Some(p) = open(s) {
        *p.more.entry(g).or_default() += add;
        ask(s);
    }
}

/// Enter or a click on a row: a head closes or opens; an item opens as chosen in Configurações.
pub fn enter(s: &mut State, tx: &mut Tx, row: RowKey) {
    let Some(p) = open(s) else {
        return;
    };
    let key = row.key();
    p.selected = Some(row.clone());
    match row {
        RowKey::TodoHead(g) => toggle(s, g),
        RowKey::Item(id) => crate::screens::item::open(s, tx, id, &key),
        _ => {}
    }
}

/// ↑ ↓, Enter, Space (completes the task) and ← → on a head, with the focus on a row or nowhere.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let c = &s.chat;
    if !ev.mods.is_empty()
        || c.shell.drawer
        || c.stream.purge.is_some()
        || s.projects.row_menu.is_some()
    {
        return false;
    }
    let Some(p) = open(s) else {
        return false;
    };
    let all = rows(p);
    let on_row = tx
        .focused()
        .and_then(|k| all.iter().find(|r| r.key() == k))
        .cloned();
    // On a control that is not a row (a link, the sidebar): the key is its own.
    if tx.focused().is_some() && on_row.is_none() {
        return false;
    }
    match (&ev.key, on_row) {
        (Key::Up | Key::Down, on_row) => {
            let from = on_row.or_else(|| p.selected.clone());
            let next = step(&all, from.as_ref(), ev.key == Key::Down);
            let moved = next.is_some();
            if let Some(next) = next {
                choose(&mut p.selected, tx, next);
            }
            moved
        }
        (Key::Enter, Some(row)) => {
            enter(s, tx, row);
            true
        }
        (Key::Text(k), Some(RowKey::Item(id))) if k == " " => {
            let task = p.sections.iter().flatten().flat_map(|s| &s.rows).any(|l| {
                l.claim.id == id
                    && l.claim.kind == ClaimKind::Task
                    && l.standing == Standing::Current
            });
            if task {
                crate::screens::complete::complete(s, id);
            }
            task
        }
        (Key::Left | Key::Right, Some(RowKey::TodoHead(g))) => {
            set_closed(s, g, ev.key == Key::Left);
            true
        }
        _ => false,
    }
}
