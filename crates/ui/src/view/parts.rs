//! As peças pequenas da guia (`components.css`) que as telas repetem.

use rune::tok::TextStyle;
use rune::{
    El, LoopSpec, PillStyle, Pixels, Span, SurfaceFit, TextDecoration, Tx, col, el, icon, rich,
    row, text,
};

pub(crate) use super::button::{Button, Kind, Size};
use crate::icons;
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

thread_local! {
    /// Montando as peças de uma mensagem sem o foco: os controles dela ficam fora do Tab.
    static TAB_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Monta `f` com os controles fora do Tab (`off`), ainda clicáveis e lidos pelo leitor de tela:
/// no fluxo, só os da mensagem com o foco entram no Tab.
pub(crate) fn outside_tab<R>(off: bool, f: impl FnOnce() -> R) -> R {
    // Volta ao que era mesmo se `f` entrar em pânico.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            TAB_OFF.set(self.0);
        }
    }
    let _restore = Restore(TAB_OFF.replace(off));
    f()
}

/// Um controle no Tab, a não ser dentro de `outside_tab`.
pub(crate) fn tab_stop(e: El) -> El {
    if TAB_OFF.get() { e.tab_index(-1) } else { e }
}

pub(crate) const fn strong(style: TextStyle) -> TextStyle {
    TextStyle {
        weight: type_::STRONG,
        ..style
    }
}

/// `.btn.sm.plain` só com o ícone: 24×24; `name` é o que o leitor de tela diz.
pub(crate) fn icon_button(t: &Theme, key: &str, ic: &'static rune::Icon, name: &str) -> El {
    tab_stop(row())
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .w(size::CONTROL_SM)
        .h(size::CONTROL_SM)
        .radius(radius::MD)
        .center()
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(ic, size::ICON).color(t.text_muted))
}

/// `.thumb .x`: o × redondo de 20 no canto de uma miniatura; `name` é o que o leitor de tela diz.
pub(crate) fn thumb_x(t: &Theme, key: &str, name: &str) -> El {
    tab_stop(row())
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .absolute(
            size::THUMB_W - size::THUMB_X + size::THUMB_X_OUT,
            -size::THUMB_X_OUT,
        )
        .w(size::THUMB_X)
        .h(size::THUMB_X)
        .radius(radius::FULL)
        .fill(t.surface)
        .border(size::STROKE, t.border)
        .hover_border(t.border_hover)
        .center()
        .child(icon(&icons::CLOSE, size::THUMB_X_ICON).color(t.text))
}

/// `.link.neutral`: navega ou abre, sublinhado; Enter aperta. Desligado (`.link.is-disabled`),
/// na cor de texto desligado, com o sublinhado da linha, fora do Tab.
pub(crate) fn link(t: &Theme, key: &str, label: String, disabled: bool) -> El {
    let len = label.len();
    let (ink, line) = if disabled {
        (t.text_disabled, t.divider)
    } else {
        (t.text_muted, t.border_hover)
    };
    let l = text(label)
        .key(key)
        .role("link")
        .font(type_::SMALL)
        .color(ink)
        .text_decoration(TextDecoration::underline(0..len).color(line).offset(3.0));
    if disabled {
        l.disabled(true)
    } else {
        tab_stop(l).focusable(true).press_on_return().focus_ring(
            size::FOCUS_RING,
            size::FOCUS_OFFSET,
            t.focus,
        )
    }
}

/// Um texto (ou uma linha) que se aperta como link, sem mudar como aparece: papel `link`, no Tab,
/// Enter aperta, o anel do foco pelo teclado.
pub(crate) fn as_link(t: &Theme, el: El) -> El {
    tab_stop(el)
        .role("link")
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
}

/// Uma linha que leva a outra tela (`.nav-item`): papel `link`, no Tab, Enter aperta; o fundo
/// ao passar, menos na selecionada, que já tem o seu.
pub(crate) fn nav_link(t: &Theme, row_: El, selected: bool) -> El {
    let l = row_
        .role("link")
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus);
    if selected {
        l.current(rune::Current::Page)
    } else {
        l.hover_fill(t.tint_hover).press_fill(t.tint_pressed)
    }
}

