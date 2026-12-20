//! `.width-handle`: the two edges of the content column the person drags. Each is an 8 hit area
//! just outside the column (inside the 24 padding, so it takes no click from a row or a scroll
//! bar), with a 1 dashed line in the divider colour on the column's edge, shown only under the
//! pointer, with keyboard focus, or while dragging. The keyboard has one stop, the right edge: the
//! two edges move together, so a second stop (and a second separator for the screen reader) would
//! only repeat it.

use rune::{Cursor, Drag, El, KeyEvent, Orientation, Tx, el, row};

use crate::i18n::T;
use crate::screens::width::{LEFT, RIGHT, commit, content, drag, reset, step};
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space};

/// Nothing to drag: settings keep their own column; under the viewer, a dialog, the search, the
/// project list or the sidebar or item panel open on top, the edges are inert.
fn shown(s: &State, narrow: bool) -> bool {
    let chat = &s.chat;
    !matches!(s.screen, Screen::Settings(_))
        && s.viewer.is_none()
        && s.palette.is_none()
        && s.picker.is_none()
        && s.new_project.is_none()
        && chat.stream.purge.is_none()
        && !(narrow && chat.shell.drawer)
        && !(narrow && s.panel.as_ref().is_some_and(|p| !p.as_page))
        // Under the item as a page the field takes the page's edges: no reading column to size.
        && !crate::screens::item::as_page(s)
}

/// The layer over the content area (`room` wide less the padding), with the handles at the column's
/// edges: laid out by the same centring as the column, so they follow it while it moves.
pub(crate) fn handles(s: &State, t: &Theme, tr: &T, room: f32, narrow: bool) -> Option<El> {
    if !shown(s, narrow) || room < size::CONTENT_MIN {
        return None;
    }
    let now = content(&s.chat.shell).min(room);
    let dragging = s.chat.shell.width_drag.is_some();
    let handle = |key: &'static str, grows: f32| {
        let line = el()
            .key(format!("{key}-line"))
            .w(size::STROKE)
            .h_full()
            .border(size::STROKE, t.divider)
            .border_dash(space::S4, space::S4)
            // The keyboard focus is this line, solid in the focus colour, not a ring round the handle.
            .focus_ring_for(key, size::STROKE, 0.0, t.focus)
            .group_opacity(if dragging { 1.0 } else { 0.0 }, 1.0)
            .a11y_hidden();
        let side = row().key(key).w(size::WIDTH_HANDLE).h_full();
        // The line on the column's edge: the end of the left handle, the start of the right one.
        let side = if grows < 0.0 {
            side.justify_end()
        } else {
            side
        };
        let side = side
            .child(line)
            .hover_group()
            .cursor(Cursor::ResizeEw)
            .on_drag(move |s: &mut State, d: &mut Drag, _: &mut Tx| drag(s, d, grows, room))
            .on_double_press(reset);
        if grows < 0.0 {
            return side.focusable(false).a11y_hidden();
        }
        side.role("separator")
            .orientation(Orientation::Vertical)
            .label(tr.content_width())
            .range_value(
                f64::from(now),
                f64::from(size::CONTENT_MIN),
                f64::from(room),
            )
            .focusable(true)
            .no_focus_ring()
            .on_focus_lost(|s: &mut State, _: &mut Tx| commit(s))
            .on_key_up(|s: &mut State, _: &KeyEvent, _: &mut Tx| {
                commit(s);
                false
            })
            .on_step(move |s: &mut State, n: i32, _: &mut Tx| step(s, n, room))
            .on_step_limit(|s: &mut State, to_max: bool, _: &mut Tx| {
                if !to_max {
                    reset(s);
                }
            })
    };
    Some(
        row()
            .key("width-handles")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .px(space::S24 - size::WIDTH_HANDLE)
            .justify_center()
            .child(handle(LEFT, -1.0))
            .child(el().grow(1.0).max_w(now))
            .child(handle(RIGHT, 1.0)),
    )
}
