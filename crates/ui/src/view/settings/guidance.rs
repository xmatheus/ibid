//! Ajustes › Orientações: o texto que vai junto com cada nota. Guardado só pelo botão (ou
//! `Ctrl S`); o texto fica ao sair da tela.

use ibid_core::prompt::DEFAULT_GUIDANCE;
use rune::{El, Tx, auto_grow, icon, row, text, text_input};

use super::super::parts::{Button, FieldLook, error_row, field_box, link, spinner};
use super::section;
use crate::i18n::T;
use crate::icons;
use crate::screens::settings::{can_save, edited, restore_default, save_guidance};
use crate::state::{GuidanceStatus, State};
use crate::theme::{Theme, size, space, type_};

/// Quantas linhas de 24 cabem na caixa de 192 (com 8 em cima e embaixo).
const AREA_LINES: usize = 7;

/// `failed`: a leitura dos ajustes não deu (a tela diz em cima, com «Tentar de novo»).
pub(super) fn view(s: &State, failed: bool, t: &Theme, tr: &T) -> El {
    let g = &s.settings.guidance;
    let sec = section(
        t,
        "settings-guidance",
        tr.section_guidance(),
        tr.guidance_intro(),
        false,
    );
    // Antes de o banco responder, o campo vazio diria que nada está guardado: sem campo, sem
    // «Guardar» e sem «Restaurar o padrão» até o texto chegar.
    if !g.loaded {
        return if failed {
            sec
        } else {
            sec.child(
                row()
                    .key("guidance-loading")
                    .min_h(size::ROW)
                    .gap(space::S8)
                    .items_center()
                    .child(spinner(t, "guidance-loading-spin"))
                    .child(
                        text(tr.reading_saved())
                            .font(type_::SMALL)
                            .color(t.text_muted),
                    ),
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
    let area = field_box(
        t,
        "guidance-box",
        FieldLook {
            focused: g.field.focused,
            area: true,
            ..FieldLook::default()
        },
        auto_grow(field, AREA_LINES, AREA_LINES).key("guidance-scroll"),
    );
    let empty = g.field.text.trim().is_empty();
    let status: Option<El> = if empty {
        Some(
            text(tr.guidance_empty())
                .key("guidance-status")
                .font(type_::SMALL)
                .color(t.text_muted)
                .min_w(0.0)
                .shrink()
                .wrap(),
        )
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
    let save = Button::new(
        "guidance-save",
        if not_saved { tr.try_again() } else { tr.save() },
    )
    .cap(tr.ctrl_s())
    .disabled(!can_save(g))
    .on_press(save_guidance)
    .el(t);
    // `.saved`: o estado à esquerda; «Restaurar o padrão» e «Guardar» no fim.
    let mut bar = row()
        .key("guidance-bar")
        .w_full()
        .min_h(size::CONTROL)
        .mt(space::S8)
        .gap(space::S8)
        .items_center()
        .children(status)
        .child(rune::el().grow(1.0));
    if g.field.text != DEFAULT_GUIDANCE {
        bar = bar.child(
            link(t, "guidance-restore", tr.restore_default().into(), false)
                .on_press(restore_default),
        );
    }
    sec.child(area).child(bar.child(save))
}
