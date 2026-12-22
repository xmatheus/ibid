//! The box that completes a task from its row, and the line over the field after it: what
//! happened with «Desfazer» for 8 s, or why it did not work.

use ibid_core::ids::ClaimId;
use ibid_core::item_page::ItemAction;
use ibid_core::usecases::ItemError;
use rune::{El, icon, row, text};

use super::parts::{Button, error_row, tab_stop};
use crate::i18n::T;
use crate::icons;
use crate::screens::complete::{self, STRIP_UNDO, check_key};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::JobError;

/// The empty box of an open task on row `row`; `busy`, filled with the tick until the row leaves
/// the list. 24 to press, 16 drawn.
pub(crate) fn check(
    t: &Theme,
    tr: &T,
    row_key: &str,
    claim: ClaimId,
    says: &str,
    busy: bool,
) -> El {
    let key = check_key(row_key);
    let square = row()
        .key(format!("{key}-box"))
        .w(size::ICON)
        .h(size::ICON)
        .radius(radius::SM)
        .center();
    let square = if busy {
        square
            .fill(t.primary)
            .child(icon(&icons::CHECK, size::ICON - space::S4).color(t.on_primary))
    } else {
        square.fill(t.surface).border(size::STROKE, t.border_hover)
    };
    tab_stop(row())
        .key(key)
        .role("checkbox")
        .label(tr.with_item(tr.act_complete(), says))
        .help(tr.act_complete())
        .checked(busy)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .w(size::CONTROL_SM)
        .h(size::CONTROL_SM)
        .center()
        .radius(radius::SM)
        .hover_fill(t.tint_pressed)
        .child(square)
        .on_press(move |s: &mut State| complete::complete(s, claim))
}

/// The label, the why and whether trying again may work.
pub(crate) fn refusal(
    tr: &T,
    what: ItemAction,
    e: &JobError,
) -> (&'static str, &'static str, bool) {
    let label = if what == ItemAction::Complete {
        tr.not_completed()
    } else {
        tr.undo_not_done()
    };
    match e {
        JobError::Item(ItemError::Store(_)) if what == ItemAction::Complete => {
            (label, tr.store_item_open(), true)
        }
        JobError::Item(ItemError::Store(_)) => (label, tr.store_item_same(), true),
        JobError::Item(_) => (label, tr.item_changed(), false),
        _ => (label, tr.internal_error(), true),
    }
}

/// Over the field, where the strip after excluding a project also goes.
pub(crate) fn strip(s: &State, t: &Theme, tr: &T) -> Option<El> {
    if let Some((_, what, e)) = &s.completing.refused {
        let (label, why, again) = refusal(tr, *what, e);
        let again = again.then(|| {
            Button::new("task-retry", tr.try_again())
                .on_press(complete::retry)
                .el(t)
        });
        let why = text(why)
            .key("task-error-why")
            .font(type_::SMALL)
            .color(t.text_muted)
            .wrap();
        return Some(error_row(t, "task-error", label, why, again).mb(space::S8));
    }
    let m = complete::strip(s)?;
    Some(undo_strip(
        t,
        tr,
        "task-strip",
        tr.completed_now().to_owned(),
        Button::new(STRIP_UNDO, tr.undo())
            .loading(complete::busy(s, m.now))
            .on_press(complete::undo_strip),
    ))
}

/// The 8 s strip over the field: what happened, `undo` (`Ctrl Z`) and that it goes away. It starts
/// where the field starts.
pub(crate) fn undo_strip(t: &Theme, tr: &T, key: &str, what: String, undo: Button) -> El {
    row()
        .key(key)
        .role("status")
        .w_full()
        .items_center()
        .gap(space::S8)
        .py(space::S8)
        .mb(space::S8)
        .child(
            text(what)
                .key(format!("{key}-what"))
                .font(type_::SMALL)
                .color(t.text)
                .min_w(0.0)
                .truncate(),
        )
        .child(undo.cap(tr.ctrl_z()).el(t))
        .child(
            text(tr.gone_in_8())
                .key(format!("{key}-note"))
                .font(type_::SMALL)
                .color(t.text_muted),
        )
}
