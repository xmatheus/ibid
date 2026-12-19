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

/// `.btn`: 32 de altura, texto 13, anel de foco só pelo teclado.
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
        .focus_ring(2.0, 2.0, t.focus);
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
    ic: Option<&'static rune::Icon>,
    label: &'static str,
    selected: bool,
) -> El {
    let ink = if selected { t.text } else { t.text_muted };
    let mut item = row()
        .key(key)
        .h(size::CONTROL)
        .px(space::S8)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .mb(2.0);
    if selected {
        item = item.fill(t.tint_selected);
    }
    if let Some(ic) = ic {
        item = item.child(icon(ic, size::ICON).color(ink));
    }
    item.child(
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
        el.text_case(TextCase::Uppercase)
            .font(type_::GROUP.tracking(0.44))
    } else {
        el
    }
}

/// A barra lateral sem projetos e sem linha de estado (board 02). Nada nela age ainda.
pub(crate) fn sidebar(t: &Theme, tr: &T) -> El {
    let logo = el()
        .size(24.0, 24.0)
        .child(icon(&icons::BRAND, 24.0).color(t.text))
        .child(
            icon(&icons::BRAND_DOT, 24.0)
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
    let find = row()
        .key("find")
        .h(size::CONTROL)
        .border(size::STROKE, t.border)
        .radius(radius::MD)
        .fill(t.surface)
        .items_center()
        .gap(space::S8)
        .px(space::S8)
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_placeholder))
        .child(
            text(tr.find())
                .font(type_::SMALL)
                .color(t.text_placeholder)
                .grow(1.0),
        )
        .child(kbd(t, tr.find_kbd()));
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
        .child(find)
        .child(el().h(space::S16))
        .child(nav_item(t, "nav-chat", Some(&icons::CHAT), tr.chat(), true))
        .child(nav_item(
            t,
            "nav-inbox",
            Some(&icons::INBOX),
            tr.inbox(),
            false,
        ))
        .child(head)
        .child(nav_item(
            t,
            "nav-new-project",
            Some(&icons::PLUS),
            tr.new_project(),
            false,
        ))
        .child(el().grow(1.0))
        .child(el().h(size::STROKE).fill(t.divider).my(space::S8))
        .child(nav_item(
            t,
            "nav-settings",
            Some(&icons::GEAR),
            tr.settings(),
            false,
        ))
}
