//! The content column's width: either edge drags it on both sides, between the minimum and what
//! fits; a double click and Home bring the default back; the choice is saved when the drag ends and
//! survives a restart.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use ibid_core::ports::Clock;
use ibid_core::testing::{FixedClock, MemStore};
use ibid_core::usecases::content_width;
use pollster::block_on;
use rune::{Key, Mods, Runtime};

use crate::sample::board_01;
use crate::screens::width::{LEFT, RIGHT};
use crate::state::{Chat, State};
use crate::testing::{TestBackend, chat_of, chat_state, el, press, rt_sized, settle, tab_to};
use crate::theme::size::{CONTENT, CONTENT_MIN, PANEL, SIDEBAR};
use crate::worker::{Job, Seq, Worker};

const WIDE: (f32, f32) = (1280.0, 800.0);
/// What fits beside the sidebar at 1280: the window less the sidebar and the 24 on each side.
const ROOM: f32 = 1280.0 - SIDEBAR - 48.0;

fn at(chat: Chat, size: (f32, f32)) -> Runtime<State> {
    let mut rt = rt_sized(chat_state(chat), size, false);
    rt.frame(0.016);
    rt
}

fn idle(rt: &mut Runtime<State>) -> Receiver<(Seq, Job)> {
    let (worker, inbox) = Worker::idle();
    rt.update(move |s, _| s.worker = Some(worker));
    rt.frame(0.016);
    inbox
}

fn saves(inbox: &Receiver<(Seq, Job)>) -> Vec<Option<u32>> {
    inbox
        .try_iter()
        .filter_map(|(_, j)| match j {
            Job::SaveContentWidth(w) => Some(w),
            _ => None,
        })
        .collect()
}

/// A scene with an idle worker that keeps what is asked of it.
fn scene(name: &str, size: (f32, f32)) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (_, apply) = crate::scenes::SCENES
        .iter()
        .find(|(n, _)| *n == name)
        .expect("scene");
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    s.host_at = Some(1e9);
    let mut rt = rt_sized(s, size, false);
    rt.frame(0.0);
    (rt, inbox)
}

/// What the screen reader hears of each «Largura do conteúdo»: the width, the least and the most.
fn ranges(rt: &Runtime<State>) -> Vec<(f64, f64, f64)> {
    rt.accessibility_tree()
        .nodes
        .iter()
        .filter(|(_, n)| n.label() == Some("Largura do conteúdo"))
        .map(|(_, n)| {
            (
                n.numeric_value().expect("now"),
                n.min_numeric_value().expect("min"),
                n.max_numeric_value().expect("max"),
            )
        })
        .collect()
}

fn composer(rt: &Runtime<State>) -> [f32; 4] {
    el(rt, "composer").rect
}

fn middle(rect: [f32; 4]) -> (f32, f32) {
    (rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0)
}

/// Presses on the handle `key`, moves `dx` in two steps and lets go; `between` runs before letting
/// go.
fn drag_with(rt: &mut Runtime<State>, key: &str, dx: f32, between: impl FnOnce(&Runtime<State>)) {
    let (x, y) = middle(el(rt, key).rect);
    rt.pointer_down(x, y);
    rt.frame(0.016);
    rt.pointer_move(x + dx / 2.0, y);
    rt.frame(0.016);
    rt.pointer_move(x + dx, y);
    rt.frame(0.016);
    between(rt);
    rt.pointer_up(x + dx, y);
    rt.frame(0.016);
}

fn drag(rt: &mut Runtime<State>, key: &str, dx: f32) {
    drag_with(rt, key, dx, |_| {});
}

/// A pressed or typed change eases in (a drag follows the pointer at once): past the ease.
fn rest(rt: &mut Runtime<State>) {
    rt.frame(0.016);
    rt.frame(1.0);
}

fn line_opacity(rt: &Runtime<State>, key: &str) -> f32 {
    el(rt, &format!("{key}-line")).opacity
}

