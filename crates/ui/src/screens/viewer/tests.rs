//! The image viewer, through the headless window: opening from a thumbnail, walking, closing, the
//! sizes and the unreadable file.

use ibid_core::ids::MessageId;
use rune::{Key, Mods, Runtime};

use super::{CLOSE, NEXT, PREV, Pic, thumb_key};
use crate::sample::{Notes, item, print_png, reply};
use crate::state::State;
use crate::testing::{el, press, rt_sized, settle, text_of, with_model};
use crate::worker::Event;

/// A note with `n` images (all different) and the window with a real worker over it.
fn window(n: usize) -> (Runtime<State>, MessageId, Vec<String>, Notes) {
    let notes = Notes::new();
    notes.project("notas");
    let images = (0..n)
        .map(|i| ("image/png".to_owned(), print_png(1600 + i as u32 * 8, 1000)))
        .collect();
    let id = notes.note_with(
        "prints da migração #notas",
        images,
        Some(Ok(reply(
            &[item("task", "Rever a migração", &["notas"])],
            &[],
            None,
        ))),
    );
    let (rt, _replies) = with_model(&notes);
    let shas = rt
        .state
        .chat
        .stream
        .cards
        .iter()
        .flat_map(|c| &c.message.attachments)
        .map(|a| a.sha256.clone())
        .collect();
    (rt, id, shas, notes)
}

