//! O menu de modelos (board `chat/09`, segunda metade): no pé do campo de escrever, o botão
//! com o nome do modelo; aberto, os modelos do programa com «atual» no que vale, e
//! «Abrir ajustes». O mesmo menu abre da linha «Modelo» dos ajustes.

use ibid_providers::{kind_named, models};
use rune::{Align, El, Side, Tx, col, el, icon, row, text};

use super::parts::{Button, Kind, strong};
use crate::health::ProviderHealth;
use crate::i18n::T;
use crate::icons;
use crate::nav::{Dest, go};
use crate::screens::settings::{MenuFrom, choose_model};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};

const FIELD_BUTTON: &str = "model-button";
const SETTINGS_BUTTON: &str = "settings-model-button";

/// O programa guardado, se o ibid sabe usá-lo e ele não falta: sem ele, o botão diz «Escolher
/// modelo» e o menu só aponta os ajustes.
fn program(s: &State) -> Option<&str> {
    let p = s.settings.data.as_ref()?.provider.as_deref()?;
    let missing = matches!(
        s.chat.shell.health,
        ProviderHealth::NotConfigured | ProviderHealth::Missing { .. }
    );
    (!missing && kind_named(p).is_some()).then_some(p)
}

/// O botão do pé do campo (`.btn.sm.plain`), com o nome do modelo e a seta; apertado enquanto o
/// menu está aberto. Antes de os ajustes chegarem, nada.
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
            .on_press(|s: &mut State| {
                s.settings.model_menu = match s.settings.model_menu {
                    Some(MenuFrom::Field) => None,
                    _ => Some(MenuFrom::Field),
                };
            })
            .el(t),
    )
}

fn close(s: &mut State) {
    s.settings.model_menu = None;
}

/// Uma linha do menu (`.popup .opt`): 32 de altura, o foco e o fundo ao passar.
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

/// O menu aberto: acima do botão do campo, alinhado à direita, ou abaixo do botão dos
/// ajustes. Setas andam, Enter escolhe, Esc fecha e devolve o foco ao botão.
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
            let names = kind_named(p)
                .and_then(|k| models(k).ok())
                .unwrap_or_default();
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
            // Uma nota sendo organizada: a troca vale para a próxima.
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
    // Nos ajustes, a linha que leva a eles não serve.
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
