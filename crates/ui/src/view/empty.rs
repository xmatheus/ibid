//! Board 02: o chat sem mensagens e sem projetos.

use rune::{El, col, el, icon, row, text};

use super::{chip, kbd, kbd_pill, sidebar, strong};
use crate::i18n::T;
use crate::icons;
use crate::theme::{Theme, radius, size, space, type_};

pub fn view(t: &Theme, tr: &T) -> El {
    let main = col()
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .child(
            col()
                .key("stream")
                .grow(1.0)
                .min_h(0.0)
                .justify_end()
                .items_center()
                .px(space::S24)
                .child(guide(t, tr)),
        )
        .child(
            col()
                .items_center()
                .px(space::S24)
                .pt(space::S8)
                .pb(space::S16)
                .child(composer(t, tr)),
        );
    row().w_full().h_full().child(sidebar(t, tr)).child(main)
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

/// O campo de escrever como o board mostra, ainda parado: a escrita de verdade vem depois.
fn composer(t: &Theme, tr: &T) -> El {
    let input = row()
        .px(space::S16)
        .pt(space::S16)
        .pb(space::S4)
        .min_h(size::INPUT_MIN)
        .child(
            text(tr.placeholder())
                .font(type_::BODY)
                .color(t.text_placeholder),
        );
    let attach = row()
        .h(size::CONTROL)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .child(icon(&icons::CLIP, size::ICON).color(t.text))
        .child(text(tr.attach()).font(type_::SMALL).color(t.text));
    let hint_text = |s: &'static str| text(s).font(type_::HINT).color(t.text_muted);
    // `.hint { overflow: hidden }`: numa janela estreita é ela que encolhe, não o botão de enviar.
    let hint = row()
        .key("composer-hint")
        .shrink()
        .min_w(0.0)
        .clip_x()
        .items_center()
        .gap(space::S8)
        .child(kbd(t, tr.hash()))
        .child(hint_text(tr.hint_project()))
        .child(kbd(t, tr.at()))
        .child(hint_text(tr.hint_person()))
        .child(kbd(t, tr.shift_enter()))
        .child(hint_text(tr.hint_newline()));
    // Botão principal desabilitado: o campo está vazio.
    let send = row()
        .key("send")
        .role("button")
        .label(tr.send())
        .disabled(true)
        .h(size::CONTROL)
        .px(space::S16)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .fill(t.fill_2)
        .child(
            text(tr.send())
                .font(strong(type_::SMALL))
                .color(t.text_disabled),
        )
        .child(text(tr.enter()).font(type_::SMALL).color(t.text_disabled));
    let bar = row()
        .items_center()
        .gap(space::S8)
        .padding(space::S8)
        .child(attach)
        .child(hint)
        .child(el().grow(1.0))
        .child(send);
    col()
        .key("composer")
        .w_full()
        .max_w(size::CONTENT)
        .border(size::STROKE, t.border)
        .radius(radius::LG)
        .fill(t.surface)
        .child(input)
        .child(bar)
}

#[cfg(test)]
mod tests {
    use crate::app::SANS;
    use crate::i18n::Lang;
    use crate::state::{Chat, Screen};
    use crate::testing::{el, rt, rt_sized, state, text_of};
    use crate::theme::theme;

    #[test]
    fn the_empty_chat_shows_the_heading_the_example_and_the_hint_of_board_02() {
        let rt = rt(state(Screen::Chat(Chat::default())));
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
        for key in ["find", "nav-new-project", "nav-settings"] {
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
        let rt = rt_sized(state(Screen::Chat(Chat::default())), (720.0, 480.0), false);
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
        let mut s = state(Screen::Chat(Chat::default()));
        s.lang = Lang::En;
        let rt = rt(s);
        assert_eq!(
            text_of(&rt, "empty-title"),
            "Write the way you would in Slack"
        );
        assert_eq!(text_of(&rt, "nav-inbox"), "Notes without a project");
    }
}