/// `.status` com um erro: a etiqueta vermelha (de chave `key`), o porquê e a ação; 24 de altura
/// mínima, quebrando a linha. A linha não tem chave: quem a usa dá a sua.
pub(crate) fn error_row(t: &Theme, key: &str, tag_: &str, reason: El, action: Option<El>) -> El {
    row()
        .min_h(size::STATUS)
        .gap(space::S8)
        .items_center()
        .flex_wrap()
        .child(tag(t, Tag::Danger, key, tag_.to_owned()))
        // Encolhe para quebrar dentro da linha, em vez de passar da janela.
        .child(reason.min_w(0.0).shrink())
        .children(action)
}

/// `.field`: a borda, o raio e o fundo de um campo, com o foco, o erro e o desligado; `area`
/// é a caixa alta de várias linhas (`.field.is-area`).
#[derive(Clone, Copy, Default)]
pub(crate) struct FieldLook {
    pub focused: bool,
    pub error: bool,
    pub disabled: bool,
    pub area: bool,
}

pub(crate) fn field_box(t: &Theme, key: &str, look: FieldLook, child: El) -> El {
    let edge = if look.error {
        t.danger
    } else if look.focused {
        t.focus
    } else {
        t.border
    };
    let b = col()
        .key(key)
        .border(size::STROKE, edge)
        .radius(radius::MD)
        .fill(if look.disabled { t.fill_1 } else { t.surface });
    let b = if look.area {
        b.w_full().h(size::AREA).px(space::S16).py(space::S8)
    } else {
        b.grow(1.0)
            .min_w(0.0)
            .min_h(size::CONTROL)
            .px(space::S8)
            .py(space::S4 - size::STROKE)
    };
    // No foco ou com erro, a borda não muda ao passar.
    let b = if look.disabled {
        b
    } else if look.error || look.focused {
        b.hover_border(edge)
    } else {
        b.hover_border(t.border_hover)
    };
    b.child(child)
}

/// `.scrim`: o véu sobre a janela inteira, com `child` no meio, ou a `top` do alto
/// (`.scrim.is-top`). O véu não é lido; `child` é.
pub(crate) fn scrim(t: &Theme, key: &str, top: Option<f32>, child: El) -> El {
    // A camada guarda 16 das bordas da janela, para o painel nunca encostar nelas.
    let layer = col()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(space::S16);
    let layer = if let Some(top) = top {
        layer.pt(top).items_center()
    } else {
        layer.center()
    };
    el().key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(t.overlay)
                .a11y_hidden(),
        )
        .child(layer.child(child))
}

/// `.hint`: cada tecla e a palavra dela, 12/16, numa linha só, cortada no fim. A palavra `i`
/// tem a chave `{key}-{i}`.
pub(crate) fn key_hints(t: &Theme, key: &str, pairs: &[(&str, &str)]) -> El {
    row()
        .key(key)
        .shrink()
        .min_w(0.0)
        .clip_x()
        .items_center()
        .gap(space::S8)
        .children(pairs.iter().enumerate().flat_map(|(i, (cap, word))| {
            [
                kbd(t, cap),
                text(word.to_string())
                    .key(format!("{key}-{i}"))
                    .font(type_::HINT)
                    .color(t.text_muted),
            ]
        }))
}

/// Um comando para copiar: mono 13/20, selecionável.
pub(crate) fn command(t: &Theme, key: &str, line: &str) -> El {
    text(line.to_owned())
        .key(key)
        .font(type_::MONO)
        .color(t.text)
        .selectable(true)
}

/// A largura do «Copiar» de um bloco de comando: «Copiado» cabe nela, e o bloco não muda de
/// tamanho ao trocar.
const COPY_W: f32 = space::S64 + space::S32;

