//! As peças pequenas da guia (`components.css`) que as telas repetem.

use rune::tok::TextStyle;
use rune::{
    El, IntoPressHandler, LoopSpec, PillStyle, Pixels, Span, SurfaceFit, TextDecoration, TxHandler,
    col, el, icon, rich, row, text,
};

use crate::icons;
use crate::theme::{Theme, radius, size, space, type_};

pub(crate) const fn strong(style: TextStyle) -> TextStyle {
    TextStyle {
        weight: type_::STRONG,
        ..style
    }
}

/// `.btn.primary`, `.btn.bordered`, `.btn.plain` e o destrutivo (`.btn.danger`: com borda, só
/// o texto vermelho).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Primary,
    Bordered,
    Plain,
    Danger,
}

/// `.btn` (32 de altura, 16 dos lados) e `.btn.sm` (24, 8 dos lados).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Size {
    Md,
    Sm,
}

/// `.btn`: texto 13, anel de foco só pelo teclado; Enter e Espaço apertam. Sem `kind` e
/// `size`, `.btn.sm.bordered`.
pub(crate) struct Button<'a> {
    key: &'a str,
    label: &'a str,
    kind: Kind,
    size: Size,
    disabled: bool,
    loading: bool,
    pressed: bool,
    cap: Option<&'static str>,
    icon: Option<&'static rune::Icon>,
    trailing: Option<&'static rune::Icon>,
    on_press: Option<TxHandler>,
}

impl<'a> Button<'a> {
    pub fn new(key: &'a str, label: &'a str) -> Self {
        Self {
            key,
            label,
            kind: Kind::Bordered,
            size: Size::Sm,
            disabled: false,
            loading: false,
            pressed: false,
            cap: None,
            icon: None,
            trailing: None,
            on_press: None,
        }
    }

    pub fn kind(self, kind: Kind) -> Self {
        Self { kind, ..self }
    }

    pub fn size(self, size: Size) -> Self {
        Self { size, ..self }
    }

    /// `.is-disabled`: sem foco, sem aperto, nas cores de desligado.
    pub fn disabled(self, yes: bool) -> Self {
        Self {
            disabled: yes,
            ..self
        }
    }

    /// `.is-loading`: o rótulo e a tecla somem sob o anel de 12, na mesma largura; não aperta.
    // As telas novas do plano 4 usam; nenhuma vista de hoje.
    #[allow(dead_code)]
    pub fn loading(self, yes: bool) -> Self {
        Self {
            loading: yes,
            ..self
        }
    }

    /// `.is-pressed`: o menu que ele abriu está à mostra.
    // As telas novas do plano 4 usam; nenhuma vista de hoje.
    #[allow(dead_code)]
    pub fn pressed(self, yes: bool) -> Self {
        Self {
            pressed: yes,
            ..self
        }
    }

    /// A tecla depois do rótulo; no principal, só o símbolo, sem caixa.
    pub fn cap(self, key: &'static str) -> Self {
        Self {
            cap: Some(key),
            ..self
        }
    }

