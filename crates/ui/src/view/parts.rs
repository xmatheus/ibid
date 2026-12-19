//! As peças pequenas da guia (`components.css`) que as telas repetem.

use rune::tok::TextStyle;
use rune::{
    El, LoopSpec, PillStyle, Pixels, Span, SurfaceFit, TextDecoration, el, icon, rich, row, text,
};

use crate::icons;
use crate::theme::{Theme, radius, size, space, type_};

pub(crate) const fn strong(style: TextStyle) -> TextStyle {
    TextStyle {
        weight: type_::STRONG,
        ..style
    }
}

pub(crate) enum Button {
    Primary,
    Bordered,
}

/// `.btn`: 32 de altura, texto 13, anel de foco só pelo teclado; Enter e Espaço apertam.
pub(crate) fn button(t: &Theme, kind: Button, key: &str, label: &'static str) -> El {
    let base = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(size::CONTROL)
        .px(space::S16)
        .radius(radius::MD)
        .items_center()
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus);
    match kind {
        Button::Primary => base
            .fill(t.primary)
            .hover_fill(t.primary_hover)
            .press_fill(t.primary_pressed)
            .child(text(label).font(strong(type_::SMALL)).color(t.on_primary)),
        Button::Bordered => base
            .fill(t.surface)
            .border(size::STROKE, t.border)
            .hover_border(t.border_hover)
            .press_fill(t.fill_1)
            .child(text(label).font(type_::SMALL).color(t.text)),
    }
}

/// `.btn.sm.bordered`: 24 de altura, texto 13; Enter e Espaço apertam.
pub(crate) fn button_sm(t: &Theme, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .h(size::CONTROL_SM)
        .px(space::S8)
        .radius(radius::MD)
        .items_center()
        .fill(t.surface)
        .border(size::STROKE, t.border)
        .hover_border(t.border_hover)
        .press_fill(t.fill_1)
        .child(text(label.to_owned()).font(type_::SMALL).color(t.text))
}

/// `.btn.sm.bordered.is-disabled`: o botão de uma ação que ainda não funciona nesta etapa.
pub(crate) fn button_sm_disabled(t: &Theme, key: &str, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .disabled(true)
        .h(size::CONTROL_SM)
        .px(space::S8)
        .radius(radius::MD)
        .items_center()
        .fill(t.surface)
        .border(size::STROKE, t.divider)
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(t.text_disabled),
        )
}

/// `.link.neutral`: navega ou abre, sublinhado; Enter aperta.
pub(crate) fn link(t: &Theme, key: &str, label: String) -> El {
    let len = label.len();
    text(label)
        .key(key)
        .role("link")
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .font(type_::SMALL)
        .color(t.text_muted)
        .text_decoration(
            TextDecoration::underline(0..len)
                .color(t.border_hover)
                .offset(3.0),
        )
}

/// `.link.is-disabled`: o link desligado, com a cor de texto desligado e o sublinhado da linha.
pub(crate) fn link_disabled(t: &Theme, key: &str, label: String) -> El {
    let len = label.len();
    text(label)
        .key(key)
        .role("link")
        .disabled(true)
        .font(type_::SMALL)
        .color(t.text_disabled)
        .text_decoration(
            TextDecoration::underline(0..len)
                .color(t.divider)
                .offset(3.0),
        )
}

pub(crate) enum Tag {
    Neutral,
    /// `.tag.warn`: talvez vencido.
    Warn,
    Danger,
}

/// `.tag`: etiqueta de estado, 12/20; cor só quando há um problema.
pub(crate) fn tag(t: &Theme, kind: Tag, key: &str, label: String) -> El {
    let (fill, ink) = match kind {
        Tag::Neutral => (t.fill_1, t.text_muted),
        Tag::Warn => (t.warn_bg, t.warn_text),
        Tag::Danger => (t.danger_bg, t.danger_text),
    };
    row()
        .key(key)
        .px(space::S8)
        .radius(radius::SM)
        .fill(fill)
        .child(text(label).font(type_::TAG).color(ink))
}

/// `.kbd`: tecla de atalho com borda.
pub(crate) fn kbd(t: &Theme, label: &'static str) -> El {
    row()
        .border(size::STROKE, t.border)
        .radius(radius::SM)
        .px(space::S4)
        .child(text(label).font(type_::KBD).color(t.text_muted))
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
/// frase inteira selecionável, para copiar; quebra a linha, nunca corta.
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
