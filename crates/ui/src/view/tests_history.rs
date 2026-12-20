//! The chat's scroll bar over the whole history (board `chat/13`): it follows the scroll, widens
//! and shows the marks under the pointer, shows the date while dragging and jumps only when let go.

use std::sync::mpsc::Receiver;

use ibid_core::history;
use rune::{Key, LiveRegion, Mods, Runtime};

use crate::load::{PAGE, jump, load_newer};
use crate::sample::{Notes, history as three_months};
use crate::state::State;
use crate::testing::{chat_of, chat_rt, el, press, text_of};
use crate::theme::size;
use crate::worker::{Event, Job, Seq, Worker};

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

/// The three months of board `chat/13`, at their end, with a worker that only collects requests.
fn bar_rt() -> (Notes, Runtime<State>, Receiver<(Seq, Job)>) {
    let notes = three_months();
    let mut rt = chat_rt(notes.chat());
    let (worker, inbox) = Worker::idle();
    rt.update(|s, _| s.worker = Some(worker));
    rt.frame(0.016);
    rt.frame(0.016);
    (notes, rt, inbox)
}

fn middle(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// Where the thumb is drawn (it follows the scroll in a live value).
fn thumb(rt: &Runtime<State>) -> [f32; 4] {
    rt.presented("history-thumb").expect("the thumb").0
}

fn jobs(inbox: &Receiver<(Seq, Job)>) -> Vec<Job> {
    inbox.try_iter().map(|(_, j)| j).collect()
}

#[test]
fn the_thumb_opens_at_the_end_and_follows_the_scroll_through_the_whole_history() {
    let (_, mut rt, _) = bar_rt();
    let bar = el(&rt, "history-bar").rect;
    let thumb = self::thumb(&rt);
    assert_eq!(thumb[2], size::BAR_THUMB, "thin at rest");
    assert_eq!(
        thumb[3],
        size::BAR_THUMB_MIN,
        "a tiny share keeps the minimum"
    );
    assert!(
        (thumb[1] + thumb[3] - (bar[1] + bar[3])).abs() < 1.0,
        "at the bottom: the chat opens at its end {thumb:?} {bar:?}"
    );
    // The loaded page's top is still far from the history's top: the thumb moves only a little.
    rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
    rt.frame(0.016);
    rt.frame(0.016);
    let up = self::thumb(&rt);
    assert!(up[1] < thumb[1], "it moved up: {up:?} {thumb:?}");
    assert!(
        up[1] > bar[1] + bar[3] / 2.0,
        "50 notes of 344 are near the end: {up:?}"
    );
}

#[test]
fn a_history_that_fits_the_window_has_no_bar() {
    let notes = Notes::new();
    for text in ["água viva", "não é só isso", "migração"] {
        notes.note(text, None);
    }
    let mut rt = chat_rt(notes.chat());
    rt.frame(0.016);
    assert!(rt.find("history-bar").is_none());
    assert!(!chat_of(&rt).stream.bar.shown);
}

#[test]
fn the_pointer_widens_the_bar_and_the_marks_stay_beside_the_column() {
    let (_, mut rt, _) = bar_rt();
    assert!(rt.find("history-marks").is_none(), "no marks at rest");
    let (x, y) = middle(el(&rt, "history-bar").rect);
    rt.pointer_move(x, y);
    rt.frame(0.016);
    assert!(chat_of(&rt).stream.bar.hover);
    assert_eq!(thumb(&rt)[2], size::BAR_THUMB_WIDE);
    let column = el(&rt, "composer").rect;
    let marks: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("history-mark-"))
        })
        .collect();
    assert!(marks.len() >= 3 && marks.len() <= 8, "{}", marks.len());
    for m in &marks {
        assert!(
            m.rect[0] >= column[0] + column[2],
            "never over a note: {:?} beside {column:?}",
            m.rect
        );
    }
    let texts: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| e.path.contains("history-marks") && e.text.is_some())
        .filter_map(|e| e.text)
        .map(|t| t.chars().filter(|c| !c.is_control()).collect())
        .collect();
    assert_eq!(texts.first().map(String::as_str), Some("nov 2026"));
    assert!(texts.iter().any(|t| t == "jan 2027"), "{texts:?}");
    assert_eq!(texts.last().map(String::as_str), Some("hoje"));
    // Away from the bar: thin again, no marks.
    rt.pointer_move(x - 400.0, y);
    rt.frame(0.016);
    assert!(rt.find("history-marks").is_none());
    assert_eq!(thumb(&rt)[2], size::BAR_THUMB);
}

