//! Board 02: o chat sem mensagens e sem projetos.

use rune::{El, ScrollSpec, col, el, text};

use super::parts::{chip, kbd_pill};
use crate::i18n::T;
use crate::theme::{Theme, size, space, type_};

/// O lugar do fluxo quando ainda não há mensagens: a orientação, no fim.
/// `top`: o cartão da primeira abertura, no alto; numa janela baixa, os dois rolam.
pub(crate) fn stream(t: &Theme, tr: &T, top: Option<El>) -> El {
    col()
        .key("stream")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .min_h_frac(1.0)
                .items_center()
                .px(space::S24)
                .children(top)
                .child(el().grow(1.0))
                .child(guide(t, tr)),
        )
}

/// Antes da primeira leitura: nada; se ela falhou, por quê (o pedido de 60 s lê de novo).
pub(crate) fn not_loaded(chat: &crate::state::Chat, t: &Theme, tr: &T) -> El {
    let mut c = col()
        .key("stream")
        .grow(1.0)
        .min_h(0.0)
        .justify_end()
        .items_center()
        .px(space::S24);
    if chat.shell.load_failed {
        c = c.child(
            text(tr.load_failed())
                .key("load-failed")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap()
                .w_full()
                .max_w(size::EMPTY)
                .pb(space::S32),
        );
    }
    c
}

/// A orientação: título, o que o ibid faz, uma nota de exemplo e como marcar.
fn guide(t: &Theme, tr: &T) -> El {
    let (before, person, middle, project) = (
        tr.example_before(),
        tr.example_person(),
        tr.example_middle(),
        tr.example_project(),
    );
    let example = [before, person, middle, project].concat();
    let p_at = before.len();
    let m_at = p_at + person.len() + middle.len();
    let hint = [tr.hash(), tr.tag_project(), tr.at(), tr.tag_person()].concat();
    let at_at = tr.hash().len() + tr.tag_project().len();
    col()
        .key("empty")
        .w_full()
        .max_w(size::EMPTY)
        .pt(space::S32)
        .pb(space::S32 + space::S8)
        .child(
            text(tr.empty_title())
                .key("empty-title")
                .font(type_::TITLE)
                .color(t.text)
                .wrap(),
        )
        .child(
            text(tr.empty_body())
                .key("empty-body")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap()
                .mt(space::S8),
        )
        .child(
            text(example)
                .key("empty-example")
                .font(type_::BODY)
                .color(t.text)
                .wrap()
                .mt(space::S16)
                .pills([
                    (p_at..p_at + person.len(), chip(t)),
                    (m_at..m_at + project.len(), chip(t)),
                ]),
        )
        .child(
            text(hint)
                .key("empty-hint")
                .font(type_::BODY)
                .color(t.text_muted)
                .wrap()
                .mt(space::S16)
                .pills([
                    (0..tr.hash().len(), kbd_pill(t)),
                    (at_at..at_at + tr.at().len(), kbd_pill(t)),
                ]),
        )
}

#[cfg(test)]
mod tests {
    use crate::app::SANS;
    use crate::i18n::Lang;
    use crate::testing::{chat_state, el, rt, rt_sized, text_of};
    use crate::theme::theme;

    #[test]
    fn the_empty_chat_shows_the_heading_the_example_and_the_hint_of_board_02() {
        let rt = rt(chat_state(crate::state::Chat {
            shell: crate::state::Shell {
                loaded: true,
                ..Default::default()
            },
            ..Default::default()
        }));
        assert_eq!(
            text_of(&rt, "empty-title"),
            "Escreva como você escreveria no Slack"
        );
        assert_eq!(
            el(&rt, "empty-title")
                .text_style
                .and_then(|s| s.family)
                .as_deref(),
            Some(SANS)
        );
        assert!(text_of(&rt, "empty-body").starts_with("O ibid guarda a mensagem e organiza"));
        assert_eq!(
            text_of(&rt, "empty-example"),
            "mudamos pra sqlite, o @João revê até sexta #notas"
        );
        assert!(
            text_of(&rt, "empty-hint")
                .starts_with("# marca um projeto, issue ou PR. @ marca uma pessoa.")
        );
        for key in [
            "sidebar",
            "brand",
            "nav-chat",
            "nav-inbox",
            "projects-head",
            "composer",
        ] {
            assert!(rt.find(key).is_some(), "falta «{key}»");
        }
        assert!(
            rt.find("nav-settings").is_some(),
            "«Ajustes» no pé da barra"
        );
        for key in ["find", "nav-new-project"] {
            assert!(
                rt.find(key).is_none(),
                "«{key}» ainda não funciona e não aparece"
            );
        }
        assert_eq!(
            el(&rt, "nav-chat").fill.hex(),
            theme(false).tint_selected.hex(),
            "selecionado é só o fundo"
        );
        let sidebar = rt.presented("sidebar").unwrap().0;
        assert_eq!(sidebar[2], 240.0);
        let (title, composer) = (
            rt.presented("empty-title").unwrap().0,
            rt.presented("composer").unwrap().0,
        );
        assert!(title[1] < composer[1], "a orientação fica acima do campo");
        assert!(
            composer[1] + composer[3] <= 800.0 - 16.0 + 0.5,
            "o campo fica no fim da janela: {composer:?}"
        );
    }

    #[test]
    fn in_a_narrow_window_the_hint_shrinks_and_the_send_button_stays_inside_the_field() {
        let rt = rt_sized(
            chat_state(crate::state::Chat {
                shell: crate::state::Shell {
                    loaded: true,
                    ..Default::default()
                },
                ..Default::default()
            }),
            (720.0, 480.0),
            false,
        );
        let composer = rt.presented("composer").unwrap().0;
        let send = rt.presented("send").unwrap().0;
        let hint = rt.presented("composer-hint").unwrap().0;
        assert!(
            send[0] + send[2] <= composer[0] + composer[2],
            "enviar dentro da borda: {send:?} {composer:?}"
        );
        assert!(
            hint[0] + hint[2] <= send[0],
            "a dica não passa por baixo do botão: {hint:?} {send:?}"
        );
    }

    #[test]
    fn the_empty_chat_speaks_english_from_the_locale() {
        let mut s = chat_state(crate::state::Chat {
            shell: crate::state::Shell {
                loaded: true,
                ..Default::default()
            },
            ..Default::default()
        });
        s.lang = Lang::En;
        let rt = rt(s);
        assert_eq!(
            text_of(&rt, "empty-title"),
            "Write the way you would in Slack"
        );
        assert_eq!(text_of(&rt, "nav-inbox"), "Notes without a project");
    }
}