fn at(rt: &Runtime<State>) -> usize {
    rt.state.viewer.as_ref().expect("the viewer is open").at
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn ready(rt: &mut Runtime<State>) {
    settle(rt, "the image decoded", |rt| {
        matches!(
            rt.state.viewer.as_ref().and_then(|v| v.current()),
            Some(Pic::Ready(_))
        )
    });
}

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

#[test]
fn a_click_on_a_thumbnail_opens_the_viewer_on_that_image() {
    let (mut rt, id, _, _) = window(3);
    assert!(rt.state.viewer.is_none());
    crate::testing::click(&mut rt, &thumb_key(id, 1));
    assert_eq!(at(&rt), 1, "the second image");
    assert!(rt.find("viewer-dialog").is_some());
    assert_eq!(
        el(&rt, &thumb_key(id, 1)).label.as_deref(),
        Some("Abrir a imagem 2 de 3"),
        "the thumbnail's name"
    );
    ready(&mut rt);
    rt.frame(0.016);
    assert!(rt.find("viewer-image").is_some());
    assert_eq!(text_of(&rt, "viewer-count"), "2 de 3");
}

#[test]
fn enter_and_space_on_a_thumbnail_open_it() {
    for key in [Key::Enter, Key::Text(" ".into())] {
        let (mut rt, id, _, _) = window(2);
        let thumb = thumb_key(id, 0);
        let k = thumb.clone();
        rt.update(move |_, tx| tx.focus(&k, true));
        rt.frame(0.016);
        assert_eq!(focused(&rt).as_deref(), Some(thumb.as_str()));
        press(&mut rt, key, Mods::default());
        assert_eq!(at(&rt), 0);
        assert!(rt.find("viewer-dialog").is_some());
    }
}

#[test]
fn the_arrows_and_the_buttons_walk_and_wrap_at_the_ends() {
    let (mut rt, id, shas, _) = window(3);
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(at(&rt), 1);
    press(&mut rt, Key::Left, Mods::default());
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(at(&rt), 2, "before the first comes the last");
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(at(&rt), 0, "after the last comes the first");
    crate::testing::click(&mut rt, NEXT);
    assert_eq!(at(&rt), 1);
    crate::testing::click(&mut rt, PREV);
    crate::testing::click(&mut rt, PREV);
    assert_eq!(at(&rt), 2);
    assert_eq!(text_of(&rt, "viewer-count"), "3 de 3");
    ready(&mut rt);
    assert_eq!(rt.state.viewer.as_ref().unwrap().images, shas);
}

#[test]
fn escape_the_scrim_and_the_close_button_close_and_focus_goes_back() {
    for how in ["escape", "scrim", "button"] {
        let (mut rt, id, _, _) = window(2);
        let thumb = thumb_key(id, 1);
        crate::testing::click(&mut rt, &thumb);
        assert!(rt.state.viewer.is_some());
        match how {
            "escape" => press(&mut rt, Key::Escape, Mods::default()),
            "scrim" => {
                rt.pointer_down(4.0, 4.0);
                rt.pointer_up(4.0, 4.0);
                rt.frame(0.016);
            }
            _ => crate::testing::click(&mut rt, CLOSE),
        }
        rt.frame(0.016);
        assert!(rt.state.viewer.is_none(), "{how} closes it");
        assert!(rt.find("viewer-dialog").is_none());
        assert_eq!(
            focused(&rt).as_deref(),
            Some(thumb.as_str()),
            "{how}: the focus goes back to the thumbnail"
        );
    }
}

#[test]
fn one_image_has_no_arrows_and_no_counter() {
    let (mut rt, id, _, _) = window(1);
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    assert!(rt.find(CLOSE).is_some());
    assert!(rt.find(PREV).is_none() && rt.find(NEXT).is_none());
    assert!(rt.find("viewer-count").is_none());
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(at(&rt), 0, "the arrow keys have nowhere to go");
}

#[test]
fn the_dialog_is_named_and_traps_the_focus() {
    let (mut rt, id, _, _) = window(2);
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    rt.frame(0.016);
    assert_eq!(el(&rt, "viewer-dialog").label.as_deref(), Some("Imagem"));
    for _ in 0..12 {
        press(&mut rt, Key::Tab, Mods::default());
        let on = focused(&rt).expect("something has focus");
        assert!(
            [CLOSE, PREV, NEXT].contains(&on.as_str()),
            "Tab stays in the dialog, not on «{on}»"
        );
    }
}

#[test]
fn a_file_that_cannot_be_read_says_so_and_closes() {
    let (mut rt, id, shas, _) = window(1);
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    tell(&mut rt, Event::Picture(shas[0].clone(), None));
    assert_eq!(
        text_of(&rt, "viewer-error-text"),
        "Não foi possível abrir esta imagem."
    );
    assert!(rt.find("viewer-image").is_none());
    crate::testing::click(&mut rt, "viewer-error-close");
    assert!(rt.state.viewer.is_none());
}

#[test]
fn an_image_that_is_not_in_the_database_is_unreadable_not_blank() {
    let (mut rt, id, shas, _) = window(1);
    // The same note, but the worker is asked for a sha256 the database does not have.
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    rt.update(move |s, _| {
        let v = s.viewer.as_mut().unwrap();
        v.images = vec!["0".repeat(64)];
        v.pics.clear();
        v.at = 0;
        super::ask(s);
    });
    settle(&mut rt, "the unreadable answer", |rt| {
        matches!(
            rt.state.viewer.as_ref().and_then(|v| v.current()),
            Some(Pic::Unreadable)
        )
    });
    rt.frame(0.016);
    assert!(rt.find("viewer-error").is_some());
    let _ = shas;
}

#[test]
fn the_image_stays_inside_the_window_and_is_never_upscaled() {
    for size in [(1280.0, 800.0), (720.0, 480.0)] {
        for (w, h) in [(2400u32, 1500u32), (1000, 3000), (120, 80)] {
            let notes = Notes::new();
            let png = print_png(w, h);
            let id = notes.note_with("print da água", vec![("image/png".into(), png)], None);
            let mut rt = rt_sized(crate::testing::chat_state(notes.chat()), size, false);
            rt.update(move |s, tx| super::open(s, tx, id, 0));
            let sha = rt.state.viewer.as_ref().unwrap().images[0].clone();
            let pixels = crate::attach::full(&print_png(w, h)).unwrap();
            tell(&mut rt, Event::Picture(sha, Some(pixels)));
            rt.frame(0.016);
            let [_, _, dw, dh] = rt.presented("viewer-image").unwrap().0;
            let room = crate::view::viewer::room(size);
            assert!(
                dw <= room.0 + 0.5 && dh <= room.1 + 0.5,
                "{w}×{h} in {size:?}: drawn {dw}×{dh}, room {room:?}"
            );
            assert!(
                dw <= w as f32 + 0.5 && dh <= h as f32 + 0.5,
                "{w}×{h} drawn larger than itself: {dw}×{dh}"
            );
            let (a, b) = (dw / dh, w as f32 / h as f32);
            assert!((a - b).abs() < 0.02, "aspect kept: {a} vs {b}");
        }
    }
}

#[test]
fn escape_with_the_viewer_over_the_item_panel_closes_only_the_viewer() {
    let notes = Notes::new();
    notes.project("notas");
    let id = notes.note_with(
        "print da migração #notas",
        vec![("image/png".into(), print_png(400, 300))],
        Some(Ok(reply(
            &[item("task", "Rever a migração", &["notas"])],
            &[],
            None,
        ))),
    );
    let claim = pollster::block_on(ibid_core::usecases::card_of(notes.store(), id))
        .unwrap()
        .unwrap()
        .lines[0]
        .claim
        .id;
    let (mut rt, _replies) = with_model(&notes);
    rt.update(move |s, tx| crate::screens::item::open(s, tx, claim, "field"));
    settle(&mut rt, "the panel read", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    assert!(rt.state.viewer.is_some(), "opens with the panel open");
    assert!(rt.state.panel.is_some(), "the panel stays as it was");
    press(&mut rt, Key::Down, Mods::default());
    assert!(rt.state.viewer.is_some(), "no page key reaches the panel");
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.viewer.is_none(), "the viewer closes first");
    assert!(rt.state.panel.is_some(), "the panel is still open");
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none(), "the next Esc closes the panel");
}

#[test]
fn it_does_not_open_under_a_dialog() {
    let (mut rt, id, _, _) = window(1);
    rt.update(|s, tx| {
        crate::screens::new_project::open(s, tx, crate::screens::new_project::Purpose::Create)
    });
    rt.update(move |s, tx| super::open(s, tx, id, 0));
    assert!(rt.state.viewer.is_none());
}
