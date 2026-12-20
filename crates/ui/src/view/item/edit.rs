//! «Editar»: the item's text becomes a field that grows with it (up to `MAX_LINES`, then scrolls),
//! with «Guardar» (`Ctrl ↵`) and «Cancelar» (`Esc`) under it; the panel's other actions are hidden
//! while it is open.

use rune::{El, Tx, auto_grow, col, row, text, text_input};

use super::LEAD;
use crate::i18n::T;
use crate::screens::item::{self, EDIT_FIELD, Editing, ItemPanel};
use crate::state::State;
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{Button, FieldLook, Kind, error_row, field_box};

/// Lines the field grows to before it scrolls.
const MAX_LINES: usize = 8;

pub(super) fn view(p: &ItemPanel, e: &Editing, t: &Theme, tr: &T) -> El {
    let field = text_input(&e.field, LEAD)
        .key(EDIT_FIELD)
        .label(tr.edit_label())
        .color(t.text)
        .w_full()
        .on_edit_opt(|s: &mut State| {
            s.panel
                .as_mut()
                .and_then(|p| p.editing.as_mut())
                .map(|e| &mut e.field)
        });
    let boxed = field_box(
        t,
        "item-edit-box",
        FieldLook {
            focused: e.field.focused,
            error: e.failed || e.replaced,
            area: true,
            ..FieldLook::default()
        },
        auto_grow(field, 1, MAX_LINES).key("item-edit-scroll"),
    )
    .h_fit();
    let status = if e.replaced {
        Some(
            text(tr.no_longer_holds_while_editing())
                .key("item-edit-status")
                .font(type_::SMALL)
                .color(t.danger_text)
                .wrap(),
        )
    } else if e.failed {
        Some(
            error_row(
                t,
                "item-edit-error",
                tr.edit_not_saved(),
                text(tr.text_still_here())
                    .key("item-edit-why")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                None,
            )
            .key("item-edit-status"),
        )
    } else {
        None
    };
    let ready = item::can_save(p);
    let saving = e.asked.is_some();
    let save = Button::new(
        "item-edit-save",
        if e.failed { tr.try_again() } else { tr.save() },
    )
    // The primary only while there is something to save (and while it is being saved).
    .kind(if ready || saving {
        Kind::Primary
    } else {
        Kind::Bordered
    })
    .cap(tr.ctrl_enter())
    // «Tentar de novo» with its key is the widest label: the button keeps this width in every state.
    .min_w(size::EDIT_SAVE)
    .loading(saving)
    .disabled(!ready && !saving)
    .on_press(item::save_edit)
    .el(t);
    let cancel = Button::new("item-edit-cancel", tr.cancel())
        .cap(tr.esc())
        .disabled(saving)
        .on_press(|s: &mut State, tx: &mut Tx| item::cancel_edit(s, tx))
        .el(t);
    col()
        .key("item-edit")
        .gap(space::S8)
        .child(boxed)
        .children(status)
        .child(
            row()
                .key("item-edit-actions")
                .flex_wrap()
                .items_center()
                .gap(space::S8)
                .child(save)
                .child(cancel),
        )
}