#[test]
fn the_handles_sit_just_outside_the_column_and_show_nothing_at_rest() {
    let mut rt = at(board_01().chat(), WIDE);
    let c = composer(&rt);
    assert_eq!(c[2], CONTENT, "the default width");
    for (key, outer) in [(LEFT, c[0]), (RIGHT, c[0] + c[2])] {
        let h = el(&rt, key);
        if key == RIGHT {
            assert_eq!(h.role, "separator");
            assert_eq!(h.label.as_deref(), Some("Largura do conteúdo"));
            assert!(h.focusable, "the one Tab stop");
        } else {
            assert!(
                !h.focusable,
                "the edges move together: one Tab stop is enough"
            );
        }
        assert_eq!(h.rect[2], 8.0, "the 8 hit area");
        if key == LEFT {
            assert_eq!(h.rect[0] + h.rect[2], outer, "ends where the column starts");
        } else {
            assert_eq!(h.rect[0], outer, "starts where the column ends");
        }
        assert_eq!(line_opacity(&rt, key), 0.0, "{key}: no line at rest");
    }
    // The pointer near the edge shows its line, and the resize cursor.
    let (x, y) = middle(el(&rt, RIGHT).rect);
    rt.pointer_move(x, y);
    rt.frame(0.016);
    rt.frame(0.3);
    assert!(line_opacity(&rt, RIGHT) > 0.0, "the line under the pointer");
    assert_eq!(rt.cursor(), rune::Cursor::ResizeEw);
}

#[test]
fn dragging_either_edge_changes_the_column_on_both_sides_and_saves_when_it_ends() {
    let mut rt = at(board_01().chat(), WIDE);
    let inbox = idle(&mut rt);
    let centre = middle(composer(&rt)).0;
    drag_with(&mut rt, RIGHT, 64.0, |rt| {
        assert_eq!(composer(rt)[2], CONTENT + 128.0, "live, while dragging");
        assert!(line_opacity(rt, LEFT) > 0.0, "both lines while dragging");
        assert!(line_opacity(rt, RIGHT) > 0.0, "both lines while dragging");
    });
    assert_eq!(saves(&inbox), [Some(768)], "one save, when the drag ends");
    rest(&mut rt);
    assert_eq!(composer(&rt)[2], CONTENT + 128.0);
    assert_eq!(middle(composer(&rt)).0, centre, "still centred");
    assert_eq!(
        line_opacity(&rt, LEFT),
        0.0,
        "the other line goes once it ends"
    );

    drag(&mut rt, LEFT, -32.0);
    assert_eq!(composer(&rt)[2], CONTENT + 192.0);
    assert_eq!(middle(composer(&rt)).0, centre);
    assert_eq!(saves(&inbox), [Some(832)]);

    // The chat's flow follows the same column: its widest piece is as wide as the field.
    let widest = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "list")
        .map(|e| e.rect[2])
        .fold(0.0, f32::max);
    assert_eq!(widest, CONTENT + 192.0, "the stream's column");
}

#[test]
fn the_width_stays_between_the_minimum_and_what_fits() {
    let mut rt = at(board_01().chat(), WIDE);
    drag(&mut rt, RIGHT, 2000.0);
    assert_eq!(composer(&rt)[2], ROOM, "no wider than what fits");
    assert_eq!(el(&rt, RIGHT).rect[0], composer(&rt)[0] + ROOM);
    drag(&mut rt, LEFT, 2000.0);
    assert_eq!(
        composer(&rt)[2],
        CONTENT_MIN,
        "no narrower than the minimum"
    );
    let h = el(&rt, RIGHT);
    assert_eq!(h.rect[0], composer(&rt)[0] + CONTENT_MIN);
}

#[test]
fn a_double_click_and_home_bring_the_default_back() {
    let mut chat = board_01().chat();
    chat.shell.content_width = Some(800.0);
    let mut rt = at(chat, WIDE);
    let inbox = idle(&mut rt);
    assert_eq!(composer(&rt)[2], 800.0);
    let (x, y) = middle(el(&rt, LEFT).rect);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
    }
    rest(&mut rt);
    assert_eq!(composer(&rt)[2], CONTENT);
    assert_eq!(chat_of(&rt).shell.content_width, None);
    assert_eq!(saves(&inbox), [None], "the default saved, once");

    rt.update(|s, _| s.chat.shell.content_width = Some(800.0));
    tab_to(&mut rt, RIGHT);
    press(&mut rt, Key::Home, Mods::default());
    rest(&mut rt);
    assert_eq!(composer(&rt)[2], CONTENT);
}

