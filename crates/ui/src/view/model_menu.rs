//! The model menu (board `chat/09`, second half): at the foot of the compose field, the button
//! with the model name; open, the program's models with «atual» on the one in effect, and
//! «Abrir ajustes». The same menu opens from the «Modelo» line in settings.

use ibid_providers::{kind_named, models};
use rune::{Align, El, Side, Tx, col, el, icon, row, text};

use super::parts::{Button, Kind, strong};
use crate::health::ProviderHealth;
use crate::i18n::T;
use crate::icons;
use crate::nav::{Dest, go};
use crate::screens::settings::{MenuFrom, choose_model, close_menu, toggle_menu};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};

const FIELD_BUTTON: &str = "model-button";
const SETTINGS_BUTTON: &str = "settings-model-button";

/// The stored program, if ibid knows how to use it and it is not missing: without it, the button
/// says «Escolher modelo» and the menu only points to settings.
fn program(s: &State) -> Option<&str> {
    let p = s.settings.data.as_ref()?.provider.as_deref()?;
    let missing = matches!(
        s.chat.shell.health,
        ProviderHealth::NotConfigured | ProviderHealth::Missing { .. }
    );
    (!missing && kind_named(p).is_some()).then_some(p)
}

/// The button at the foot of the field (`.btn.sm.plain`), with the model name and the arrow;
/// pressed while the menu is open. Before settings arrive, nothing.
pub(crate) fn button(s: &State, t: &Theme, tr: &T) -> Option<El> {
    let data = s.settings.data.as_ref()?;
    let label = match program(s) {
        Some(_) => tr.model_name(data.model_now()),
        None => tr.choose_model(),
    };
    Some(
        Button::new(FIELD_BUTTON, label)
            .kind(Kind::Plain)
            .trailing(&icons::CHEVRON_DOWN)
            .pressed(s.settings.model_menu == Some(MenuFrom::Field))
            .on_press(|s: &mut State| toggle_menu(s, MenuFrom::Field))
            .el(t),
    )
}

fn close(s: &mut State) {
    close_menu(s);
}

/// A menu row (`.popup .opt`): 32 high, the focus and the hover background.
fn opt(t: &Theme, key: &str) -> El {
    row()
        .key(key)
        .role("menuitem")
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::MD)
        .gap(space::S8)
        .items_center()
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
}

/// The open menu: above the field's button, right-aligned, or below the settings'
/// button. Arrows move, Enter chooses, Esc closes and returns focus to the button.
pub(crate) fn menu(s: &State, from: MenuFrom, t: &Theme, tr: &T) -> El {
    let anchor = match from {
        MenuFrom::Field => FIELD_BUTTON,
        MenuFrom::Settings => SETTINGS_BUTTON,
    };
    let (side, align) = match from {
        MenuFrom::Field => (Side::Top, Align::End),
        MenuFrom::Settings => (Side::Bottom, Align::Start),
    };
    let small = |key: &str, s: String| {
        text(s)
            .key(key)
            .font(type_::SMALL)
            .color(t.text_muted)
            .wrap()
    };
    let mut list = col().key("model-menu-list").focus_group();
    let mut note = None;
    match program(s) {
        Some(p) => {
            let now = s
                .settings
                .data
                .as_ref()
                .map(|d| d.model_now().to_owned())
                .unwrap_or_default();
            list = list.child(
                text(tr.program_name(p).to_owned())
                    .key("model-menu-program")
                    .font(strong(type_::HINT))
                    .color(t.text_muted)
                    .px(space::S8)
                    .py(space::S4),
            );
            let mut names = kind_named(p)
                .and_then(|k| models(k).ok())
                .unwrap_or_default();
            // The boards' order: from largest to smallest.
            names.sort_by_key(|m| ["opus", "sonnet", "haiku"].iter().position(|o| o == m));
            for m in names {
                let here = m == now;
                let key = format!("model-opt-{m}");
                let mut o = opt(t, &key).label(tr.model_name(&m).to_owned()).child(
                    text(tr.model_name(&m).to_owned())
                        .font(type_::SMALL)
                        .color(t.text)
                        .grow(1.0),
                );
                if here {
                    o = o.autofocus().child(
                        row()
                            .key(format!("{key}-current"))
                            .gap(space::S4)
                            .items_center()
                            .child(icon(&icons::CHECK, size::ICON).color(t.text_muted))
                            .child(text(tr.current()).font(type_::HINT).color(t.text_muted)),
                    );
                }
                list = list.child(o.on_press(move |s: &mut State| choose_model(s, &m)));
            }
            // A note being organized: the change applies to the next one.
            if !s.chat.stream.started.is_empty() {
                note = Some(small("model-menu-note", tr.switch_note(&now)));
            }
        }
        None => {
            note = Some(small("model-menu-note", tr.no_program_note().into()));
        }
    }
    let settings = opt(t, "model-menu-settings")
        .label(tr.open_settings())
        .child(icon(&icons::GEAR, size::ICON).color(t.text_muted))
        .child(
            text(tr.open_settings())
                .font(type_::SMALL)
                .color(t.text)
                .grow(1.0),
        )
        .child(icon(&icons::ARROW, size::ICON).color(t.text_muted))
        .on_press(|s: &mut State, tx: &mut Tx| {
            close(s);
            go(s, tx, Dest::Settings);
        });
    let settings = if program(s).is_none() {
        settings.autofocus()
    } else {
        settings
    };
    let mut body = col()
        .child(list)
        .children(note.map(|n| n.px(space::S8).py(space::S4)));
    // In settings, the row that leads to them is no use.
    if from == MenuFrom::Field {
        body = body
            .child(
                el().h(size::STROKE)
                    .fill(t.divider)
                    .my(space::S4)
                    .mx(space::S8),
            )
            .child(settings);
    }
    col()
        .key("model-menu")
        .role("menu")
        .label(tr.section_model())
        .w(size::POPUP)
        .anchored(anchor, side, align, space::S8)
        .modal_tx(true, |s: &mut State, _: &mut Tx| close(s))
        .focus_return(anchor)
        .padding(space::S4)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::Y, shadow::BLUR, t.shadow)
        .child(body)
}
