//! The model menu (board `chat/09`, second half): at the foot of the compose field, the button
//! with the model name; open, the program's models with «atual» on the one in effect, and
//! «Abrir configurações». Settings choose the model with their own toggle.

use ibid_core::fold::fold;
use ibid_providers::{kind_named, known_models};
use rune::{Align, El, ScrollSpec, Side, Tx, col, el, icon, row, text, text_input};

use super::parts::{Button, Kind, spinner, strong};
use super::settings::MODEL_BUTTON;
use crate::health::ProviderHealth;
use crate::i18n::T;
use crate::icons;
use crate::nav::{Dest, go};
use crate::screens::settings::{MenuFrom, choose_model, close_menu, models_of, toggle_menu};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};

const FIELD_BUTTON: &str = "model-button";
/// Rows of a long list drawn at once: past them, the filter narrows it.
const DRAWN: usize = 60;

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

/// The open menu: above the field's button, right-aligned. Arrows move, Enter chooses, Esc closes
/// and returns focus to the button.
pub(crate) fn menu(s: &State, from: MenuFrom, t: &Theme, tr: &T) -> El {
    let (anchor, side, align) = match from {
        MenuFrom::Field => (FIELD_BUTTON, Side::Top, Align::End),
        MenuFrom::Settings => (MODEL_BUTTON, Side::Bottom, Align::Start),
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
    let mut filter = None;
    match program(s) {
        Some(p) => {
            // A list the program gives can have hundreds: a field on top, and it scrolls.
            let long = kind_named(p).is_some_and(|k| known_models(k).is_none());
            let names = models_of(s);
            let q = fold(s.settings.model_filter.text.trim());
            let all = names.as_deref().unwrap_or_default();
            let matching: Vec<&String> = all
                .iter()
                .filter(|m| fold(tr.model_name(m)).contains(&q))
                .collect();
            if long && names.is_some() {
                let first = matching.first().map(|m| m.to_string());
                filter = Some(model_filter(s, first, t, tr));
            }
            if names.is_none() {
                note = Some(if s.settings.looking {
                    row()
                        .key("model-menu-looking")
                        .gap(space::S8)
                        .items_center()
                        .child(spinner(t, "model-menu-spin"))
                        .child(
                            text(tr.reading_saved())
                                .font(type_::SMALL)
                                .color(t.text_muted),
                        )
                } else {
                    small("model-menu-unread", tr.models_not_read().into())
                });
            } else if matching.is_empty() {
                note = Some(small("model-menu-none", tr.no_model_with().into()));
            } else if matching.len() > DRAWN {
                note = Some(small(
                    "model-menu-more",
                    tr.models_more(matching.len() - DRAWN),
                ));
            }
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
            // The provider's order, the same as the settings toggle: smallest to largest.
            for m in matching.into_iter().take(DRAWN).cloned() {
                let here = m == now;
                let key = format!("model-opt-{m}");
                let mut o = opt(t, &key).label(tr.model_name(&m).to_owned()).child(
                    text(tr.model_name(&m).to_owned())
                        .font(type_::SMALL)
                        .color(t.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                );
                if here {
                    // With a filter, the focus starts there.
                    let o_ = if long { o } else { o.autofocus() };
                    o = o_.child(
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
            crate::screens::settings::choose_section(s, crate::screens::settings::Section::Model);
            go(s, tx, Dest::Settings);
        });
    let settings = if program(s).is_none() {
        settings.autofocus()
    } else {
        settings
    };
    if filter.is_some() {
        list = list
            .min_h(0.0)
            .shrink()
            .max_h(size::POPUP_LIST)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(space::S32);
    }
    let mut body = col()
        .children(filter)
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

/// The field over a long list: Enter chooses the first model on show.
fn model_filter(s: &State, first: Option<String>, t: &Theme, tr: &T) -> El {
    let field = text_input(&s.settings.model_filter, type_::BODY)
        .key("model-filter")
        .label(tr.filter_models())
        .placeholder(tr.filter_models(), t.text_placeholder)
        .color(t.text)
        .grow(1.0)
        .min_w(0.0)
        .autofocus()
        .on_edit_opt(|s: &mut State| Some(&mut s.settings.model_filter))
        .on_submit(move |s: &mut State, _: &mut Tx| {
            if let Some(m) = &first {
                choose_model(s, m);
            }
        });
    row()
        .key("model-filter-row")
        .h(size::CONTROL)
        .px(space::S8)
        .gap(space::S8)
        .items_center()
        .child(icon(&icons::SEARCH, size::ICON).color(t.text_muted))
        .child(field)
}
