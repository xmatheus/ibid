//! `.history-bar` (board `chat/13`): the chat's scroll bar over the whole history. At rest a thin
//! thumb; under the pointer it widens on a faint track and the month marks show in the margin; while
//! dragging, a bubble with the date and that day's count follows the thumb. Not a tab stop and
//! hidden from the screen reader: Page Up/Down, Home/End and Ctrl K already move through the chat.

use rune::{El, col, el, row, text};

use crate::i18n::T;
use crate::screens::history::{Geom, INSET, dragged, thumb_len, thumb_y};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};

/// Drawn over the chat pane's right edge, outside the stream's memo: hovering and dragging redraw
/// only this. `narrow`: no margin beside the column, so no marks (the bubble still shows).
/// `stream` is the stream's rect as last laid out: before the first scroll report, the bar is drawn
/// from it, at the end of the history, where the chat opens.
pub fn view(s: &State, t: &Theme, tr: &T, narrow: bool, stream_rect: Option<[f32; 4]>) -> Vec<El> {
    let stream = &s.chat.stream;
    let bar = &stream.bar;
    let reported = bar.geom.track > 0.0;
    let g = match stream_rect {
        Some(r) if !reported => Geom::of_stream(r),
        _ => bar.geom,
    };
    // Before the report: a history longer than the loaded page surely overflows.
    let shown = if reported {
        bar.shown
    } else {
        stream.more_above
    };
    if !shown || g.track <= 0.0 {
        return vec![];
    }
    let wide = bar.hover || bar.drag.is_some();
    let (share, track, width) = (g.share, g.track, g.width);
    let len = g.len();
    let room = g.room();
    let fill = if wide { t.text_muted } else { t.border_hover };
    // While dragging the thumb is where the pointer took it; otherwise it follows the scroll.
    let dragged_y = bar.drag.map(|f| f * room);
    let thumb = match dragged_y {
        Some(y) => el()
            .pin(None, Some(y), Some(space::S4), None)
            .w(size::BAR_THUMB_WIDE)
            .h(len),
        None if reported => el().absolute(0.0, 0.0).live_rect(&bar.thumb),
        None => el()
            .pin(None, Some(room), Some(space::S4), None)
            .w(if wide {
                size::BAR_THUMB_WIDE
            } else {
                size::BAR_THUMB
            })
            .h(len),
    }
    .key("history-thumb")
    .radius(radius::SM)
    .fill(fill);
    let mut strip = col()
        .key("history-bar")
        .pin(None, Some(INSET), Some(space::S4), Some(INSET))
        .w(size::BAR_STRIP)
        .radius(radius::LG)
        .a11y_hidden()
        .wheel_scrolls("stream")
        .on_hover_change(|s: &mut State, inside: bool, _: &mut rune::Tx| {
            s.chat.stream.bar.set_hover(inside);
        })
        .on_drag(crate::screens::history::drag)
        .child(thumb);
    if wide {
        strip = strip.fill(t.tint_hover);
    }
    let mut layers = vec![strip];
    // The marks only beside the column, never over a note.
    let margin = (width - crate::screens::width::content(&s.chat.shell).min(width)) / 2.0;
    if wide && !narrow && margin >= size::BAR_MARKS && track > 0.0 {
        layers.push(marks(s, t, tr, share, track));
    }
    if let (Some(y), Some(p)) = (dragged_y, dragged(stream, g)) {
        layers.push(
            col()
                .key("history-bubble")
                .pin(
                    None,
                    Some((INSET + y + len / 2.0 - BUBBLE_H / 2.0).max(0.0)),
                    Some(space::S32),
                    None,
                )
                .px(space::S8)
                .py(space::S4)
                .fill(t.fill_2)
                .border(size::STROKE, t.border)
                .radius(radius::MD)
                .shadow(shadow::Y, shadow::BLUR, t.shadow)
                .child(
                    text(tr.long_date(p.day))
                        .key("history-day")
                        .font(type_::SMALL)
                        .color(t.text),
                )
                .child(
                    text(tr.notes_that_day(p.notes))
                        .key("history-count")
                        .font(type_::HINT)
                        .color(t.text_muted),
                ),
        );
    }
    layers
}

/// The bubble's height: two lines and its padding, to centre it on the thumb.
const BUBBLE_H: f32 = 20.0 + 16.0 + 2.0 * space::S4 + 2.0 * size::STROKE;

/// The month (or year) marks and «hoje», each at the thumb's middle for the note it names.
fn marks(s: &State, t: &Theme, tr: &T, share: f32, track: f32) -> El {
    let stream = &s.chat.stream;
    let today = s
        .chat
        .shell
        .now
        .with_timezone(&s.chat.shell.tz)
        .date_naive();
    let len = thumb_len(share, track);
    let gap = type_::GROUP.line_height / track;
    let ticks = ibid_core::history::ticks(&stream.days, today, MAX_MARKS, gap);
    col()
        .key("history-marks")
        .pin(
            None,
            Some(INSET),
            Some(space::S4 + size::BAR_STRIP),
            Some(INSET),
        )
        .w(size::BAR_MARKS)
        .children(ticks.into_iter().map(|tick| {
            let y = thumb_y(tick.at, share, track) + len / 2.0;
            row()
                .key(format!("history-mark-{}", tick.at.to_bits()))
                .pin(
                    None,
                    Some(y - type_::GROUP.line_height / 2.0),
                    Some(0.0),
                    None,
                )
                .items_center()
                .gap(space::S4)
                .child(
                    text(tr.bar_mark(tick.mark))
                        .font(type_::GROUP)
                        .color(t.text_muted),
                )
                .child(el().w(space::S4).h(size::STROKE).fill(t.border_hover))
        }))
}

/// At most this many marks, «hoje» included.
const MAX_MARKS: usize = 8;