#[test]
fn dragging_shows_the_day_and_reads_the_database_only_when_let_go() {
    let (notes, mut rt, inbox) = bar_rt();
    let _ = jobs(&inbox);
    let first = chat_of(&rt).stream.cards[0].message.id;
    let (x, y) = middle(thumb(&rt));
    let top = el(&rt, "history-bar").rect[1];
    rt.pointer_down(x, y);
    rt.frame(0.016);
    let mut days = Vec::new();
    for to in [y - 100.0, top + 300.0, top + 260.0] {
        rt.pointer_move(x, to);
        rt.frame(0.016);
        days.push(text_of(&rt, "history-day"));
    }
    assert!(jobs(&inbox).is_empty(), "nothing read while dragging");
    assert_eq!(chat_of(&rt).stream.cards[0].message.id, first);
    // Part of the way down the busy 8 January.
    assert_eq!(days.last().unwrap(), "8 de janeiro de 2027");
    assert_eq!(text_of(&rt, "history-count"), "144 notas neste dia");
    rt.pointer_up(x, top + 260.0);
    rt.frame(0.016);
    assert!(rt.find("history-bubble").is_none());
    let asked = jobs(&inbox);
    let tz = chat_of(&rt).shell.tz;
    let jan8 = chrono::NaiveDate::from_ymd_opt(2027, 1, 8).unwrap();
    let at = crate::screens::history::day_start(jan8, tz);
    assert_eq!(asked, vec![Job::Jump(Some(at))], "one read, on release");

    // The page arrives: the chat shows 8 January from its first note and says so.
    let page = jump(notes.store(), Some(at), tz, PAGE).unwrap();
    let older = page.older;
    rt.take_announcements();
    tell(&mut rt, Event::Jumped(Box::new(page)));
    rt.frame(0.016);
    let c = chat_of(&rt);
    let day = |m: &ibid_core::model::Message| m.sent_at.with_timezone(&tz).date_naive();
    assert_eq!(day(&c.stream.cards[0].message), jan8);
    assert!(c.stream.more_above && c.stream.more_below);
    assert_eq!(c.stream.older, older);
    assert!(
        rt.take_announcements()
            .contains(&("Notas de 8 de janeiro de 2027".into(), LiveRegion::Polite)),
        "the screen reader hears where it went"
    );
    assert!(rt.find("jump").is_some(), "«Ir para a última» shows");
    // Earlier notes are asked for above it, as at the top of any page.
    let asked = jobs(&inbox);
    assert!(
        asked.iter().any(|j| matches!(j, Job::LoadOlder(_))),
        "{asked:?}"
    );
}

