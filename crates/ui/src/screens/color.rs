//! The colour of a project's icon (board `projeto/03`): the popover that chooses it, opened from
//! the icon button on the project page or with Shift F10 (or the Menu key) on a sidebar row, and
//! the requests that save it.

use std::collections::BTreeMap;

use ibid_core::ids::EntityId;
use ibid_core::model::ProjectColor;
use ibid_core::usecases::SidebarRow;
use rune::{LiveRegion, Tx};

use crate::i18n::T;
use crate::state::State;
use crate::worker::{Job, Seq};

/// Where the popover was opened from: it hangs from that icon, and focus goes back there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFrom {
    /// The icon button on the project page.
    Head,
    /// The project's row in the sidebar.
    Row,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorPopover {
    pub project: EntityId,
    pub from: ColorFrom,
    /// The swatch with the focus: its name shows under the swatches.
    pub focus: ProjectColor,
}

#[derive(Debug, Default)]
pub struct Colors {
    pub open: Option<ColorPopover>,
    /// The colours asked to be saved and still unanswered.
    pub asks: BTreeMap<Seq, (EntityId, ProjectColor)>,
    /// Colours saved that no sidebar read has shown yet: a read that started before the save
    /// (on another thread) and arrives after it must not bring the old colour back.
    pub saved: BTreeMap<EntityId, ProjectColor>,
}

/// The key of the icon button on the project page.
pub const HEAD_BUTTON: &str = "page-icon-button";

/// The key of a project's row in the sidebar.
pub fn row_key(id: EntityId) -> String {
    format!("project-{}", id.0)
}

/// The key of the icon of a project's row in the sidebar.
pub fn row_icon_key(id: EntityId) -> String {
    format!("project-{}-icon", id.0)
}

/// The project's sidebar row: its name, kind of icon and colour.
pub fn row_of(s: &State, id: EntityId) -> Option<&SidebarRow> {
    s.chat.shell.projects.iter().find(|r| r.id == id)
}

pub fn is_open(s: &State) -> bool {
    s.colors.open.is_some()
}

/// Opens the popover for a project that is on screen, with the focus on its colour.
pub fn open(s: &mut State, project: EntityId, from: ColorFrom) {
    if !s.screen.live() {
        return;
    }
    if let Some(row) = row_of(s, project) {
        let focus = row.color;
        s.colors.open = Some(ColorPopover {
            project,
            from,
            focus,
        });
    }
}

/// A sidebar read arrived: a colour saved and not yet seen in a read stays; once a read shows it,
/// reads are taken as they come again. Projects no longer listed (merged) are forgotten.
// shortcut: a saved colour is held until a read shows it, so a change by another writer (another
// device, the command line) in between is hidden until the next read after that. No second writer
// changes colours today; upgrade to comparing the read's instant with the save's when one exists.
pub fn listed(s: &mut State, rows: &mut [SidebarRow]) {
    let saved = std::mem::take(&mut s.colors.saved);
    for (id, c) in saved {
        if let Some(row) = rows.iter_mut().find(|r| r.id == id)
            && std::mem::replace(&mut row.color, c) != c
        {
            s.colors.saved.insert(id, c);
        }
    }
}

/// Closes with no change; Rune returns the focus to where the popover was opened from.
pub fn close(s: &mut State) {
    s.colors.open = None;
}

/// The arrows moved the focus to another swatch.
pub fn focused(s: &mut State, c: ProjectColor) {
    if let Some(p) = &mut s.colors.open {
        p.focus = c;
    }
}

/// Enter or a click on a swatch: closes and saves at once. The colour in force (or one already
/// asked for) asks nothing: a double press writes one row.
pub fn choose(s: &mut State, c: ProjectColor) {
    let Some(p) = s.colors.open.take() else {
        return;
    };
    let current = row_of(s, p.project).map(|r| r.color);
    let pending = s
        .colors
        .asks
        .values()
        .rev()
        .find(|(id, _)| *id == p.project)
        .map(|(_, c)| *c);
    if pending.or(current) == Some(c) {
        return;
    }
    if let Some(Ok(seq)) = s
        .worker
        .as_ref()
        .map(|w| w.send(Job::ProjectColor(p.project, c)))
    {
        s.colors.asks.insert(seq, (p.project, c));
    }
}

/// Request `seq` saved the colour; says whether it was a colour request. The icon takes the colour
/// and the screen reader hears it. A project no longer on screen (merged) is dropped.
pub fn done(s: &mut State, tx: &mut Tx, seq: Seq) -> bool {
    let Some((project, c)) = s.colors.asks.remove(&seq) else {
        return false;
    };
    let tr = T(s.lang);
    if let Some(row) = s.chat.shell.projects.iter_mut().find(|r| r.id == project) {
        row.color = c;
        s.colors.saved.insert(project, c);
        tx.announce(tr.color_said(&row.name, c), LiveRegion::Polite);
    }
    // A saved colour clears the refusal of another request, like any other finished request
    // (not «Não guardada»: the note is still in the field).
    s.chat
        .composer
        .send_error
        .take_if(|e| *e != crate::state::SendError::Note);
    true
}

/// Request `seq` was refused by the database; the old colour stays. Only forgets the request: the
/// failure goes on to the field's line and its announcement, like any other refused request.
pub fn failed(s: &mut State, seq: Seq) {
    s.colors.asks.remove(&seq);
}
