//! A janela: escolhe a tela e guarda as peças pequenas da guia que as telas repetem.

pub mod empty;
pub mod fatal;

use rune::tok::TextStyle;
use rune::{Cx, El, PillStyle, TextCase, col, el, icon, row, text};

use crate::i18n::T;
use crate::icons;
use crate::state::{Screen, State};
use crate::theme::{Theme, radius, size, space, theme, type_};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = theme(cx.system_dark());
    let tr = T(s.lang);
    let screen = match &s.screen {
        Screen::Fatal(e) => fatal::view(s, e, &t, &tr),
        Screen::Chat(_) => empty::view(&t, &tr),
    };
    col().w_full().h_full().fill(t.surface).child(screen)
}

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

/// `.nav-item`: linha de 32; a selecionada é só um fundo, sem barra e sem mudar o peso.
fn nav_item(
    t: &Theme,
    key: &str,
    ic: &'static rune::Icon,
    label: &'static str,
    selected: bool,
) -> El {
    let ink = if selected { t.text } else { t.text_muted };
    let mut item = row()
        .key(key)
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .mb(size::NAV_GAP);
    if selected {
        item = item.fill(t.tint_selected);
    }
    item.child(icon(ic, size::ICON).color(ink)).child(
        text(label)
            .font(type_::SMALL)
            .color(ink)
            .grow(1.0)
            .truncate(),
    )
}

/// `.nav-group`: 11/16, cinza; o da esquerda em caixa alta.
fn nav_group(t: &Theme, label: &'static str, upper: bool) -> El {
    let el = text(label).font(type_::GROUP).color(t.text_muted);
    if upper {
        el.text_case(TextCase::Uppercase).font(type_::GROUP_UPPER)
    } else {
        el
    }
}

/// A barra lateral sem projetos (board 02), só com o que já funciona ou vai funcionar neste plano:
/// a busca, "Novo projeto" e "Ajustes" voltam quando suas telas existirem.
pub(crate) fn sidebar(t: &Theme, tr: &T) -> El {
    let logo = el()
        .size(size::BRAND, size::BRAND)
        .child(icon(&icons::BRAND, size::BRAND).color(t.text))
        .child(
            icon(&icons::BRAND_DOT, size::BRAND)
                .color(t.primary)
                .absolute(0.0, 0.0),
        );
    let brand = row()
        .key("brand")
        .items_center()
        .gap(space::S8)
        .px(space::S8)
        .pb(space::S16)
        .child(logo)
        .child(text(tr.brand()).font(strong(type_::BODY)).color(t.text));
    let head = row()
        .key("projects-head")
        .justify_between()
        .items_baseline()
        .pt(space::S16)
        .px(space::S8)
        .pb(space::S4)
        .child(nav_group(t, tr.projects(), true))
        .child(nav_group(t, tr.open_count(), false));
    col()
        .key("sidebar")
        .w(size::SIDEBAR)
        .h_full()
        .fill(t.fill_1)
        .border_sides([0.0, size::STROKE, 0.0, 0.0], t.divider)
        .px(space::S8)
        .py(space::S16)
        .child(brand)
        .child(nav_item(t, "nav-chat", &icons::CHAT, tr.chat(), true))
        .child(nav_item(t, "nav-inbox", &icons::INBOX, tr.inbox(), false))
        .child(head)
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods};

    use crate::compose::OpenError;
    use crate::state::{Chat, Screen};
    use crate::testing::{el, rt, state};
    use crate::theme::{size, theme};

    /// O anel de foco que o quadro desenhou em volta de `key`: um contorno de 2 na cor de foco,
    /// 2 para fora da borda (`.is-focus` de `components.css`).
    fn drawn_ring(rt: &rune::Runtime<crate::state::State>, key: &str) -> bool {
        let [x, y, w, h] = rt.presented(key).unwrap().0;
        let out = size::FOCUS_RING + size::FOCUS_OFFSET;
        let hex = theme(false).focus.hex();
        let channel = |i: usize| {
            f32::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap()) / 255.0
        };
        let focus = [channel(0), channel(1), channel(2), channel(3)];
        rt.instances().iter().any(|i| {
            let r = i.rect;
            (r[0] - (x - out)).abs() < 1.0
                && (r[1] - (y - out)).abs() < 1.0
                && (r[3] - (h + 2.0 * out)).abs() < 1.0
                && (r[2] - (w + 2.0 * out)).abs() < 1.5
                && i.params[0] == size::FOCUS_RING
                && i.border
                    .iter()
                    .zip(focus)
                    .all(|(a, b)| (a - b).abs() < 0.01)
        })
    }

    #[test]
    fn a_button_draws_the_focus_ring_after_tab_and_not_after_a_pointer_press() {
        let mut keyboard = rt(state(Screen::Fatal(OpenError::Newer)));
        assert!(
            !drawn_ring(&keyboard, "fatal-retry"),
            "sem anel antes do Tab"
        );
        keyboard.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        keyboard.frame(0.016);
        let retry = el(&keyboard, "fatal-retry");
        assert!(retry.focused && retry.focus_visible, "foco depois do Tab");
        assert!(
            drawn_ring(&keyboard, "fatal-retry"),
            "anel desenhado depois do Tab"
        );

        let mut pointer = rt(state(Screen::Fatal(OpenError::Newer)));
        let (x, y) = pointer.find("fatal-copy").unwrap();
        pointer.pointer_down(x, y);
        pointer.pointer_up(x, y);
        pointer.frame(0.016);
        assert!(el(&pointer, "fatal-copy").focused, "o clique foca");
        assert!(
            !drawn_ring(&pointer, "fatal-copy"),
            "sem anel depois do clique"
        );
    }

    #[test]
    fn the_selected_sidebar_item_differs_only_by_its_fill() {
        let rt = rt(state(Screen::Chat(Chat::default())));
        let all = rt.elements();
        let parts = |key: &str| {
            let item = el(&rt, key);
            let inside: Vec<_> = all
                .iter()
                .filter(|e| e.path.starts_with(&format!("{}/", item.path)))
                .cloned()
                .collect();
            (item, inside)
        };
        let ((chat, chat_in), (inbox, inbox_in)) = (parts("nav-chat"), parts("nav-inbox"));
        assert_ne!(chat.fill.hex(), inbox.fill.hex(), "a selecionada tem fundo");
        assert_eq!(
            chat_in.len(),
            inbox_in.len(),
            "nenhuma peça a mais, nem barra ao lado"
        );
        assert_eq!(chat.border_color, None);
        assert_eq!(inbox.border_color, None);
        assert_eq!(chat.rect[0], inbox.rect[0]);
        assert_eq!(chat.rect[2], inbox.rect[2]);
        let weight = |v: &[rune::ElementInfo]| {
            v.iter()
                .find_map(|e| e.text_style.as_ref().map(|s| s.weight))
                .unwrap()
        };
        assert_eq!(weight(&chat_in), weight(&inbox_in), "o peso não muda");
        for e in chat_in.iter().chain(&inbox_in) {
            assert_eq!(e.border_color, None, "sem borda em nenhuma peça");
        }
    }
}
