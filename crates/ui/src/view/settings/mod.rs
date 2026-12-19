//! Settings (boards `ajustes/01-02`): a 640 column with four sections, each with the
//! title, the explanation and 128-wide label lines.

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

/// The width of a line's label (`.settings .line .k`).
const LABEL_W: f32 = 128.0;

/// The key of the first program that can be chosen, if the search already found one.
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
    // `.page`: 24 on the sides, the 640 column in the middle; scrolls and fades at the scroll edge.
    col()
        .key("page")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(col().w_full().px(space::S24).items_center().child(column))
}

/// `.settings section`: 24 above and below, the rule on top (except on the first), the title and
/// the explanation.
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

/// `.settings .line`: 32 minimum height, wrapping; with `label`, the 128 label in gray.
fn line(t: &Theme, key: &str, label: Option<&str>) -> El {
    let l = row()
        .key(key)
        .w_full()
        .min_h(size::CONTROL)
        .items_center()
        .flex_wrap()
        // `gap: 8 16`: between the wrapped lines, 8; between the pieces, 16.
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
