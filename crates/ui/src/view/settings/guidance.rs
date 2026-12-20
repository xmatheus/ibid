//! Settings › Guidance: the text that goes along with each note, in the tall editor. Saved only by
//! the button (or `Ctrl S`); the text stays when switching section or leaving the screen.

use ibid_core::prompt::DEFAULT_GUIDANCE;
use rune::{El, Tx, auto_grow, icon, row, text, text_input};

use super::super::parts::{Button, FieldLook, Kind, error_row, field_box, spinner};
use super::section;
use crate::i18n::T;
use crate::icons;
use crate::screens::settings::{can_save, edited, restore_default, save_guidance};
use crate::state::{GuidanceStatus, State};
use crate::theme::{Theme, size, space, type_};

/// `failed`: reading the settings did not work (the body says so at the top, with «Tentar de
/// novo»). `narrow`: the editor is 160 high instead of 400.
pub(super) fn view(s: &State, failed: bool, t: &Theme, tr: &T, narrow: bool) -> El {
    let g = &s.settings.guidance;
    let sec = section(t, "settings-guidance", tr.guidance_intro());
    let tall = if narrow {
        size::AREA_TALL_NARROW
    } else {
        size::AREA_TALL
    };
    // How many 24-high lines fit in the box (with 8 above and below).
    let lines = ((tall - 2.0 * space::S8) / type_::BODY.line_height) as usize;
    // Before the database answers, an empty field would say nothing is saved: the box the editor
    // will fill, with what is happening in it; no «Guardar» and no «Restaurar o padrão».
    if !g.loaded {
        return if failed {
            sec
        } else {
            sec.child(
                field_box(
                    t,
                    "guidance-box",
                    FieldLook {
                        area: true,
                        disabled: true,
                        ..FieldLook::default()
                    },
                    row()
                        .key("guidance-loading")
                        .w_full()
                        .h_full()
                        .gap(space::S8)
                        .center()
                        .child(spinner(t, "guidance-loading-spin"))
                        .child(
                            text(tr.reading_saved())
                                .font(type_::SMALL)
                                .color(t.text_muted),
                        ),
                )
                .h(tall),
            )
        };
    }
    let field = text_input(&g.field, type_::BODY)
        .key("guidance-field")
        .label(tr.guidance_label())
        .color(t.text)
        .w_full()
        .on_edit_opt(|s: &mut State| Some(&mut s.settings.guidance.field))
        .on_input_change(|s: &mut State, _: &mut Tx| edited(s));
    let empty = g.field.text.trim().is_empty();
    let area = field_box(
        t,
        "guidance-box",
        FieldLook {
            focused: g.field.focused,
            error: empty,
            area: true,
            ..FieldLook::default()
        },
        auto_grow(field, lines, lines).key("guidance-scroll"),
    )
    .h(tall);
    // Empty: the sentence under the field, in the error tone; the bar keeps only its buttons.
    let empty_says = empty.then(|| {
        text(tr.guidance_empty())
            .key("guidance-status")
            .font(type_::SMALL)
            .color(t.danger_text)
            .mt(space::S4)
            .wrap()
    });
    let status: Option<El> = if empty {
        None
    } else {
        match g.status {
            GuidanceStatus::Same => None,
            GuidanceStatus::Changed => Some(
                text(tr.guidance_changed())
                    .key("guidance-status")
                    .font(type_::SMALL)
                    .color(t.text_muted),
            ),
            GuidanceStatus::Saving(..) => Some(
                row()
                    .key("guidance-status")
                    .gap(space::S8)
                    .items_center()
                    .child(spinner(t, "guidance-spin"))
                    .child(
                        text(tr.guidance_saving())
                            .font(type_::SMALL)
                            .color(t.text_muted),
                    ),
            ),
            GuidanceStatus::SavedNow => Some(
                row()
                    .key("guidance-status")
                    .gap(space::S8)
                    .items_center()
                    .min_w(0.0)
                    .shrink()
                    .child(icon(&icons::CHECK, size::ICON).color(t.success))
                    .child(
                        text(tr.guidance_saved_now())
                            .font(type_::SMALL)
                            .color(t.text_muted)
                            .min_w(0.0)
                            .shrink()
                            .wrap(),
                    ),
            ),
            GuidanceStatus::NotSaved => Some(
                error_row(
                    t,
                    "guidance-not-saved",
                    tr.setting_not_saved(),
                    text(tr.create_no_answer())
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap(),
                    None,
                )
                .key("guidance-status")
                .min_w(0.0)
                .shrink(),
            ),
        }
    };
    let not_saved = g.status == GuidanceStatus::NotSaved;
    let saving = matches!(g.status, GuidanceStatus::Saving(..));
    // The primary only while there is an unsaved change (and while it is being saved).
    let primary = can_save(g) || saving;
    let save = Button::new(
        "guidance-save",
        if not_saved { tr.try_again() } else { tr.save() },
    )
    .kind(if primary {
        Kind::Primary
    } else {
        Kind::Bordered
    })
    .cap(tr.ctrl_s())
    // «Tentar de novo» is the widest label: the button keeps this width in every state.
    .min_w(size::GUIDANCE_SAVE)
    .loading(saving)
    .disabled(!primary)
    .on_press(save_guidance)
    .el(t);
    // `.saved`: the state on the left; «Restaurar o padrão» and «Guardar» at the end.
    let mut bar = row()
        .key("guidance-bar")
        .w_full()
        // Two lines of the failure sentence, always reserved: the row never grows.
        .min_h(size::GUIDANCE_BAR)
        .mt(space::S8)
        .gap(space::S8)
        .items_center()
        .children(status)
        .child(rune::el().grow(1.0));
    if g.field.text != DEFAULT_GUIDANCE {
        bar = bar.child(
            Button::new("guidance-restore", tr.restore_default())
                .on_press(restore_default)
                .el(t),
        );
    }
    sec.child(area).children(empty_says).child(bar.child(save))
}
