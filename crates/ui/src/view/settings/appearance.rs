//! Settings › Appearance: where an item opens, «Ao lado» or «Em página», in the same `.seg` toggle
//! as the model (one Tab stop; ← → choose and apply at once). The help line under it becomes the
//! failure when the choice was not saved, in the same height. Below, the content column's width:
//! how to change it and «Restaurar o padrão», disabled at the default.

use ibid_core::usecases::ItemOpening;
use rune::{El, Tx, col, row, text};

use super::super::parts::{Button, error_row, seg_option, segmented};
use super::section;
use crate::i18n::T;
use crate::screens::settings::choose_item_opening;
use crate::state::State;
use crate::theme::{Theme, size, space, type_};
use crate::worker::Setting;

/// The key of a choice in the toggle.
pub(crate) fn opening_key(how: ItemOpening) -> &'static str {
    match how {
        ItemOpening::Beside => "opening-seg-beside",
        ItemOpening::Page => "opening-seg-page",
    }
}

pub(super) fn view(s: &State, t: &Theme, tr: &T) -> El {
    let now = s.chat.shell.item_opening;
    let opts = [ItemOpening::Beside, ItemOpening::Page].map(|how| {
        let label = match how {
            ItemOpening::Beside => tr.opening_beside(),
            ItemOpening::Page => tr.opening_page(),
        };
        seg_option(t, opening_key(how), label, how == now)
            .on_press(move |s: &mut State, tx: &mut Tx| choose_item_opening(s, tx, how))
    });
    let seg = segmented(
        t,
        "settings-opening-seg",
        tr.item_opening_label(),
        opening_key(now),
        size::SEG,
        opts.into(),
    )
    .w(size::TOGGLE);
    let under = if s.settings.failed == Some(Setting::ItemOpening) {
        error_row(
            t,
            "settings-opening-error",
            tr.setting_not_saved(),
            text(tr.create_no_answer())
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
            None,
        )
        .key("settings-opening-applies")
    } else {
        text(tr.item_opening_applies())
            .key("settings-opening-applies")
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_h(size::STATUS)
            .wrap()
    };
    section(t, "settings-appearance", tr.appearance_intro())
        .child(
            col()
                .key("settings-opening-field")
                .child(
                    text(tr.item_opening_label())
                        .key("settings-opening-label")
                        .font(type_::SMALL)
                        .color(t.text)
                        .mb(space::S4),
                )
                .child(seg)
                .child(under.mt(space::S4)),
        )
        .child(width_field(s, t, tr))
}

fn width_field(s: &State, t: &Theme, tr: &T) -> El {
    col()
        .key("settings-width-field")
        .mt(space::S24)
        .child(
            text(tr.content_width())
                .key("settings-width-label")
                .font(type_::SMALL)
                .color(t.text)
                .mb(space::S4),
        )
        .child(
            row()
                .items_center()
                .gap(space::S8)
                .child(
                    text(tr.content_width_how())
                        .key("settings-width-how")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(
                    Button::new("settings-width-restore", tr.restore_default())
                        .disabled(s.chat.shell.content_width.is_none())
                        .on_press(crate::screens::width::reset)
                        .el(t),
                ),
        )
}
