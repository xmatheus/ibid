//! Os ajustes ocupam a janela inteira: sem o campo de escrever, que é do chat e das páginas.

use rune::{Key, Mods, Runtime};

use crate::boards_test::scene;
use crate::i18n::Lang;
use crate::nav::{Dest, go};
use crate::state::State;
use crate::testing::{click, el, press, tab_to, typ};
use crate::theme::size::MIN_WINDOW;

/// As peças do campo de escrever: o campo, «Anexar», «Enviar», as teclas e o botão do modelo.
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
            let rt = scene("ajustes", Lang::Pt, size, dark);
            for e in rt.elements() {
                let k = e.key.unwrap_or_default();
                assert!(
                    !COMPOSER
                        .iter()
                        .any(|c| k == *c || k.starts_with(&format!("{c}-"))),
                    "«{k}» do campo nos ajustes, a {size:?}"
                );
            }
        }
    }
}

#[test]
fn the_settings_page_takes_the_full_height_and_the_last_section_scrolls_into_view() {
    for size in SIZES {
        let mut rt = scene("ajustes", Lang::Pt, size, false);
        let page = el(&rt, "page").rect;
        assert!(
            (page[1] + page[3] - size.1).abs() < 0.5,
            "a página vai até o fim da janela, a {size:?}: {page:?}"
        );
        rt.update(|_, tx| tx.scroll_into_view("settings-data"));
        for _ in 0..30 {
            rt.frame(0.016);
        }
        let page = el(&rt, "page").rect;
        let last = el(&rt, "settings-data").rect;
        assert!(
            last[1] + last[3] <= page[1] + page[3] + 0.5,
            "Dados inteira à vista, a {size:?}: {last:?} em {page:?}"
        );
    }
}

#[test]
fn opening_settings_focuses_its_first_control_not_the_field() {
    let mut rt = scene("ajustes", Lang::Pt, crate::app::SIZE, false);
    rt.update(|s, tx| go(s, tx, Dest::Chat));
    rt.frame(0.016);
    rt.update(|s, tx| go(s, tx, Dest::Settings));
    rt.frame(0.016);
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("program-claude"));
    // Esc com o foco na barra lateral volta à página, não a um campo que não está lá.
    tab_to(&mut rt, "nav-chat");
    press(&mut rt, Key::Escape, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("program-claude"));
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
        "o rascunho ficou"
    );
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}
