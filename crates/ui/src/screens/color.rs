//! The colour of a project's icon (board `projeto/03`): the popover that chooses it, opened from
//! the icon button on the project page or with Shift F10 (or the Menu key) on a sidebar row, and
//! the requests that save it.

use std::collections::BTreeMap;

use ibid_core::ids::EntityId;
use ibid_core::model::{ProjectColor, Rgb};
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

#[derive(Debug, Clone, PartialEq)]
pub struct ColorPopover {
    pub project: EntityId,
    pub from: ColorFrom,
    /// The swatch with the focus: its name shows under the swatches.
    pub focus: ProjectColor,
    /// The focus is on «Outra cor…», the last target of the swatches' row.
    pub on_other: bool,
    /// «Outra cor…» open: the area, the hue strip and the hex field.
    pub custom: Option<Custom>,
}

/// The colour being made in «Outra cor…», in hue (0–360), saturation and lightness (0–1), and the
/// hex field (its text may not be a colour yet).
#[derive(Debug, Clone, PartialEq)]
pub struct Custom {
    pub h: f32,
    pub s: f32,
    pub l: f32,
    pub hex: rune::TextEdit,
    /// The field's text is not a colour: «Aplicar» is off and the field says why.
    pub bad: bool,
}

impl Custom {
    pub fn from_color(c: Rgb) -> Self {
        let (h, s, l) = c.hsl();
        Self {
            h,
            s,
            l,
            hex: rune::TextEdit::new(c.hex_text()),
            bad: false,
        }
    }

    /// The colour as the area and the strip say it.
    pub fn color(&self) -> Rgb {
        Rgb::from_hsl(self.h, self.s, self.l)
    }

    /// The area or the strip moved: the field shows the new colour.
    fn moved(&mut self) {
        self.hex = rune::TextEdit::new(self.color().hex_text());
        self.bad = false;
    }
}

/// Where «Outra cor…» starts when the project has no colour of its own yet.
const FIRST_CUSTOM: Rgb = Rgb::new(0x3A, 0x7B, 0xD5);

/// The keys of the parts of «Outra cor…».
pub const AREA: &str = "colors-area";
pub const HUE: &str = "colors-hue";
pub const HEX: &str = "colors-hex";