#[test]
fn from_a_page_in_the_past_the_newer_pages_load_below_and_the_jump_goes_back_to_the_end() {
    let (notes, mut rt, inbox) = bar_rt();
    let tz = chat_of(&rt).shell.tz;
    let jan8 = chrono::NaiveDate::from_ymd_opt(2027, 1, 8).unwrap();
    let at = crate::screens::history::day_start(jan8, tz);
    tell(
        &mut rt,
        Event::Jumped(Box::new(jump(notes.store(), Some(at), tz, PAGE).unwrap())),
    );
    let _ = jobs(&inbox);
    // To the bottom of the page: the later messages are asked for, once.
    rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 1.0e6));
    rt.frame(0.016);
    rt.frame(0.016);
    let last = chat_of(&rt).stream.cards.last().unwrap().message.id;
    let asked = jobs(&inbox);
    assert_eq!(
        asked
            .iter()
            .filter(|j| matches!(j, Job::LoadNewer(_)))
            .collect::<Vec<_>>(),
        vec![&Job::LoadNewer(last)],
        "{asked:?}"
    );
    tell(
        &mut rt,
        Event::Newer(load_newer(notes.store(), last, PAGE).unwrap()),
    );
    assert_eq!(chat_of(&rt).stream.cards.len(), 2 * PAGE);
    assert!(!chat_of(&rt).stream.loading_newer);
    // «Ir para a última» asks for the newest page; it replaces the past one, at the end.
    let _ = jobs(&inbox);
    rt.click("jump");
    rt.frame(0.016);
    assert_eq!(jobs(&inbox), vec![Job::Jump(None)]);
    tell(
        &mut rt,
        Event::Jumped(Box::new(jump(notes.store(), None, tz, PAGE).unwrap())),
    );
    let c = chat_of(&rt);
    assert!(!c.stream.more_below);
    assert_eq!(c.stream.older, history::total(&c.stream.days) - PAGE);
}

#[test]
fn a_note_written_while_the_chat_shows_the_past_takes_it_back_to_the_end() {
    let (notes, mut rt, inbox) = bar_rt();
    let tz = chat_of(&rt).shell.tz;
    let at = crate::screens::history::day_start(
        chrono::NaiveDate::from_ymd_opt(2027, 1, 8).unwrap(),
        tz,
    );
    tell(
        &mut rt,
        Event::Jumped(Box::new(jump(notes.store(), Some(at), tz, PAGE).unwrap())),
    );
    let before = chat_of(&rt).stream.cards.clone();
    let _ = jobs(&inbox);
    let id = notes.note("a migração ficou para março", None);
    let card = pollster::block_on(ibid_core::usecases::card_of(notes.store(), id))
        .unwrap()
        .unwrap();
    tell(&mut rt, Event::Captured(0, card));
    assert_eq!(
        chat_of(&rt).stream.cards.len(),
        before.len(),
        "not glued to the end of a page in the past"
    );
    assert_eq!(jobs(&inbox), vec![Job::Jump(None)]);
}

#[test]
fn page_up_and_down_scroll_the_chat_and_move_the_thumb_from_a_note() {
    let (_, mut rt, _) = bar_rt();
    // Focus on the newest note (Shift+Tab from the field).
    rt.click("field");
    rt.frame(0.016);
    press(
        &mut rt,
        Key::Tab,
        Mods {
            shift: true,
            ..Mods::NONE
        },
    );
    let at_end = thumb(&rt)[1];
    press(&mut rt, Key::PageUp, Mods::default());
    rt.frame(0.016);
    let up = thumb(&rt)[1];
    assert!(up < at_end, "Page Up scrolls: {up} < {at_end}");
    press(&mut rt, Key::PageDown, Mods::default());
    rt.frame(0.016);
    assert!(thumb(&rt)[1] > up, "Page Down scrolls back");
}

#[test]
fn see_in_chat_from_a_page_in_the_past_goes_to_the_newest_page_and_looks_up_from_there() {
    let (notes, mut rt, inbox) = bar_rt();
    let tz = chat_of(&rt).shell.tz;
    let newest = chat_of(&rt).stream.cards.last().unwrap().message.id;
    let at = crate::screens::history::day_start(
        chrono::NaiveDate::from_ymd_opt(2027, 1, 8).unwrap(),
        tz,
    );
    tell(
        &mut rt,
        Event::Jumped(Box::new(jump(notes.store(), Some(at), tz, PAGE).unwrap())),
    );
    let _ = jobs(&inbox);
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(newest)));
    rt.frame(0.016);
    assert_eq!(jobs(&inbox), vec![Job::Jump(None)]);
    tell(
        &mut rt,
        Event::Jumped(Box::new(jump(notes.store(), None, tz, PAGE).unwrap())),
    );
    assert_eq!(
        chat_of(&rt).stream.seeking,
        None,
        "found on the newest page"
    );
}
