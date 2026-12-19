//! Os ajustes (boards `ajustes/01-02`): uma coluna de 640 com quatro seções, cada uma com o
//! título, a explicação e as linhas de rótulo de 128.

mod data;
pub(crate) mod github;
mod guidance;
mod model;

use rune::{El, ScrollSpec, col, row, text};

use super::parts::{Button, error_row, strong};
use crate::i18n::T;
use crate::screens::settings::{SettingsScreen, refresh};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};

/// A largura do rótulo de uma linha (`.settings .line .k`).
const LABEL_W: f32 = 128.0;

/// A chave do primeiro programa que dá para escolher, se a procura já achou algum.
pub(crate) fn first_program(s: &State) -> Option<String> {
    let list = s.settings.installed.as_ref()?;
    let i = list.iter().find(|i| i.found && i.usable)?;
    Some(format!("program-{}", i.kind.name()))
}

pub(crate) fn view(s: &State, p: &SettingsScreen, t: &Theme, tr: &T) -> El {
    let mut column = col()
        .key("settings")
        .w_full()
        .max_w(size::CONTENT)
        .py(space::S32)
        .child(
            text(tr.settings())
                .key("settings-title")
                .role("heading")
                .font(type_::TITLE)
                .color(t.text)
                .mb(space::S16),
        );
    if p.failed {
        column = column.child(
            error_row(
                t,
                "settings-error",
                tr.not_done(),
                text(tr.create_no_answer())
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("settings-retry", tr.try_again())
                        .on_press(refresh)
                        .el(t),
                ),
            )
            .key("settings-error-row")
            .mb(space::S16),
        );
    }
    column = column
        .child(model::view(s, p.failed, t, tr))
        .child(guidance::view(s, p.failed, t, tr))
        .child(github::view(s, t, tr))
        .child(data::view(s, t, tr));
    // `.page`: 24 dos lados, a coluna de 640 no meio; rola e esmaece na borda de onde rola.
    col()
        .key("page")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(col().w_full().px(space::S24).items_center().child(column))
}

/// `.settings section`: 24 em cima e embaixo, o traço em cima (menos na primeira), o título e
/// a explicação.
fn section(t: &Theme, key: &str, title: &str, lead: &str, first: bool) -> El {
    let s = col().key(key).w_full().pb(space::S24);
    let s = if first {
        s
    } else {
        s.pt(space::S24)
            .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
    };
    s.child(
        text(title.to_owned())
            .key(format!("{key}-title"))
            .role("heading")
            .font(strong(type_::BODY))
            .color(t.text),
    )
    .child(
        text(lead.to_owned())
            .key(format!("{key}-lead"))
            .font(type_::SMALL)
            .color(t.text_muted)
            .mt(space::S4)
            .mb(space::S16)
            .wrap(),
    )
}

/// `.settings .line`: 32 de altura mínima, quebrando; com `label`, o rótulo de 128 em cinza.
fn line(t: &Theme, key: &str, label: Option<&str>) -> El {
    let l = row()
        .key(key)
        .w_full()
        .min_h(size::CONTROL)
        .items_center()
        .flex_wrap()
        // `gap: 8 16`: entre as linhas quebradas, 8; entre as peças, 16.
        .gaps(space::S8, space::S16);
    match label {
        Some(k) => l.child(
            text(k.to_owned())
                .key(format!("{key}-k"))
                .w(LABEL_W)
                .font(type_::SMALL)
                .color(t.text_muted),
        ),
        None => l,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_frame;
#[cfg(test)]
mod tests_loading;
