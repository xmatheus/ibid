//! The first-run card (board `chat/11`): at the top of the chat, what was decided about who
//! organizes. Only in the session where the choice was made.

use rune::{El, Tx, col, row, text};

use super::parts::{Button, Tag, link, tag};
use crate::i18n::T;
use crate::nav::{Dest, go};
use crate::screens::settings::first_run_again;
use crate::state::{FirstRun, State};
use crate::theme::{Theme, radius, size, space, type_};

/// `looking`: «Verificar de novo» was requested and there is no answer yet.
pub(crate) fn card(decided: &FirstRun, looking: bool, t: &Theme, tr: &T) -> El {
    let (kind, sentence) = match decided {
        FirstRun::Chosen { provider, model } => (Tag::Neutral, tr.first_chosen(provider, model)),
        FirstRun::NoneInstalled => (Tag::Warn, tr.first_none().to_owned()),
    };
    let settings = |label: &str| {
        link(t, "first-run-settings", label.to_owned(), false).on_press(
            |s: &mut State, tx: &mut Tx| {
                crate::screens::settings::choose_section(
                    s,
                    crate::screens::settings::Section::Model,
                );
                go(s, tx, Dest::Settings)
            },
        )
    };
    let mut actions = row()
        .key("first-run-actions")
        .mt(space::S8)
        .gap(space::S16)
        .items_center()
        .flex_wrap();
    actions = match decided {
        FirstRun::Chosen { .. } => actions.child(settings(tr.switch_in_settings())),
        FirstRun::NoneInstalled => actions
            .child(
                Button::new("first-run-again", tr.look_again())
                    .loading(looking)
                    .on_press(first_run_again)
                    .el(t),
            )
            .child(settings(tr.open_settings())),
    };
    // `.result`: the frame of the flow's cards.
    col()
        .key("first-run")
        .role("region")
        .label(tr.first_run_tag())
        .w_full()
        .mb(space::S16)
        .padding(space::S16)
        .border(size::STROKE, t.border)
        .radius(radius::LG)
        .child(row().child(tag(t, kind, "first-run-tag", tr.first_run_tag().into())))
        .child(
            text(sentence)
                .key("first-run-text")
                .font(type_::BODY)
                .color(t.text)
                .mt(space::S8)
                .wrap(),
        )
        .child(actions)
}
