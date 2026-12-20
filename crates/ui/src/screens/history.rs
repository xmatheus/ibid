//! The chat's scroll bar over the whole history (board `chat/20`): where the screen stands among
//! all the notes, not only the loaded pages. The thumb follows the scroll through live values (a
//! scroll rebuilds nothing); a drag shows the date under the thumb and jumps only when it is let
//! go, so the database is read once per jump, never per pixel.

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use ibid_core::history::{self, Point};
use rune::{Drag, Live, Phase, ScrollPos, Tx};

use crate::state::{State, Stream};
use crate::theme::size;
use crate::worker::Job;

/// The bar's own state: kept in the stream, outside what the stream's memo reads. The thumb's
/// place changes on every scroll frame and is a live value; the rest changes only when the window,
/// the loaded pages or the history change, and is drawn from here.
#[derive(Debug)]
pub struct Bar {
    /// The pointer is over the bar: it widens and the marks show.
    pub hover: bool,
    /// While dragging: where the thumb's top stands, from 0 to 1 of the room it runs in.
    pub drag: Option<f32>,
    /// The thumb `[x, y, w, h]` in the track, set from the stream's scroll.
    pub thumb: Live<[f32; 4]>,
    /// The history overflows the window: the bar shows.
    pub shown: bool,
    pub geom: Geom,
}

/// What the bar is drawn from, besides the thumb's place.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Geom {
    /// The share of every note in view (0 to 1).
    pub share: f32,
    /// The track's height and the stream's width, in points.
    pub track: f32,
    pub width: f32,
}

impl Geom {
    /// The thumb's height.
    pub fn len(&self) -> f32 {
        thumb_len(self.share, self.track)
    }

    /// How far the thumb's top can travel.
    pub fn room(&self) -> f32 {
        (self.track - self.len()).max(0.0)
    }

    /// The geometry before the first scroll report, from the stream's rect `[x, y, w, h]`.
    pub fn of_stream(rect: [f32; 4]) -> Self {
        Self {
            share: 0.0,
            track: (rect[3] - 2.0 * INSET).max(0.0),
            width: rect[2],
        }
    }
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            hover: false,
            drag: None,
            thumb: Live::new([0.0; 4]),
            shown: false,
            geom: Geom::default(),
        }
    }
}

impl Bar {
    /// Puts the thumb's top at `y`, `len` tall, against the track's right edge: 4 wide at rest and
    /// 8 under the pointer or while dragging.
    pub fn place_thumb(&self, y: f32, len: f32) {
        let w = if self.hover || self.drag.is_some() {
            size::BAR_THUMB_WIDE
        } else {
            size::BAR_THUMB
        };
        let x = size::BAR_STRIP - crate::theme::space::S4 - w;
        self.thumb.set([x, y, w, len]);
    }

    /// The pointer came over the bar or left it: the thumb widens or narrows where it is.
    pub fn set_hover(&mut self, inside: bool) {
        self.hover = inside;
        let [_, y, _, len] = self.thumb.get();
        self.place_thumb(y, len);
    }
}

/// The track runs this far inside the stream's top and bottom edges.
pub const INSET: f32 = crate::theme::space::S8;

/// Where the screen stands in the whole history from a scroll of the loaded cards: the top note's
/// place and the share of every note in view, both fractions of `total`. `None` when the whole
/// history is in view: there is no bar.
pub fn place(
    older: usize,
    loaded: usize,
    total: usize,
    offset: f32,
    max: f32,
    viewport: f32,
) -> Option<(f32, f32)> {
    let content = (max + viewport).max(1.0);
    let visible = (viewport / content).min(1.0) * loaded as f32;
    if total == 0 || visible >= total as f32 - 0.5 {
        return None;
    }
    let top = older as f32 + (offset / content).clamp(0.0, 1.0) * loaded as f32;
    Some(((top / total as f32).clamp(0.0, 1.0), visible / total as f32))
}

/// The thumb's height on a track `track` tall that shows `share` of the history.
pub fn thumb_len(share: f32, track: f32) -> f32 {
    (share * track).max(size::BAR_THUMB_MIN).min(track)
}

/// Where the thumb's top stands for a top note at `top`: the room left under the thumb holds the
/// notes from the first to the last screen.
pub fn thumb_y(top: f32, share: f32, track: f32) -> f32 {
    let room = (track - thumb_len(share, track)).max(0.0);
    let reach = (1.0 - share).max(f32::EPSILON);
    (top / reach).clamp(0.0, 1.0) * room
}

/// The other way: the top note for a thumb whose top stands at `y`.
pub fn top_at(y: f32, share: f32, track: f32) -> f32 {
    let room = (track - thumb_len(share, track)).max(f32::EPSILON);
    (y / room).clamp(0.0, 1.0) * (1.0 - share).max(0.0)
}

/// What a scroll report asks of the window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Followed {
    /// The bar's drawing changed (shown, size of the thumb, the window): redraw it.
    pub redraw: bool,
    /// The bottom of a page in the past is near: ask for the later messages.
    pub newer: bool,
}