#[test]
fn the_arrows_change_the_width_by_16_and_the_focused_handle_shows_its_line() {
    let mut rt = at(board_01().chat(), WIDE);
    let inbox = idle(&mut rt);
    tab_to(&mut rt, RIGHT);
    rt.frame(0.3);
    assert!(
        line_opacity(&rt, RIGHT) > 0.0,
        "the line with keyboard focus"
    );
    press(&mut rt, Key::Right, Mods::default());
    rest(&mut rt);
    assert_eq!(composer(&rt)[2], CONTENT + 16.0);
    press(&mut rt, Key::Left, Mods::default());
    press(&mut rt, Key::Left, Mods::default());
    rest(&mut rt);
    assert_eq!(composer(&rt)[2], CONTENT - 16.0);
    assert_eq!(saves(&inbox), [], "nothing is saved while the key is down");
    rt.key_up(rune::KeyEvent {
        key: Key::Left,
        mods: Mods::default(),
    });
    rest(&mut rt);
    assert_eq!(
        saves(&inbox),
        [Some(624)],
        "one row when the key is released"
    );
    let h = el(&rt, RIGHT);
    assert!(h.focused);
    // Each handle says where the width is, and between what.
    let range = (
        f64::from(CONTENT - 16.0),
        f64::from(CONTENT_MIN),
        f64::from(ROOM),
    );
    assert_eq!(ranges(&rt), [range], "one separator");
}

#[test]
fn a_press_just_inside_the_column_is_not_a_drag() {
    let mut rt = at(board_01().chat(), WIDE);
    let c = composer(&rt);
    let (x, y) = (c[0] + c[2] - 2.0, middle(el(&rt, RIGHT).rect).1);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 64.0, y);
    rt.pointer_up(x + 64.0, y);
    rt.frame(0.016);
    assert_eq!(
        composer(&rt)[2],
        CONTENT,
        "the column's own edge is not a handle"
    );
}

#[test]
fn a_narrow_window_uses_what_fits_without_forgetting_the_width() {
    let mut chat = board_01().chat();
    chat.shell.content_width = Some(900.0);
    let mut rt = at(chat, (720.0, 480.0));
    assert_eq!(composer(&rt)[2], 720.0 - 48.0, "what fits");
    assert_eq!(chat_of(&rt).shell.content_width, Some(900.0), "kept");
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.016);
    assert_eq!(composer(&rt)[2], 900.0, "wider again, the width comes back");
}

#[test]
fn the_hidden_sidebar_and_the_item_panel_change_what_fits() {
    let mut chat = board_01().chat();
    chat.shell.content_width = Some(1100.0);
    let mut rt = at(chat, WIDE);
    assert_eq!(composer(&rt)[2], ROOM, "beside the sidebar");
    rt.update(|s, _| s.chat.shell.sidebar_hidden = true);
    rt.frame(0.016);
    assert_eq!(composer(&rt)[2], 1100.0, "without it, there is room");
    drag(&mut rt, RIGHT, 2000.0);
    assert_eq!(composer(&rt)[2], 1280.0 - 48.0);

    // With the item panel beside the page, only the minimum fits: the handles stay at its edges.
    let (mut rt, _) = scene("item", WIDE);
    let room = 1280.0 - SIDEBAR - PANEL - 48.0;
    assert_eq!(composer(&rt)[2], room.min(CONTENT));
    if room >= CONTENT_MIN {
        assert_eq!(el(&rt, RIGHT).rect[0], composer(&rt)[0] + composer(&rt)[2]);
    } else {
        assert!(rt.find(RIGHT).is_none(), "nothing to resize");
    }
    rt.frame(0.016);
}

/// The sidebar the person hid in a wide window counts as absent, and the item panel beside the page
/// still counts: the maximum is the window less the panel and the margins.
#[test]
fn a_hidden_sidebar_with_the_item_panel_beside_counts_only_the_panel() {
    let (mut rt, _) = scene("item", WIDE);
    rt.update(|s, _| {
        s.chat.shell.sidebar_hidden = true;
        s.chat.shell.content_width = Some(1100.0);
    });
    rt.frame(0.016);
    let room = 1280.0 - PANEL - 48.0;
    assert_eq!(
        crate::screens::width::room(&rt.state, 1280.0),
        room,
        "no sidebar, the panel counted"
    );
    assert_eq!(composer(&rt)[2], room, "the column takes what fits");
    drag(&mut rt, RIGHT, 2000.0);
    assert_eq!(composer(&rt)[2], room);
}

#[test]
fn every_page_of_the_column_follows_the_width() {
    let (mut rt, _) = scene("projeto", WIDE);
    assert_eq!(el(&rt, "page-col").rect[2], CONTENT);
    drag(&mut rt, RIGHT, 40.0);
    assert_eq!(el(&rt, "page-col").rect[2], CONTENT + 80.0);
    assert_eq!(composer(&rt)[2], CONTENT + 80.0, "the field too");
    // The item as a page (Part 3 of the trash brief) takes the whole content area, in two
    // columns, whatever the reading column's width; the field under it takes the page's edges
    // (the text's start and the side column's end), and there is no reading column to size.
    let (rt, _) = scene("item-pagina", WIDE);
    assert_eq!(el(&rt, "item-bar").rect[2], 1280.0 - SIDEBAR);
    assert_eq!(composer(&rt)[2], 1280.0 - SIDEBAR - 32.0 - 24.0);
    assert!(rt.find(RIGHT).is_none() && rt.find(LEFT).is_none());
}

