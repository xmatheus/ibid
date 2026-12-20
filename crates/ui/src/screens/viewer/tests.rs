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

/// The loading block has the shape the picture will have: it takes the thumbnail's aspect and the
/// final image's box rules, so nothing changes size when the pixels arrive.
#[test]
fn the_loading_block_is_the_size_the_picture_arrives_at() {
    for size in [(1280.0, 800.0), (720.0, 480.0)] {
        for (w, h) in [(1000u32, 3000u32), (3000, 1000), (40, 30)] {
            let notes = Notes::new();
            let png = print_png(w, h);
            let id = notes.note_with(
                "print da água",
                vec![("image/png".into(), png.clone())],
                None,
            );
            let mut state = crate::testing::chat_state(notes.chat());
            let sha = state.chat.stream.cards[0].message.attachments[0]
                .sha256
                .clone();
            state
                .chat
                .stream
                .thumbs
                .insert(sha.clone(), crate::attach::thumb(&png));
            let mut rt = rt_sized(state, size, false);
            rt.update(move |s, tx| super::open(s, tx, id, 0));
            rt.frame(0.016);
            let block = el(&rt, "viewer-loading").rect;
            tell(&mut rt, Event::Picture(sha, crate::attach::full(&png)));
            rt.frame(0.016);
            let image = el(&rt, "viewer-image").rect;
            assert!(
                (block[2] - image[2]).abs() <= 2.0 && (block[3] - image[3]).abs() <= 2.0,
                "{w}×{h} in {size:?}: block {}×{}, image {}×{}",
                block[2],
                block[3],
                image[2],
                image[3]
            );
        }
    }
}

/// Without a thumbnail (the icon stayed), the block keeps its fixed size.
#[test]
fn the_loading_block_without_a_thumbnail_keeps_its_fixed_size() {
    let (mut rt, id, _, _) = window(1);
    rt.update(|s, _| s.chat.stream.thumbs.clear());
    rt.update(move |s, tx| {
        super::open(s, tx, id, 0);
        // The worker's answer has not arrived: the block stays.
        let v = s.viewer.as_mut().unwrap();
        v.pics.clear();
        v.pics.insert(v.images[0].clone(), Pic::Loading);
    });
    rt.frame(0.016);
    assert_eq!(el(&rt, "viewer-loading").rect[2..], [480.0, 320.0]);
}

/// Only the shown image and its two neighbours stay decoded.
#[test]
fn walking_keeps_only_the_image_and_its_two_neighbours_decoded() {
    let (mut rt, id, shas, _) = window(6);
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    for step in 0..shas.len() + 2 {
        ready(&mut rt);
        let v = rt.state.viewer.as_ref().unwrap();
        let n = shas.len();
        let keep: Vec<&String> = [(v.at + n - 1) % n, v.at, (v.at + 1) % n]
            .iter()
            .map(|i| &shas[*i])
            .collect();
        assert!(
            v.pics.keys().all(|k| keep.contains(&k)),
            "step {step}, at {}: {} decoded",
            v.at,
            v.pics.len()
        );
        assert!(v.pics.len() <= 3);
        press(&mut rt, Key::Right, Mods::default());
    }
}

/// The screen reader hears «Imagem 2 de 3», changing with the arrows; one image has no counter.
#[test]
fn the_image_says_which_one_it_is_and_a_single_one_says_nothing_of_a_count() {
    let (mut rt, id, _, _) = window(3);
    crate::testing::click(&mut rt, &thumb_key(id, 1));
    ready(&mut rt);
    rt.frame(0.016);
    assert_eq!(
        el(&rt, "viewer-image").label.as_deref(),
        Some("Imagem 2 de 3")
    );
    press(&mut rt, Key::Right, Mods::default());
    ready(&mut rt);
    rt.frame(0.016);
    assert_eq!(
        el(&rt, "viewer-image").label.as_deref(),
        Some("Imagem 3 de 3")
    );

    let (mut one, id, _, _) = window(1);
    assert_eq!(
        el(&one, &thumb_key(id, 0)).label.as_deref(),
        Some("Abrir a imagem"),
        "no «1 de 1»"
    );
    crate::testing::click(&mut one, &thumb_key(id, 0));
    ready(&mut one);
    one.frame(0.016);
    assert_eq!(el(&one, "viewer-image").label.as_deref(), Some("Imagem"));
}

/// The note that is open in the viewer is deleted: the viewer closes and the focus goes home.
#[test]
fn deleting_the_note_of_the_open_image_closes_the_viewer_and_the_focus_goes_home() {
    let (mut rt, id, _, _) = window(2);
    crate::testing::click(&mut rt, &thumb_key(id, 1));
    assert!(rt.state.viewer.is_some());
    tell(&mut rt, Event::Removed(id));
    assert!(rt.state.viewer.is_none(), "closed");
    assert!(rt.find("viewer-dialog").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("field"), "focus_home");

    // Another note's removal leaves it alone.
    let (mut rt, id, _, _) = window(2);
    crate::testing::click(&mut rt, &thumb_key(id, 0));
    tell(&mut rt, Event::Removed(MessageId::new(chrono::Utc::now())));
    assert!(rt.state.viewer.is_some());
}
