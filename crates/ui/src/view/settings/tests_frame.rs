//! Settings take up the whole window: no compose field, which belongs to the chat and the pages.

use rune::{Key, Mods, Runtime};

use crate::boards_test::scene;
use crate::i18n::Lang;
use crate::nav::{Dest, go};
use crate::state::State;
use crate::testing::{click, el, press, tab_to, typ};
use crate::theme::size::MIN_WINDOW;

/// The compose-field pieces: the field, «Anexar», «Enviar», the keys and the model button.
const COMPOSER: &[&str] = &[
    "composer",
    "field",
    "attach",
    "send",
    "hints",
    "model-button",
    "sent",
];

const SIZES: [(f32, f32); 2] = [crate::app::SIZE, MIN_WINDOW];

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

#[test]
fn the_settings_screen_has_no_writing_field_in_both_sizes() {
    for size in SIZES {
        for dark in [false, true] {
            let rt = scene("ajustes-orientacoes", Lang::Pt, size, dark);
            for e in rt.elements() {
                let k = e.key.unwrap_or_default();
                assert!(
                    !COMPOSER
                        .iter()
                        .any(|c| k == *c || k.starts_with(&format!("{c}-"))),
                    "«{k}» of the field in settings, at {size:?}"
                );
            }
        }
    }
}

#[test]
fn the_settings_page_takes_the_full_height_and_the_end_of_the_section_scrolls_into_view() {
    for size in SIZES {
        let mut rt = scene("ajustes-orientacoes", Lang::Pt, size, false);
        let page = el(&rt, "page").rect;
        assert!(
            (page[1] + page[3] - size.1).abs() < 0.5,
            "the page goes to the end of the window, at {size:?}: {page:?}"
        );
        rt.update(|_, tx| tx.scroll_into_view("guidance-bar"));
        for _ in 0..30 {
            rt.frame(0.016);
        }
        let page = el(&rt, "page").rect;
        let last = el(&rt, "guidance-bar").rect;
        assert!(
            last[1] + last[3] <= page[1] + page[3] + 0.5,
            "the bar whole in view, at {size:?}: {last:?} in {page:?}"
        );
    }
}

#[test]
fn opening_settings_focuses_its_section_row_not_the_field() {
    let mut rt = scene("ajustes-modelo", Lang::Pt, crate::app::SIZE, false);
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-model"));
    // Esc with focus in the sidebar goes back to the page, not to a field that isn't there.
    tab_to(&mut rt, "nav-chat");
    press(&mut rt, Key::Escape, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("settings-sec-model"));
}

#[test]
fn a_draft_typed_in_the_chat_is_still_there_after_settings() {
    let mut rt = scene("padrao", Lang::Pt, crate::app::SIZE, false);
    click(&mut rt, "field");
    typ(&mut rt, "rascunho da migração");
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    assert!(rt.find("field").is_none());
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    assert_eq!(
        rt.state.chat.composer.field.text, "rascunho da migração",
        "the draft stayed"
    );
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}