/// The stream scrolled (or its content or size changed): the thumb follows in a live value; what
/// else the bar draws is kept here.
pub fn follow(stream: &mut Stream, pos: ScrollPos) -> Followed {
    let track = (pos.viewport[1] - 2.0 * INSET).max(0.0);
    let total = history::total(&stream.days);
    let placed = place(
        stream.older,
        stream.cards.len(),
        total,
        pos.offset[1],
        pos.max[1],
        pos.viewport[1],
    );
    let bar = &mut stream.bar;
    let (shown, share) = match placed {
        Some((top, share)) => {
            if bar.drag.is_none() {
                bar.place_thumb(thumb_y(top, share, track), thumb_len(share, track));
            }
            (true, share)
        }
        None => (false, bar.geom.share),
    };
    let g = Geom {
        share,
        track,
        width: pos.viewport[0],
    };
    let was = bar.geom;
    let redraw = shown != bar.shown
        || (g.share - was.share).abs() > 0.001
        || (g.track - was.track).abs() > 0.5
        || (g.width - was.width).abs() > 0.5;
    if redraw {
        bar.shown = shown;
        bar.geom = g;
    }
    // Only a scroll that moved asks: a page just jumped to reports once from where the old page
    // stood, before it goes to its top.
    let moved = pos.source != rune::ScrollSource::None;
    let newer = moved
        && stream.more_below
        && !stream.loading_newer
        && pos.max[1] - pos.offset[1] < NEAR_BOTTOM;
    Followed { redraw, newer }
}

/// At this distance from the bottom (in points) of a page in the past, the later messages are
/// asked for.
pub const NEAR_BOTTOM: f32 = 240.0;

/// The note under the thumb while dragging (for the bubble): its day and how many notes it has.
pub fn dragged(stream: &Stream, g: Geom) -> Option<Point> {
    let top = top_at(stream.bar.drag? * g.room(), g.share, g.track);
    history::point(&stream.days, top)
}

/// The day's first instant in the time zone `tz`.
pub fn day_start(day: NaiveDate, tz: FixedOffset) -> DateTime<Utc> {
    day.and_hms_opt(0, 0, 0)
        .and_then(|t| t.and_local_timezone(tz).single())
        .map(|t| t.to_utc())
        .unwrap_or_default()
}

/// A press or drag on the bar. On the thumb it carries it from where it was taken; elsewhere on the
/// track the thumb's middle comes under the pointer. Let go: the chat jumps to the day under the
/// thumb's top (the newest page at the bottom). Esc cancels.
pub fn drag(s: &mut State, d: &mut Drag, _: &mut Tx) {
    let stream = &mut s.chat.stream;
    let g = stream.bar.geom;
    let (share, track, len, room) = (g.share, g.track, g.len(), g.room());
    match d.phase {
        Phase::Down => {
            let [_, y, _, _] = stream.bar.thumb.get();
            // The grab offset inside the thumb.
            d.data = if (y..y + len).contains(&d.y) {
                d.y - y
            } else {
                len / 2.0
            };
        }
        Phase::Move => {}
        Phase::Up => {
            stream.bar.drag = None;
            if d.cancelled || d.escaped {
                return;
            }
            let y = (d.y - d.data).clamp(0.0, room);
            // The thumb stays where it was let go until the page arrives and the stream scrolls.
            stream.bar.place_thumb(y, len);
            let at = if y >= room - 0.5 {
                None
            } else {
                match history::point(&stream.days, top_at(y, share, track)) {
                    Some(p) => Some(day_start(p.day, s.chat.shell.tz)),
                    None => return,
                }
            };
            ask_jump(s, at);
            return;
        }
    }
    let y = (d.y - d.data).clamp(0.0, room);
    stream.bar.drag = Some(if room > 0.0 { y / room } else { 0.0 });
}

/// Asks for the page from `at` on (`None`: the newest one); the worker answers with
/// `Event::Jumped`.
pub fn ask_jump(s: &State, at: Option<DateTime<Utc>>) {
    if let Some(w) = &s.worker {
        let _ = w.send(Job::Jump(at));
    }
}

/// Back to the newest page: «Ir para a última», or a note written while the chat shows the past.
pub fn to_latest(s: &State) {
    ask_jump(s, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_counts_the_notes_above_the_loaded_page() {
        // 1,000 notes; 50 loaded from note 400; the stream is 4,000 tall and shows 800, scrolled
        // to 1,600: the top note is 400 + 0.4 × 50 = 420, and 10 notes are in view.
        let (top, share) = place(400, 50, 1000, 1600.0, 3200.0, 800.0).unwrap();
        assert!((top - 0.42).abs() < 1e-6, "{top}");
        assert!((share - 0.01).abs() < 1e-6, "{share}");
        // Everything loaded and in view: no bar.
        assert_eq!(place(0, 12, 12, 0.0, 0.0, 800.0), None);
        assert_eq!(place(0, 0, 0, 0.0, 0.0, 800.0), None);
        // Everything loaded but taller than the window: a bar.
        assert!(place(0, 12, 12, 0.0, 400.0, 800.0).is_some());
    }

    #[test]
    fn the_thumb_runs_the_whole_track_and_back() {
        let track = 400.0;
        // A tiny share: the thumb keeps its minimum length.
        assert_eq!(thumb_len(0.001, track), size::BAR_THUMB_MIN);
        assert_eq!(thumb_len(0.5, track), 200.0);
        assert_eq!(thumb_y(0.0, 0.001, track), 0.0);
        // The last screen puts the thumb at the bottom.
        assert_eq!(thumb_y(0.999, 0.001, track), track - size::BAR_THUMB_MIN);
        for top in [0.0, 0.25, 0.5, 0.75, 0.99] {
            let y = thumb_y(top, 0.01, track);
            assert!((top_at(y, 0.01, track) - top).abs() < 1e-5, "{top}");
        }
    }

    #[test]
    fn a_day_starts_at_midnight_in_the_persons_zone() {
        let brt = FixedOffset::west_opt(3 * 3600).unwrap();
        let day = NaiveDate::from_ymd_opt(2025, 2, 6).unwrap();
        assert_eq!(
            day_start(day, brt).to_rfc3339(),
            "2025-02-06T03:00:00+00:00"
        );
    }
}
