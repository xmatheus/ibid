//! The sidebar the person hides in the wide window: the window takes the narrow layout, the strip's
//! button brings the sidebar back in place, `Ctrl B` does both, and the choice survives a restart.

use std::sync::Arc;

use ibid_core::ports::Clock;
use ibid_core::testing::{FixedClock, MemStore};
use ibid_core::usecases::sidebar_hidden;
use pollster::block_on;
use rune::{Key, Mods};

use crate::sample::board_01;
use crate::state::{Chat, State};
use crate::testing::{CTRL, TestBackend, chat_of, chat_state, click, el, press, rt_sized, settle};
use crate::worker::Job;

fn at(chat: Chat, size: (f32, f32)) -> rune::Runtime<State> {
    rt_sized(chat_state(chat), size, false)
}

fn focused(rt: &rune::Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn ctrl_b(rt: &mut rune::Runtime<State>) {
    press(rt, Key::Command('b'), CTRL);
    rt.frame(0.016);
}

#[test]
fn the_wide_sidebar_has_a_button_beside_the_mark_that_hides_it() {
    let rt = at(board_01().chat(), (1280.0, 800.0));
    let hide = el(&rt, "sidebar-hide");
    assert_eq!(hide.role, "button");
    assert_eq!(hide.label.as_deref(), Some("Recolher a barra lateral"));
    assert_eq!(hide.help.as_deref(), Some("Recolher a barra lateral"));
    let brand = el(&rt, "brand").rect;
    assert!(
        hide.rect[1] >= brand[1] && hide.rect[1] + hide.rect[3] <= brand[1] + brand[3],
        "in the row of the «ibid» mark"
    );
    assert_eq!(
        hide.rect[2],
        crate::theme::size::CONTROL_SM,
        "the 28 icon button"
    );

    // The sidebar opened on top in the narrow window keeps its own close button only.
    let mut narrow = at(board_01().chat(), (720.0, 480.0));
    click(&mut narrow, "drawer-open");
    assert!(narrow.find("drawer-close").is_some());
    assert!(narrow.find("sidebar-hide").is_none());
}

#[test]
fn hidden_the_wide_window_takes_the_narrow_layout_and_the_strip_brings_the_sidebar_back() {
    let mut rt = at(board_01().chat(), (1280.0, 800.0));
    let narrow = at(board_01().chat(), (959.0, 800.0));
    click(&mut rt, "sidebar-hide");
    assert!(rt.find("sidebar").is_none(), "the sidebar leaves");
    assert!(chat_of(&rt).shell.sidebar_hidden);
    assert_eq!(el(&rt, "topbar").rect, [0.0, 0.0, 1280.0, 48.0]);
    assert!(
        rt.find("drawer-open").is_none(),
        "the strip shows it in place"
    );
    let show = el(&rt, "sidebar-show");
    assert_eq!(show.role, "button");
    assert_eq!(show.label.as_deref(), Some("Mostrar a barra lateral"));
    assert_eq!(show.help.as_deref(), Some("Mostrar a barra lateral"));
    assert_eq!(
        show.rect,
        el(&narrow, "drawer-open").rect,
        "the button of the narrow strip, in its place"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("sidebar-show"),
        "focus goes to the strip's button"
    );
    // The composer starts where the narrow window's does.
    assert_eq!(el(&rt, "composer").rect[1], el(&narrow, "composer").rect[1]);

    click(&mut rt, "sidebar-show");
    assert!(!chat_of(&rt).shell.sidebar_hidden);
    assert_eq!(el(&rt, "sidebar").rect[2], 240.0, "back in place");
    assert!(rt.find("topbar").is_none());
    assert!(rt.find("drawer-scrim").is_none(), "not on top");
    assert_eq!(focused(&rt).as_deref(), Some("sidebar-hide"));
}

#[test]
fn ctrl_b_hides_and_shows_the_wide_sidebar_and_opens_the_narrow_one() {
    let mut rt = at(board_01().chat(), (1280.0, 800.0));
    ctrl_b(&mut rt);
    assert!(rt.find("sidebar").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("sidebar-show"));
    assert!(
        el(&rt, "sidebar-show").focus_visible,
        "by keyboard, the ring"
    );
    ctrl_b(&mut rt);
    assert_eq!(el(&rt, "sidebar").rect[2], 240.0);
    assert_eq!(focused(&rt).as_deref(), Some("sidebar-hide"));

    // Below 960 there is nothing to hide: Ctrl B opens and closes the sidebar on top.
    let mut narrow = at(board_01().chat(), (720.0, 480.0));
    let before = focused(&narrow);
    assert!(before.is_some(), "the field has the focus at start");
    ctrl_b(&mut narrow);
    assert!(narrow.find("drawer-scrim").is_some(), "opened on top");
    assert!(!chat_of(&narrow).shell.sidebar_hidden);
    ctrl_b(&mut narrow);
    assert!(narrow.find("drawer-scrim").is_none());
    assert_eq!(focused(&narrow), before, "focus goes back where it was");
}

#[test]
fn ctrl_b_does_nothing_under_the_search_or_the_image_viewer() {
    let mut rt = at(board_01().chat(), (1280.0, 800.0));
    press(&mut rt, Key::Command('k'), CTRL);
    assert!(rt.state.palette.is_some(), "the search opened");
    ctrl_b(&mut rt);
    assert!(!chat_of(&rt).shell.sidebar_hidden, "the search keeps it");
    press(&mut rt, Key::Escape, Mods::default());

    let sha = "a".repeat(64);
    rt.update(|s, _| {
        s.viewer = Some(crate::screens::viewer::Viewer {
            images: vec![sha.clone()],
            at: 0,
            pics: [(sha, crate::screens::viewer::Pic::Unreadable)].into(),
            back_to: "field".into(),
        })
    });
    rt.frame(0.016);
    ctrl_b(&mut rt);
    assert!(!chat_of(&rt).shell.sidebar_hidden, "the viewer keeps it");
    assert!(rt.state.viewer.is_some(), "the viewer stays open");
}

#[test]
fn hidden_a_github_failure_still_marks_the_strips_button() {
    let mut chat = board_01().chat();
    chat.shell.host = crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
    chat.shell.sidebar_hidden = true;
    let rt = at(chat, (1280.0, 800.0));
    assert!(
        el(&rt, "sidebar-show-warn").rect[2] > 0.0,
        "the warning icon"
    );
    assert_eq!(
        el(&rt, "sidebar-show").label.as_deref(),
        Some("Mostrar a barra lateral: issues e PRs não lidos")
    );
}

#[test]
fn the_hidden_sidebar_is_remembered_across_a_restart() {
    let notes = board_01();
    let store: Arc<MemStore> = notes.shared();
    let at = notes.clock().now().to_rfc3339();
    let start = |store: &Arc<MemStore>| {
        let backend = TestBackend::new(store.clone(), FixedClock::at(&at), None);
        let mut rt = crate::testing::worker_rt(Chat::default(), backend);
        let w = rt.state.worker.as_ref().unwrap();
        w.send(Job::Reload).unwrap();
        settle(&mut rt, "the chat", |rt| chat_of(rt).shell.loaded);
        rt
    };
    let mut rt = start(&store);
    assert!(rt.find("sidebar").is_some(), "shown by default");
    click(&mut rt, "sidebar-hide");
    settle(&mut rt, "the choice saved", |_| {
        block_on(sidebar_hidden(&*store)) == Ok(true)
    });
    drop(rt);
    let rt = start(&store);
    assert!(rt.find("sidebar").is_none(), "still hidden after a restart");
    assert!(rt.find("sidebar-show").is_some());
}
