//! The content column's width, one for every screen that has the column (the chat, the project
//! page, the item as a page; not the settings). The person drags either edge, or uses ← → on it,
//! and the column grows or shrinks on both sides, between `size::CONTENT_MIN` and what fits beside
//! the sidebar and the item panel. The width is saved when a drag ends, not on every frame; a
//! window narrower than it just uses what fits.

use rune::{Drag, Phase};

use crate::state::{Shell, State};
use crate::theme::{size, space};
use crate::worker::Job;

/// The handle on the column's left edge.
pub const LEFT: &str = "width-left";
/// The handle on the column's right edge.
pub const RIGHT: &str = "width-right";

/// The column's maximum width in force: the one dragged, or the default.
pub fn content(shell: &Shell) -> f32 {
    shell.content_width.unwrap_or(size::CONTENT)
}

/// `w` between the minimum and what fits (`room`), in whole points.
fn clamp(w: f32, room: f32) -> f32 {
    w.min(room).max(size::CONTENT_MIN).round()
}

/// The default is stored as no width: a new default in a later version reaches whoever never
/// dragged.
fn set(s: &mut State, w: f32) {
    s.chat.shell.content_width = (w != size::CONTENT).then_some(w);
}

/// Saves the width if it differs from `before`.
fn save_if_changed(s: &mut State, before: Option<f32>) {
    let now = s.chat.shell.content_width;
    if now == before {
        return;
    }
    let sent = s
        .worker
        .as_ref()
        .and_then(|w| w.send(Job::SaveContentWidth(now.map(|w| w as u32))).ok());
    if let Some(seq) = sent {
        s.chat.shell.content_width_asked = Some(seq);
    }
}

/// A drag on an edge: `grows` is +1 on the right edge and -1 on the left, so moving away from the
/// column widens it by twice the travel (it stays centred).
pub fn drag(s: &mut State, d: &mut Drag, grows: f32, room: f32) {
    match d.phase {
        Phase::Down => {
            commit(s);
            // From what is drawn: a width wider than the window starts where it shows.
            d.data = content(&s.chat.shell).min(room);
            s.chat.shell.width_drag = Some(s.chat.shell.content_width);
        }
        Phase::Move => set(s, clamp(d.data + 2.0 * grows * d.dx, room)),
        Phase::Up => {
            let Some(before) = s.chat.shell.width_drag.take() else {
                return;
            };
            if d.cancelled() {
                s.chat.shell.content_width = before;
            } else {
                save_if_changed(s, before);
            }
        }
    }
}

/// ← → on a handle (or a screen reader's step): 16 points a step. Like a drag, the steps are
/// saved once, when the key is released or the focus leaves (`commit`).
pub fn step(s: &mut State, steps: i32, room: f32) {
    let from = content(&s.chat.shell).min(room);
    let now = s.chat.shell.content_width;
    s.chat.shell.width_drag.get_or_insert(now);
    set(s, clamp(from + space::S16 * steps as f32, room));
}

/// Saves what the steps (and only they) changed since the last save.
pub fn commit(s: &mut State) {
    if let Some(before) = s.chat.shell.width_drag.take() {
        save_if_changed(s, before);
    }
}

/// A double click on a handle, Home on it, or «Restaurar o padrão» in Configurações › Aparência.
pub fn reset(s: &mut State) {
    let before = s
        .chat
        .shell
        .width_drag
        .take()
        .unwrap_or(s.chat.shell.content_width);
    s.chat.shell.content_width = None;
    save_if_changed(s, before);
}

/// The room the column has in a window `window` wide: less the sidebar (when shown in place), the
/// item panel beside the page, and the 24 on each side.
pub fn room(s: &State, window: f32) -> f32 {
    let sidebar = if s.sidebar_out(window) {
        0.0
    } else {
        size::SIDEBAR
    };
    let panel = if !s.narrow(window) && s.panel.as_ref().is_some_and(|p| !p.as_page) {
        size::PANEL
    } else {
        0.0
    };
    window - sidebar - panel - 2.0 * space::S24
}