    pub fn icon(self, icon: &'static rune::Icon) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }

    // As telas novas do plano 4 usam; nenhuma vista de hoje.
    #[allow(dead_code)]
    pub fn trailing(self, icon: &'static rune::Icon) -> Self {
        Self {
            trailing: Some(icon),
            ..self
        }
    }

    /// O que o aperto faz; desligado ou carregando, nada.
    pub fn on_press<M>(self, handler: impl IntoPressHandler<M>) -> Self {
        Self {
            on_press: Some(handler.into_tx_handler()),
            ..self
        }
    }

    pub fn el(self, t: &Theme) -> El {
        let (h, pad) = match self.size {
            Size::Md => (size::CONTROL, space::S16),
            Size::Sm => (size::CONTROL_SM, space::S8),
        };
        let off = self.disabled;
        let mut b = row()
            .key(self.key)
            .role("button")
            .label(self.label)
            .h(h)
            .px(pad)
            .radius(radius::MD)
            .items_center()
            .gap(space::S8);
        b = if off {
            b.disabled(true)
        } else {
            b.focusable(true).press_on_return().focus_ring(
                size::FOCUS_RING,
                size::FOCUS_OFFSET,
                t.focus,
            )
        };
        let primary = self.kind == Kind::Primary;
        // A cor do rótulo, dos ícones e do símbolo do principal.
        let ink = match (self.kind, off) {
            (_, true) => t.text_disabled,
            (Kind::Primary, false) => t.on_primary,
            (Kind::Danger, false) => t.danger_text,
            (Kind::Bordered | Kind::Plain, false) => t.text,
        };
        b = match (self.kind, off) {
            (Kind::Primary, true) => b.fill(t.fill_2),
            (Kind::Primary, false) => b
                .fill(if self.pressed {
                    t.primary_pressed
                } else {
                    t.primary
                })
                .hover_fill(t.primary_hover)
                .press_fill(t.primary_pressed),
            (Kind::Bordered | Kind::Danger, true) => {
                b.fill(t.surface).border(size::STROKE, t.divider)
            }
            (Kind::Bordered | Kind::Danger, false) if self.pressed => {
                b.fill(t.fill_1).border(size::STROKE, t.border_hover)
            }
            (Kind::Bordered | Kind::Danger, false) => b
                .fill(t.surface)
                .border(size::STROKE, t.border)
                .hover_border(t.border_hover)
                .press_fill(t.fill_1),
            (Kind::Plain, true) => b,
            (Kind::Plain, false) if self.pressed => b.fill(t.tint_pressed),
            (Kind::Plain, false) => b.hover_fill(t.tint_hover).press_fill(t.tint_pressed),
        };
        // Carregando, as peças ficam (a largura é a delas), mas invisíveis.
        let seen = |e: El| if self.loading { e.opacity(0.0) } else { e };
        if let Some(i) = self.icon {
            b = b.child(seen(icon(i, size::ICON).color(ink)));
        }
        let font = if primary {
            strong(type_::SMALL)
        } else {
            type_::SMALL
        };
        b = b.child(seen(text(self.label.to_owned()).font(font).color(ink)));
        if let Some(cap) = self.cap {
            b = b.child(seen(match (primary, off) {
                // `.btn.primary .kbd`: a cor do texto, sem borda, a 75 %.
                (true, false) => text(cap).font(type_::SMALL).color(ink).opacity(0.75),
                (true, true) => text(cap).font(type_::SMALL).color(ink),
                (false, _) => kbd(t, cap),
            }));
        }
        if let Some(i) = self.trailing {
            b = b.child(seen(icon(i, size::ICON).color(ink)));
        }
        if self.loading {
            let ring = if primary { t.on_primary } else { t.text_muted };
            return b.child(
                row().absolute(0.0, 0.0).w_full().h_full().center().child(
                    icon(&icons::SPIN, size::SPIN)
                        .key(format!("{}-spin", self.key))
                        .color(ring)
                        .looping(LoopSpec::rotation(1.0)),
                ),
            );
        }
        // Desligado, o Rune já não deixa apertar.
        match self.on_press {
            Some(f) => b.on_press(f),
            None => b,
        }
    }
}

/// `.btn.sm.plain` só com o ícone: 24×24; `name` é o que o leitor de tela diz.
pub(crate) fn icon_button(t: &Theme, key: &str, ic: &'static rune::Icon, name: &str) -> El {
    row()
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
    row()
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
        l.focusable(true).press_on_return().focus_ring(
            size::FOCUS_RING,
            size::FOCUS_OFFSET,
            t.focus,
        )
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

/// `.scrim`: o véu sobre a janela inteira, com `child` no meio, ou a 96 do alto com `top`
/// (`.scrim.is-top`). O véu não é lido; `child` é.
pub(crate) fn scrim(t: &Theme, key: &str, top: bool, child: El) -> El {
    // A camada guarda 16 das bordas da janela, para o painel nunca encostar nelas.
    let layer = col()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(space::S16);
    let layer = if top {
        layer.pt(size::SCRIM_TOP).items_center()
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

#[cfg(test)]
mod tests {
    use rune::{App, AppSpec, Cx, El, ElementInfo, Env, Key, KeyEvent, Mods, Runtime, col, text};

    use super::{Button, Kind, Size, error_row, icon_button, link};
    use crate::icons;
    use crate::theme::{Theme, size, space, theme, type_};

    /// Uma peça sozinha na janela, sobre o tema claro; `presses` conta os apertos.
    struct Probe {
        show: fn(&Theme) -> El,
        presses: u32,
    }

    fn view(s: &Probe, _: &mut Cx<Probe>) -> El {
        col()
            .w_full()
            .h_full()
            .padding(space::S16)
            .items_start()
            .child((s.show)(&theme(false)))
    }

    fn probe(show: fn(&Theme) -> El, at: (f32, f32)) -> Runtime<Probe> {
        let mut rt = App::new(AppSpec {
            fonts: crate::app::FONTS,
            families: (crate::app::SANS, crate::app::MONO),
            ..AppSpec::without_init("peças", at, view)
        })
        .init(move || Probe { show, presses: 0 })
        .headless_runtime(at, Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    fn el(rt: &Runtime<Probe>, key: &str) -> ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("sem elemento «{key}»"))
    }

    fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
        inner[0] >= outer[0] - 0.5
            && inner[1] >= outer[1] - 0.5
            && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
            && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
    }

    fn press(s: &mut Probe) {
        s.presses += 1;
    }

    #[test]
    fn each_kind_and_size_has_the_height_and_padding_of_the_guide() {
        const SHOWS: [fn(&Theme) -> El; 8] = [
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Primary)
                    .size(Size::Md)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Bordered)
                    .size(Size::Md)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Plain)
                    .size(Size::Md)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Danger)
                    .size(Size::Md)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Primary)
                    .size(Size::Sm)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Bordered)
                    .size(Size::Sm)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Plain)
                    .size(Size::Sm)
                    .el(t)
            },
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Danger)
                    .size(Size::Sm)
                    .el(t)
            },
        ];
        for (i, show) in SHOWS.into_iter().enumerate() {
            let rt = probe(show, (320.0, 120.0));
            let b = el(&rt, "b");
            let (h, pad) = if i < 4 {
                (size::CONTROL, space::S16)
            } else {
                (size::CONTROL_SM, space::S8)
            };
            assert_eq!(b.rect[3], h, "altura do botão {i}");
            // No Rune a borda fica dentro do espaço: o rótulo começa a 16 (ou 8) da beirada.
            assert_eq!(b.inset[0], pad, "espaço à esquerda do botão {i}");
            assert_eq!(b.inset[2], pad, "espaço à direita do botão {i}");
            assert_eq!(b.role, "button");
            assert_eq!(b.label.as_deref(), Some("Ação"));
            assert!(b.focusable, "o botão {i} entra no Tab");
        }
    }

    #[test]
    fn a_disabled_button_takes_no_focus_and_a_press_does_nothing() {
        let mut rt = probe(
            |t| {
                Button::new("b", "Ação")
                    .disabled(true)
                    .on_press(press)
                    .el(t)
            },
            (320.0, 120.0),
        );
        let b = el(&rt, "b");
        assert!(b.disabled && !b.focusable);
        rt.click("b");
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert_eq!(rt.state.presses, 0, "nem o clique nem o Enter apertam");
        assert!(!el(&rt, "b").focused);

        let mut on = probe(
            |t| Button::new("b", "Ação").on_press(press).el(t),
            (320.0, 120.0),
        );
        on.click("b");
        on.frame(0.016);
        assert_eq!(on.state.presses, 1, "o ligado aperta");
    }

    #[test]
    fn loading_keeps_the_width_hides_the_label_and_does_not_press() {
        let idle = probe(
            |t| {
                Button::new("b", "Guardar")
                    .cap("↵")
                    .kind(Kind::Primary)
                    .el(t)
            },
            (320.0, 120.0),
        );
        let mut busy = probe(
            |t| {
                Button::new("b", "Guardar")
                    .cap("↵")
                    .kind(Kind::Primary)
                    .loading(true)
                    .on_press(press)
                    .el(t)
            },
            (320.0, 120.0),
        );
        let (a, b) = (el(&idle, "b").rect, el(&busy, "b").rect);
        assert!((a[2] - b[2]).abs() <= 0.5, "mesma largura: {a:?} {b:?}");
        let all = busy.elements();
        let shown: Vec<_> = all
            .iter()
            .filter(|e| e.text.is_some() && e.opacity > 0.0)
            .collect();
        assert!(
            shown.is_empty(),
            "nem o rótulo nem a tecla aparecem: {shown:?}"
        );
        let ring = el(&busy, "b-spin").rect;
        assert_eq!((ring[2], ring[3]), (size::SPIN, size::SPIN));
        assert!(
            (ring[0] + ring[2] / 2.0 - (b[0] + b[2] / 2.0)).abs() <= 0.5
                && (ring[1] + ring[3] / 2.0 - (b[1] + b[3] / 2.0)).abs() <= 0.5,
            "o anel no meio do botão: {ring:?} {b:?}"
        );
        busy.click("b");
        busy.frame(0.016);
        assert_eq!(busy.state.presses, 0, "carregando, não aperta");
    }

    #[test]
    fn the_key_cap_sits_inside_the_button() {
        for show in [
            (|t| Button::new("b", "Responder").cap("↵").el(t)) as fn(&Theme) -> El,
            |t| {
                Button::new("b", "Enviar")
                    .cap("↵")
                    .kind(Kind::Primary)
                    .size(Size::Md)
                    .el(t)
            },
        ] {
            let rt = probe(show, (320.0, 120.0));
            let b = el(&rt, "b");
            let cap = rt
                .elements()
                .into_iter()
                .find(|e| e.text.as_deref() == Some("↵"))
                .expect("a tecla");
            assert!(
                inside(b.rect, cap.rect),
                "{:?} dentro de {:?}",
                cap.rect,
                b.rect
            );
            assert!(cap.path.starts_with(&b.path));
        }
    }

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
