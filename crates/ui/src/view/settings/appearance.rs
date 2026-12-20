//! Settings › Appearance: where an item opens, «Ao lado» or «Em página», in the same `.seg` toggle
//! as the model (one Tab stop; ← → choose and apply at once). The help line under it becomes the
//! failure when the choice was not saved, in the same height. Below, the content column's width:
//! how to change it and «Restaurar o padrão», disabled at the default.

use ibid_core::usecases::ItemOpening;
use rune::{El, FocusGroupAxis, Tx, col, row, text};

use super::super::parts::{Button, error_row};
use super::section;
use crate::i18n::T;
use crate::screens::settings::choose_item_opening;
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};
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
        let on = how == now;
        let label = match how {
            ItemOpening::Beside => tr.opening_beside(),
            ItemOpening::Page => tr.opening_page(),
        };
        let o = row()
            .key(opening_key(how))
            .role("radio")
            .label(label)
            .checked(on)
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .px(space::S8)
            .center()
            .radius(radius::SM)
            .focus_ring(size::FOCUS_RING, 0.0, t.focus)
            .child(
                text(label)
                    .font(type_::SMALL)
                    .color(if on { t.text } else { t.text_muted })
                    .truncate()
                    .help_when_truncated(label),
            );
        let o = if on {
            o.fill(t.surface).border(size::STROKE, t.border)
        } else {
            o.hover_fill(t.tint_hover)
        };
        o.on_press(move |s: &mut State, tx: &mut Tx| choose_item_opening(s, tx, how))
    });
    let seg = row()
        .key("settings-opening-seg")
        .role("radiogroup")
        .label(tr.item_opening_label())
        .w(size::TOGGLE)
        .min_w(0.0)
        .shrink()
        .h(size::SEG)
        .padding(space::S4)
        .gap(space::S4)
        .fill(t.fill_1)
        .radius(radius::MD)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        .focus_group_wrap(false)
        // Rune presses a radio when the arrows move onto it: no move handler needed.
        .focus_group_active(opening_key(now))
        .children(opts);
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