/// Os comandos entre crases de uma frase (os do próprio `gh` já vêm sem crase), na ordem.
pub(crate) fn commands_in(sentence: &str) -> Vec<String> {
    sentence
        .split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// As frases de `sentence` sem as que trazem um comando (entre crases): onde o comando não tem
/// bloco de copiar, a nota diz o que houve e aponta onde ele está.
pub(crate) fn without_commands(sentence: &str) -> String {
    sentence
        .split_inclusive(". ")
        .map(str::trim)
        .filter(|s| !s.contains('`'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Um bloco para copiar por comando da frase, com as chaves `{prefix}-0`, `{prefix}-1`…
pub(crate) fn command_copies(
    t: &Theme,
    tr: &crate::i18n::T,
    copied: Option<&crate::clip::Copied>,
    prefix: &str,
    sentence: &str,
) -> Vec<El> {
    commands_in(sentence)
        .iter()
        .enumerate()
        .map(|(i, c)| command_copy(t, tr, copied, &format!("{prefix}-{i}"), c))
        .collect()
}

/// Um comando para rodar fora do ibid, num terminal: mono 13/20, selecionável, num bloco com
/// fundo, e «Copiar» ao lado. Copiado, o botão diz «Copiado» por dois segundos (e o leitor de
/// tela ouve), sem mudar de tamanho; recusado pela área de transferência, «Não copiado».
/// `copied`: o bloco copiado agora.
pub(crate) fn command_copy(
    t: &Theme,
    tr: &crate::i18n::T,
    copied: Option<&crate::clip::Copied>,
    key: &str,
    line: &str,
) -> El {
    let done = copied.filter(|c| c.key == key).map(|c| c.ok);
    let shown = match done {
        Some(true) => tr.copied(),
        Some(false) => tr.not_copied(),
        None => tr.copy(),
    };
    let button_key = format!("{key}-copy");
    let (k, l) = (key.to_owned(), line.to_owned());
    let button = Button::new(&button_key, shown)
        .kind(Kind::Plain)
        .icon(if done == Some(true) {
            &icons::CHECK
        } else {
            &icons::COPY
        })
        .on_press(move |s: &mut State, tx: &mut Tx| crate::clip::copy(s, tx, &k, &l))
        .el(t)
        .label(tr.copy_command())
        .w(COPY_W)
        .justify_center();
    row()
        .key(key)
        .w_full()
        .min_h(size::CONTROL)
        .pl(space::S8)
        .pr(space::S4)
        .gap(space::S8)
        .items_center()
        .fill(t.fill_1)
        .radius(radius::MD)
        .child(
            command(t, &format!("{key}-text"), line)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
        .child(button)
}

pub(crate) enum Tag {
    Neutral,
    /// `.tag.warn`: talvez vencido.
    Warn,
    Danger,
    /// `.tag.success`; a primeira a usar é a tela da etapa 6.
    #[allow(dead_code)]
    Success,
}

/// `.tag`: etiqueta de estado, 12/20; cor só quando há um problema.
pub(crate) fn tag(t: &Theme, kind: Tag, key: &str, label: String) -> El {
    let (fill, ink) = match kind {
        Tag::Neutral => (t.fill_1, t.text_muted),
        Tag::Warn => (t.warn_bg, t.warn_text),
        Tag::Danger => (t.danger_bg, t.danger_text),
        Tag::Success => (t.success_bg, t.success_text),
    };
    row()
        .key(key)
        .px(space::S8)
        .radius(radius::SM)
        .fill(fill)
        .child(text(label).font(type_::TAG).color(ink))
}

/// `.kbd`: tecla de atalho com borda.
pub(crate) fn kbd(t: &Theme, label: &str) -> El {
    row()
        .border(size::STROKE, t.border)
        .radius(radius::SM)
        .px(space::S4)
        .child(text(label.to_owned()).font(type_::KBD).color(t.text_muted))
}

/// `.chip` dentro de um texto corrido.
pub(crate) fn chip(t: &Theme) -> PillStyle {
    PillStyle::new()
        .bg(t.fill_2)
        .fg(t.text)
        .radius(radius::SM)
        .pad_x(space::S4)
        // `.chip` não tem margem: o espaço em volta é o do próprio texto.
        .margin_x(0.0)
}

/// `.kbd` dentro de um texto corrido: só a borda, na letra do texto.
pub(crate) fn kbd_pill(t: &Theme) -> PillStyle {
    PillStyle::new()
        .bg(t.surface)
        .ring(t.border, size::STROKE)
        .fg(t.text_muted)
        .radius(radius::SM)
        .pad_x(space::S4)
}

/// `.thumb`: a miniatura de uma imagem, 96×64, cortada para cobrir; sem ela, o ícone.
pub(crate) fn thumb(t: &Theme, key: &str, label: &str, pixels: Option<&Pixels>) -> El {
    let b = row()
        .key(key)
        .role("img")
        .label(label)
        .w(size::THUMB_W)
        .h(size::THUMB_H)
        .radius(radius::MD)
        .border(size::STROKE, t.border)
        .fill(t.fill_2)
        // A imagem fica dentro da borda.
        .padding(size::STROKE)
        .center();
    match pixels {
        Some(px) => b.child(
            el().w_full()
                .h_full()
                .radius(radius::MD - size::STROKE)
                .clip_rounded(radius::MD - size::STROKE)
                .pixels_fit(px, SurfaceFit::Fill),
        ),
        None => b.child(icon(&icons::IMAGE, size::ICON).color(t.text_muted)),
    }
}

/// `.spin`: o anel girando, na cor do texto ao lado, a 70 %.
pub(crate) fn spinner(t: &Theme, key: &str) -> El {
    icon(&icons::SPIN, size::SPIN)
        .key(key)
        .color(t.text_muted)
        .opacity(0.7)
        .looping(LoopSpec::rotation(1.0))
}

/// Uma frase com comandos entre crases (as de `i18n`; as do `gh` chegam como `GH_TICK`): sem as crases, os comandos em mono, e a
/// frase inteira selecionável, para copiar; quebra a linha, nunca corta. Os comandos são mono
/// como os de `command`, mas no tamanho e na cor da frase (12 na barra lateral, 13 na lista).
pub(crate) fn with_commands(sentence: &str) -> El {
    let mut plain = String::new();
    let mut spans = Vec::new();
    for (i, part) in sentence.split('`').enumerate() {
        // As crases do próprio `gh` voltam a ser crases, sem comando.
        let part = part.replace(crate::i18n::GH_TICK, "`");
        if i % 2 == 1 {
            spans.push(Span::new(plain.len(), plain.len() + part.len()).mono());
        }
        plain.push_str(&part);
    }
    rich(plain, spans).selectable(true)
}

/// `.find`: o controle de 32 com borda que abre a busca, com a tecla `Ctrl K`.
pub(crate) fn find_control(t: &Theme, tr: &crate::i18n::T, key: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(tr.find_control())
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .h(size::CONTROL)
        .min_w(0.0)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .radius(radius::MD)
        .fill(t.surface)
        .border(size::STROKE, t.border)
        .hover_border(t.border_hover)
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_placeholder))
        .child(
            text(tr.find_control())
                .font(type_::SMALL)
                .color(t.text_placeholder)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(kbd(t, tr.ctrl_k()))
        .on_press(|s: &mut State, tx: &mut Tx| crate::screens::palette::open(s, tx))
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods, col, text};

    use super::{Button, error_row, icon_button, link};
    use crate::icons;

    /// Sem bloco de copiar, a nota fica sem as frases dos comandos.
    #[test]
    fn a_note_without_commands_keeps_only_the_sentences_without_one() {
        assert_eq!(
            super::without_commands(
                "Não foi possível ler a/b: o gh está sem login. Rode `gh auth login` e tente de novo. Lidos às 14h18."
            ),
            "Não foi possível ler a/b: o gh está sem login. Lidos às 14h18."
        );
        assert_eq!(
            super::without_commands("Sem comando aqui."),
            "Sem comando aqui."
        );
    }

    /// Um pânico dentro de `outside_tab` não deixa os controles de fora do Tab para sempre.
    #[test]
    fn outside_tab_comes_back_even_after_a_panic() {
        let hit = std::panic::catch_unwind(|| super::outside_tab(true, || panic!("no meio")));
        assert!(hit.is_err());
        assert!(!super::TAB_OFF.get(), "o Tab volta");
    }
    use crate::testing::probe::{el, inside, probe};
    use crate::theme::{size, theme, type_};

    #[test]
    fn an_icon_button_is_24_square_and_names_itself() {
        let rt = probe(
            |t| icon_button(t, "more", &icons::MORE, "Mais ações"),
            (320.0, 120.0),
        );
        let b = el(&rt, "more");
        assert_eq!((b.rect[2], b.rect[3]), (size::CONTROL_SM, size::CONTROL_SM));
        assert_eq!(b.role, "button");
        assert_eq!(b.label.as_deref(), Some("Mais ações"));
        assert_eq!(b.accessible_name.as_deref(), Some("Mais ações"));
        assert!(b.focusable);
    }

    #[test]
    fn a_long_error_wraps_and_keeps_its_action_inside_a_720_window() {
        let rt = probe(
            |t| {
                error_row(
                    t,
                    "erro",
                    "Não guardada",
                    text("A migração não foi guardada porque o banco não respondeu a tempo; a ação continua no campo e não é só tentar de novo mais tarde, é conferir o disco.")
                        .key("erro-why")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .min_w(0.0)
                        .wrap(),
                    Some(Button::new("erro-retry", "Tentar de novo").el(t)),
                )
                .key("erro-row")
                // Como na coluna de uma mensagem: a linha tem a largura dela.
                .w_full()
            },
            size::MIN_WINDOW,
        );
        let window = [0.0, 0.0, size::MIN_WINDOW.0, size::MIN_WINDOW.1];
        let row = el(&rt, "erro-row");
        assert!(row.rect[3] >= size::STATUS, "pelo menos 24 de altura");
        assert!(
            el(&rt, "erro-why").rect[3] > type_::SMALL.line_height,
            "a frase quebra"
        );
        assert!(
            inside(window, el(&rt, "erro-retry").rect),
            "a ação fica na janela"
        );
        assert!(inside(window, row.rect));
        let tag = el(&rt, "erro");
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.path.starts_with(&tag.path) && e.text.as_deref() == Some("Não guardada")),
            "a etiqueta tem a chave"
        );
    }

    /// Sem ação, a etiqueta (20) e a frase de dica (16) dariam 20: `.status` pede 24.
    #[test]
    fn an_error_row_without_an_action_is_still_24_high() {
        let rt = probe(
            |t| {
                error_row(
                    t,
                    "erro",
                    "Não guardada",
                    text("o banco de notas não respondeu")
                        .font(type_::HINT)
                        .color(t.text_muted),
                    None,
                )
                .key("erro-row")
            },
            (320.0, 120.0),
        );
        assert!(el(&rt, "erro-row").rect[3] >= size::STATUS);
    }

    #[test]
    fn a_disabled_link_has_the_disabled_colour_and_is_no_tab_stop() {
        let mut rt = probe(
            |t| {
                col()
                    .child(link(t, "on", "Tentar".into(), false))
                    .child(link(t, "off", "Tentar".into(), true))
            },
            (320.0, 120.0),
        );
        let t = theme(false);
        let (on, off) = (el(&rt, "on"), el(&rt, "off"));
        assert_eq!((on.role, off.role), ("link", "link"));
        assert_eq!(off.text_color.map(|c| c.hex()), Some(t.text_disabled.hex()));
        assert_eq!(on.text_color.map(|c| c.hex()), Some(t.text_muted.hex()));
        assert!(off.disabled && !off.focusable && on.focusable);
        for _ in 0..3 {
            rt.key(KeyEvent {
                key: Key::Tab,
                mods: Mods::default(),
            });
            rt.frame(0.016);
            assert!(!el(&rt, "off").focused, "o desligado não entra no Tab");
        }
    }
}
