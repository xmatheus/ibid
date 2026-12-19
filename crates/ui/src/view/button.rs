//! `.btn` da guia (`components.css`): o botão com rótulo, nos quatro tipos e dois tamanhos.

use rune::{El, IntoPressHandler, LoopSpec, TxHandler, icon, row, text};

use super::parts::{kbd, strong, tab_stop};
use crate::icons;
use crate::theme::{Theme, radius, size, space, type_};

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

    /// A tecla depois do rótulo, de chave `{key}-cap`; no principal, só o símbolo, sem caixa.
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
        debug_assert!(
            !(self.loading && self.disabled),
            "«{}»: carregando ou desligado, não os dois",
            self.key
        );
        let (h, pad) = match self.size {
            Size::Md => (size::CONTROL, space::S16),
            Size::Sm => (size::CONTROL_SM, space::S8),
        };
        let off = self.disabled;
        let mut b = tab_stop(row())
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
            // `.btn.is-disabled`: a borda transparente do `.btn` ganha a cor do traço.
            (Kind::Plain, true) => b.border(size::STROKE, t.divider),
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
            let shown = match (primary, off) {
                // `.btn.primary .kbd`: a cor do texto, sem borda, a 75 %.
                (true, false) => text(cap).font(type_::SMALL).color(ink).opacity(0.75),
                (true, true) => text(cap).font(type_::SMALL).color(ink),
                (false, _) => kbd(t, cap),
            };
            b = b.child(seen(shown.key(format!("{}-cap", self.key))));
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

#[cfg(test)]
mod tests {
    use rune::{El, Key, KeyEvent, Mods};

    use super::{Button, Kind, Size};
    use crate::testing::probe::{el, inside, press, probe};
    use crate::theme::{Theme, size, space, theme};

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

    /// `.btn.is-disabled`: a borda transparente do `.btn` (o `plain` também) fica com a cor do
    /// traço.
    #[test]
    fn a_disabled_plain_button_has_the_divider_border() {
        let rt = probe(
            |t| {
                Button::new("b", "Ação")
                    .kind(Kind::Plain)
                    .disabled(true)
                    .el(t)
            },
            (320.0, 120.0),
        );
        let b = el(&rt, "b");
        assert_eq!(
            b.border_color.map(|c| c.hex()),
            Some(theme(false).divider.hex())
        );
    }

    #[test]
    fn the_key_cap_is_keyed_after_its_button() {
        for show in [
            (|t| Button::new("b", "Desfazer").cap("Ctrl Z").el(t)) as fn(&Theme) -> El,
            |t| {
                Button::new("b", "Enviar")
                    .cap("↵")
                    .kind(Kind::Primary)
                    .el(t)
            },
        ] {
            let rt = probe(show, (320.0, 120.0));
            let (b, cap) = (el(&rt, "b"), el(&rt, "b-cap"));
            assert!(cap.path.starts_with(&b.path) && inside(b.rect, cap.rect));
        }
    }

    #[test]
    #[should_panic(expected = "carregando ou desligado")]
    fn a_button_is_never_loading_and_disabled_at_once() {
        probe(
            |t| Button::new("b", "Ação").loading(true).disabled(true).el(t),
            (320.0, 120.0),
        );
    }
}