#[derive(Debug, Default)]
pub struct Colors {
    pub open: Option<ColorPopover>,
    /// The colours asked to be saved and still unanswered.
    pub asks: BTreeMap<Seq, (EntityId, ProjectColor)>,
    /// Colours saved that no sidebar read has shown yet: a read that started before the save
    /// (on another thread) and arrives after it must not bring the old colour back.
    pub saved: BTreeMap<EntityId, ProjectColor>,
    /// The last colour of the person's own applied in this window: the tenth swatch (before any,
    /// the stored one, `Shell::last_custom`).
    pub last_custom: Option<Rgb>,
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
            on_other: false,
            custom: None,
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

/// The arrows moved the focus to another swatch (`None`: to «Outra cor…»).
pub fn focused(s: &mut State, c: Option<ProjectColor>) {
    if let Some(p) = &mut s.colors.open {
        p.on_other = c.is_none();
        if let Some(c) = c {
            p.focus = c;
        }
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

/// The colour of the person's own the tenth swatch shows: the project's, or the last applied.
pub fn tenth(s: &State, project: EntityId) -> Option<Rgb> {
    match row_of(s, project).map(|r| r.color) {
        Some(ProjectColor::Custom(c)) => Some(c),
        _ => s.colors.last_custom.or(s.chat.shell.last_custom),
    }
}

/// «Outra cor…»: the popover grows (same width) with the area, the strip and the hex field,
/// starting from the project's own colour, the last one applied or a blue.
pub fn expand(s: &mut State, tx: &mut Tx) {
    let Some(project) = s.colors.open.as_ref().map(|p| p.project) else {
        return;
    };
    let start = tenth(s, project).unwrap_or(FIRST_CUSTOM);
    if let Some(p) = &mut s.colors.open {
        p.custom = Some(Custom::from_color(start));
    }
    tx.focus_when_shown(AREA, tx.focus_visible());
}

/// Esc in «Outra cor…»: back to the swatches (a second Esc closes).
pub fn collapse(s: &mut State, tx: &mut Tx) {
    if let Some(p) = &mut s.colors.open {
        p.custom = None;
        p.on_other = true;
        tx.focus_when_shown("colors-other", tx.focus_visible());
    }
}

fn with_custom(s: &mut State, f: impl FnOnce(&mut Custom)) {
    if let Some(c) = s.colors.open.as_mut().and_then(|p| p.custom.as_mut()) {
        f(c);
    }
}

/// A press or drag on the area at `x`, `y` of its `w` × `h`: saturation across, lightness down.
pub fn area_at(s: &mut State, x: f32, y: f32, w: f32, h: f32) {
    with_custom(s, |c| {
        c.s = (x / w).clamp(0.0, 1.0);
        c.l = 1.0 - (y / h).clamp(0.0, 1.0);
        c.moved();
    });
}

/// A press or drag on the hue strip at `x` of its `w`.
pub fn hue_at(s: &mut State, x: f32, w: f32) {
    with_custom(s, |c| {
        c.h = (x / w).clamp(0.0, 1.0) * 360.0;
        c.moved();
    });
}

/// The arrows on the area (`ds`, `dl`) or the strip (`dh`), in steps of 1 % (Shift: 10 %).
pub fn nudge(s: &mut State, ds: f32, dl: f32, dh: f32, big: bool) {
    let step = if big { 0.1 } else { 0.01 };
    with_custom(s, |c| {
        c.s = (c.s + ds * step).clamp(0.0, 1.0);
        c.l = (c.l + dl * step).clamp(0.0, 1.0);
        c.h = (c.h + dh * step * 360.0).clamp(0.0, 360.0);
        c.moved();
    });
}

/// The hex field changed: a colour moves the area and the strip; anything else turns «Aplicar»
/// off until it is one.
pub fn hex_edited(s: &mut State) {
    with_custom(s, |c| match Rgb::parse(&c.hex.text) {
        Ok(found) => {
            let (h, sat, l) = found.hsl();
            (c.h, c.s, c.l, c.bad) = (h, sat, l, false);
        }
        Err(_) => c.bad = true,
    });
}

/// «Aplicar» or ↵: the colour exactly as made, saved like a swatch; it becomes the tenth swatch.
pub fn apply(s: &mut State) {
    let Some(c) = s.colors.open.as_ref().and_then(|p| p.custom.as_ref()) else {
        return;
    };
    if c.bad {
        return;
    }
    let made = c.color();
    // The field's exact text wins over the rounding of the area: #3A7BD5 stays #3A7BD5.
    let made = Rgb::parse(&c.hex.text).unwrap_or(made);
    s.colors.last_custom = Some(made);
    choose(s, ProjectColor::Custom(made));
}

/// The popover's keys while «Outra cor…» is open: Esc goes back to the swatches; ↵ applies from
/// the area, the strip or the field; the arrows move the area (1 %, Shift 10 %) and the strip.
pub fn on_key(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::Key;
    if s.colors.open.as_ref().is_none_or(|p| p.custom.is_none()) {
        return false;
    }
    let at = tx.focused().map(str::to_owned);
    let big = ev.mods.shift;
    match (&ev.key, at.as_deref()) {
        (Key::Escape, _) => collapse(s, tx),
        (Key::Enter, Some(AREA | HUE | HEX)) => apply(s),
        (Key::Left, Some(AREA)) => nudge(s, -1.0, 0.0, 0.0, big),
        (Key::Right, Some(AREA)) => nudge(s, 1.0, 0.0, 0.0, big),
        (Key::Up, Some(AREA)) => nudge(s, 0.0, 1.0, 0.0, big),
        (Key::Down, Some(AREA)) => nudge(s, 0.0, -1.0, 0.0, big),
        (Key::Left | Key::Down, Some(HUE)) => nudge(s, 0.0, 0.0, -1.0, big),
        (Key::Right | Key::Up, Some(HUE)) => nudge(s, 0.0, 0.0, 1.0, big),
        _ => return false,
    }
    true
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
    // (not «Não salva»: the note is still in the field).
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