#[test]
fn no_handles_in_settings_or_under_the_viewer() {
    let (rt, _) = scene("ajustes-aparencia", WIDE);
    assert!(rt.find(LEFT).is_none() && rt.find(RIGHT).is_none());

    let mut rt = at(board_01().chat(), WIDE);
    let (x, y) = middle(el(&rt, RIGHT).rect);
    let sha = "a".repeat(64);
    rt.update(|s, _| {
        s.viewer = Some(crate::screens::viewer::Viewer {
            note: ibid_core::ids::MessageId::new(chrono::Utc::now()),
            images: vec![sha.clone()],
            at: 0,
            pics: [(sha, crate::screens::viewer::Pic::Unreadable)].into(),
            back_to: "field".into(),
        })
    });
    rt.frame(0.016);
    assert!(rt.find(RIGHT).is_none(), "under the viewer");
    rt.pointer_down(x, y);
    rt.pointer_move(x + 64.0, y);
    rt.pointer_up(x + 64.0, y);
    rt.frame(0.016);
    assert_eq!(chat_of(&rt).shell.content_width, None);
}

#[test]
fn appearance_restores_the_default_width_and_is_disabled_at_it() {
    let (mut rt, inbox) = scene("ajustes-aparencia", WIDE);
    let restore = el(&rt, "settings-width-restore");
    assert!(restore.disabled, "at the default");
    assert_eq!(restore.label.as_deref(), Some("Restaurar o padrão"));
    assert_eq!(
        crate::testing::text_of(&rt, "settings-width-label"),
        "Largura do conteúdo"
    );
    rt.update(|s, _| s.chat.shell.content_width = Some(800.0));
    rt.frame(0.016);
    assert!(!el(&rt, "settings-width-restore").disabled);
    inbox.try_iter().count();
    crate::testing::click(&mut rt, "settings-width-restore");
    assert_eq!(chat_of(&rt).shell.content_width, None);
    assert_eq!(saves(&inbox), [None]);
    assert!(el(&rt, "settings-width-restore").disabled);
}

#[test]
fn the_width_is_remembered_across_a_restart_and_an_older_read_does_not_undo_it() {
    let notes = board_01();
    let store: Arc<MemStore> = notes.shared();
    let at = notes.clock().now().to_rfc3339();
    let start = |store: &Arc<MemStore>| {
        let backend = TestBackend::new(store.clone(), FixedClock::at(&at), None);
        let mut rt = crate::testing::worker_rt(Chat::default(), backend);
        rt.set_viewport(WIDE, 1.0);
        let w = rt.state.worker.as_ref().unwrap();
        w.send(Job::Reload).unwrap();
        settle(&mut rt, "the chat", |rt| chat_of(rt).shell.loaded);
        rt
    };
    let mut rt = start(&store);
    assert_eq!(composer(&rt)[2], CONTENT, "the default at first");
    // A read asked before the drag answers after it: the dragged width stays.
    let before = rt.state.worker.as_ref().unwrap().send(Job::Reload).unwrap();
    rt.update(move |s, _| s.chat.shell.reloading = Some(before));
    drag(&mut rt, RIGHT, 64.0);
    settle(&mut rt, "the width saved", |_| {
        block_on(content_width(&*store)) == Ok(Some(768))
    });
    settle(&mut rt, "the older read", |rt| {
        chat_of(rt).shell.reloading.is_none()
    });
    assert_eq!(composer(&rt)[2], CONTENT + 128.0, "the older read keeps it");
    drop(rt);
    let rt = start(&store);
    assert_eq!(
        composer(&rt)[2],
        CONTENT + 128.0,
        "the same after a restart"
    );
}

#[test]
fn leaving_the_handle_saves_the_steps_not_yet_saved() {
    let mut rt = at(board_01().chat(), WIDE);
    let inbox = idle(&mut rt);
    tab_to(&mut rt, RIGHT);
    press(&mut rt, Key::Right, Mods::default());
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(saves(&inbox), [], "still held");
    press(&mut rt, Key::Tab, Mods::default());
    rest(&mut rt);
    assert_eq!(saves(&inbox), [Some(672)], "focus left: one row");
}
