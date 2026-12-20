//! `.btn` of the guide (`components.css`): the button with a label, in four kinds and two sizes.

use ibid_core::ids::EntityId;
use rune::{El, IntoPressHandler, LoopSpec, TxHandler, icon, row, text};

use super::parts::{kbd, strong, tab_stop};
use crate::i18n::T;
use crate::icons;
use crate::screens::color;
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

/// `.btn.primary`, `.btn.bordered`, `.btn.plain` and the destructive one (`.btn.danger`: bordered,
/// only the text red).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Primary,
    Bordered,
    Plain,
    Danger,
}

/// `.btn` (32 high, 16 on the sides) and `.btn.sm` (24, 8 on the sides).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Size {
    Md,
    Sm,
}

/// `.btn`: text 13, focus ring only from the keyboard; Enter and Space press. Without `kind` and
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
    min_w: Option<f32>,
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
            min_w: None,
            on_press: None,
        }
    }

    pub fn kind(self, kind: Kind) -> Self {
        Self { kind, ..self }
    }

    pub fn size(self, size: Size) -> Self {
        Self { size, ..self }
    }

    /// `.is-disabled`: no focus, no press, in the disabled colors.
    pub fn disabled(self, yes: bool) -> Self {
        Self {
            disabled: yes,
            ..self
        }
    }

    /// `.is-loading`: the label and the key disappear under the 12 ring, at the same width; no
    /// press.
    // The new screens of plan 4 use it; no current view does.
    #[allow(dead_code)]
    pub fn loading(self, yes: bool) -> Self {
        Self {
            loading: yes,
            ..self
        }
    }

    /// `.is-pressed`: the menu it opened is showing.
    // The new screens of plan 4 use it; no current view does.
    #[allow(dead_code)]
    pub fn pressed(self, yes: bool) -> Self {
        Self {
            pressed: yes,
            ..self
        }
    }

    /// The key after the label, with key `{key}-cap`; on the primary, only the symbol, no box.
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

    // The new screens of plan 4 use it; no current view does.
    #[allow(dead_code)]
    pub fn trailing(self, icon: &'static rune::Icon) -> Self {
        Self {
            trailing: Some(icon),
            ..self
        }
    }

    /// A width the button keeps when its label changes (the label centers inside it).
    pub fn min_w(self, w: f32) -> Self {
        Self {
            min_w: Some(w),
            ..self
        }
    }

    /// What the press does; disabled or loading, nothing.
    pub fn on_press<M>(self, handler: impl IntoPressHandler<M>) -> Self {
        Self {
            on_press: Some(handler.into_tx_handler()),
            ..self
        }
    }

    pub fn el(self, t: &Theme) -> El {
        debug_assert!(
            !(self.loading && self.disabled),
            "«{}»: loading or disabled, not both",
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
        if let Some(w) = self.min_w {
            b = b.min_w(w).justify_center();
        }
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
        // The color of the label, the icons and the primary's symbol.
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
            // `.btn.is-disabled`: the `.btn`'s transparent border gets the stroke
            // color.
            (Kind::Plain, true) => b.border(size::STROKE, t.divider),
            (Kind::Plain, false) if self.pressed => b.fill(t.tint_pressed),
            (Kind::Plain, false) => b.hover_fill(t.tint_hover).press_fill(t.tint_pressed),
        };
        // Loading, the pieces stay (the width is theirs), but invisible.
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
                // `.btn.primary .kbd`: the text color, no border, at 75 %.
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
        // Disabled, Rune already does not let it be pressed.
        match self.on_press {
            Some(f) => b.on_press(f),
            None => b,
        }
    }
}

/// `.pic-btn`: the project's icon as a 32 button, the 20 icon in the middle; the −6 margins keep
/// the icon where it was. Opens the colour popover; pressed while it is open.
pub(crate) fn project_color(
    s: &State,
    t: &Theme,
    tr: &T,
    id: EntityId,
    name: &str,
    glyph: El,
) -> El {
    let open = s
        .colors
        .open
        .as_ref()
        .is_some_and(|o| o.project == id && o.from == color::ColorFrom::Head);
    let b = row()
        .key(color::HEAD_BUTTON)
        .role("button")
        .label(tr.change_icon_color_of(name))
        .help(tr.change_color())
        .help_delay(TIP_DELAY)
        .expanded(open)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .size(size::CONTROL, size::CONTROL)
        .mx(-(size::CONTROL - size::PAGE_ICON) / 2.0)
        .radius(radius::MD)
        .center()
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(glyph)
        .on_press(move |s: &mut State| color::open(s, id, color::ColorFrom::Head));
    if open { b.fill(t.tint_pressed) } else { b }
}

/// `.tip`: the button's hint shows after 500 ms of hover.
const TIP_DELAY: f64 = 0.5;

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
            assert_eq!(b.rect[3], h, "height of button {i}");
            // In Rune the border sits inside the space: the label starts 16 (or 8) from
            // the edge.
            assert_eq!(b.inset[0], pad, "space to the left of button {i}");
            assert_eq!(b.inset[2], pad, "space to the right of button {i}");
            assert_eq!(b.role, "button");
            assert_eq!(b.label.as_deref(), Some("Ação"));
            assert!(b.focusable, "button {i} enters Tab");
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
        assert_eq!(rt.state.presses, 0, "neither click nor Enter presses");
        assert!(!el(&rt, "b").focused);

        let mut on = probe(
            |t| Button::new("b", "Ação").on_press(press).el(t),
            (320.0, 120.0),
        );
        on.click("b");
        on.frame(0.016);
        assert_eq!(on.state.presses, 1, "the enabled one presses");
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
        assert!((a[2] - b[2]).abs() <= 0.5, "same width: {a:?} {b:?}");
        let all = busy.elements();
        let shown: Vec<_> = all
            .iter()
            .filter(|e| e.text.is_some() && e.opacity > 0.0)
            .collect();
        assert!(
            shown.is_empty(),
            "neither the label nor the key shows: {shown:?}"
        );
        let ring = el(&busy, "b-spin").rect;
        assert_eq!((ring[2], ring[3]), (size::SPIN, size::SPIN));
        assert!(
            (ring[0] + ring[2] / 2.0 - (b[0] + b[2] / 2.0)).abs() <= 0.5
                && (ring[1] + ring[3] / 2.0 - (b[1] + b[3] / 2.0)).abs() <= 0.5,
            "the ring in the middle of the button: {ring:?} {b:?}"
        );
        busy.click("b");
        busy.frame(0.016);
        assert_eq!(busy.state.presses, 0, "loading, does not press");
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
                .expect("the key");
            assert!(
                inside(b.rect, cap.rect),
                "{:?} inside {:?}",
                cap.rect,
                b.rect
            );
            assert!(cap.path.starts_with(&b.path));
        }
    }

    /// `.btn.is-disabled`: the `.btn`'s transparent border (the `plain` too) takes the
    /// stroke color.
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
    #[should_panic(expected = "loading or disabled")]
    fn a_button_is_never_loading_and_disabled_at_once() {
        probe(
            |t| Button::new("b", "Ação").loading(true).disabled(true).el(t),
            (320.0, 120.0),
        );
    }
}
