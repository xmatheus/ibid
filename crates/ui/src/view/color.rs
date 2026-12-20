//! A project's icon (`.pic`): the book with a linked GitHub repository, the folder without, drawn
//! in the colour the person chose; and the popover that chooses it (`.popup.is-colors`, board
//! `projeto/03`).

use ibid_core::ids::EntityId;
use ibid_core::model::{ProjectColor, Rgb};
use ibid_core::usecases::SidebarRow;
use rune::{
    Align, El, FocusGroupAxis, FocusGroupMove, Side, Tx, col, el, icon, row, text, text_input,
};

use super::parts::{Button, FieldLook, Size, field_box, key_hints};
use crate::i18n::T;
use crate::icons;
use crate::screens::color::{
    AREA, ColorFrom, ColorPopover, Custom, HEAD_BUTTON, HEX, HUE, choose, close, focused,
    row_icon_key, row_of,
};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};

/// `.sw`: the swatch target; `.sw::before`: the colour disc; `.sw svg.ic`: the check.
const SWATCH: f32 = 24.0;
const DISC: f32 = 16.0;
const CHECK: f32 = 12.0;
/// `.sw.is-on`: the ring of the chosen swatch.
const RING: f32 = 2.0;

/// The icon of a project: its kind and colour come from its sidebar row; one not listed there is a
/// folder in the default colour. The colour is only the stroke: the name and the row do not change.
pub(crate) fn glyph(s: &State, t: &Theme, tr: &T, id: EntityId, px: f32) -> El {
    glyph_of(row_of(s, id), t, tr, px)
}

/// The one place that picks book or folder, and the colour, from a sidebar row (see `glyph`).
pub(crate) fn glyph_of(row: Option<&SidebarRow>, t: &Theme, tr: &T, px: f32) -> El {
    let (from_host, c) = row.map_or((false, ProjectColor::Default), |r| (r.from_host, r.color));
    icon(
        if from_host {
            &icons::BOOK
        } else {
            &icons::FOLDER
        },
        px,
    )
    .color(t.project(c))
    .label(tr.project_kind(from_host))
}

/// A swatch (`.sw`): 24 round target, the 16 disc in the middle; the chosen one has the ring and the
/// check, not the colour alone. Enter or a click saves and closes. The focus starts on `focus`:
/// on opening, the chosen one.
fn swatch(t: &Theme, tr: &T, c: ProjectColor, on: bool, focus: bool) -> El {
    let mut sw = el()
        .key(format!("swatch-{}", c.word()))
        .role("radio")
        .label(tr.color_name(c))
        .checked(on)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .size(SWATCH, SWATCH)
        .radius(radius::FULL)
        .center()
        .hover_fill(t.tint_hover)
        .child(
            el().key(format!("swatch-{}-disc", c.word()))
                .size(DISC, DISC)
                .radius(radius::FULL)
                .fill(t.project(c))
                .center()
                .children(on.then(|| {
                    icon(&icons::CHECK_SWATCH, CHECK)
                        .key("swatch-check")
                        .color(t.surface)
                })),
        )
        .on_press(move |s: &mut State| choose(s, c));
    if on {
        sw = sw.border(RING, t.text);
    }
    if focus {
        sw = sw.autofocus();
    }
    sw
}

/// The open popover, under the icon it was opened from. ← → walk the swatches (the name of the one
/// with the focus shows below), Enter or a click saves and closes, Esc closes with no change; the
/// modal gives the focus back to what had it, the button or the row it was opened from. `None` if
/// the project left the sidebar.
pub(crate) fn popover(s: &State, p: &ColorPopover, t: &Theme, tr: &T, window_h: f32) -> Option<El> {
    let project = row_of(s, p.project)?;
    let anchor = match p.from {
        ColorFrom::Head => HEAD_BUTTON.to_owned(),
        ColorFrom::Row => row_icon_key(p.project),
    };
    let chosen = project.color;
    let tenth = crate::screens::color::tenth(s, p.project).map(ProjectColor::Custom);
    let all: Vec<ProjectColor> = ProjectColor::ALL.into_iter().chain(tenth).collect();
    let moves = all.clone();
    let swatches = row()
        .key("colors-swatches")
        .role("radiogroup")
        .label(tr.color_group())
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        // The arrows only move: the colour changes on Enter or a click (manual activation).
        .no_focus_follows()
        .gap(space::S8)
        .on_focus_group_move(move |s: &mut State, mv: FocusGroupMove, _: &mut Tx| {
            focused(s, moves.get(mv.index).copied());
        })
        .children(all.into_iter().map(|c| {
            swatch(
                t,
                tr,
                c,
                c == chosen,
                c == p.focus && p.custom.is_none() && !p.on_other,
            )
        }))
        .child(other_swatch(t, tr));
    let name = row()
        .key("colors-name")
        .mt(space::S8)
        .h(type_::SMALL.line_height)
        .gap(space::S4)
        .items_center()
        .child(
            text(if p.custom.is_some() {
                tr.other_color_name().to_owned()
            } else if p.on_other {
                tr.other_color().to_owned()
            } else {
                tr.color_name(p.focus)
            })
            .key("colors-name-text")
            .font(type_::SMALL)
            .color(t.text),
        )
        .children(
            match (p.custom.is_some(), p.on_other, p.focus == chosen) {
                (false, true, _) => Some(tr.opens_picker()),
                (false, false, true) => Some(tr.color_chosen()),
                _ => None,
            }
            .map(|said| {
                text(format!("· {said}"))
                    .key("colors-name-chosen")
                    .font(type_::SMALL)
                    .color(t.text_muted)
            }),
        );
    let hints = if p.custom.is_some() {
        key_hints(
            t,
            "colors-hint",
            &[
                (tr.tab_key(), tr.hint_switch()),
                (tr.left_right(), tr.hint_move()),
                (tr.enter(), tr.hint_apply()),
                (tr.esc(), tr.hint_back()),
            ],
        )
    } else {
        key_hints(
            t,
            "colors-hint",
            &[
                (tr.left_right(), tr.hint_choose()),
                (tr.enter(), tr.hint_apply()),
                (tr.esc(), tr.hint_closes()),
            ],
        )
    };
    let made = p
        .custom
        .as_ref()
        .map(|c| custom(project, c, t, tr, window_h));
    Some(
        col()
            .key("colors")
            .role("dialog")
            .label(tr.icon_color_of(&project.name))
            .anchored(anchor, Side::Bottom, Align::Start, space::S4)
            .w(size::COLORS)
            .max_w_frac(1.0)
            .modal_tx(true, |s: &mut State, _: &mut Tx| close(s))
            .on_key(crate::screens::color::on_key)
            // Still open here means the view dropped it (its project merged away, its row out of
            // view): the opener is gone, so the focus goes to the screen's home instead of nowhere.
            .on_unmount(|s: &mut State, tx: &mut Tx| {
                if let Some(p) = s.colors.open.take() {
                    if crate::screens::color::row_of(s, p.project).is_none() {
                        let said = T(s.lang).color_project_gone();
                        tx.announce(said, rune::LiveRegion::Polite);
                    }
                    crate::nav::focus_home(s, tx);
                }
            })
            .fill(t.surface)
            .radius(radius::LG)
            .border(size::STROKE, t.shadow_ring)
            .shadow(shadow::Y, shadow::BLUR, t.shadow)
            .child(
                col()
                    .pt(space::S16)
                    .px(space::S16)
                    .child(swatches)
                    .child(name)
                    .children(made),
            )
            .child(
                row()
                    .key("colors-foot")
                    .mt(space::S16)
                    .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
                    .pt(space::S8)
                    .px(space::S16)
                    .pb(space::S8)
                    .child(hints),
            ),
    )
}

/// The area's and the strip's marker: a ring that shows on any colour.
const MARK: f32 = 12.0;
/// The area's height as drawn (board `projeto/cabecalho`, colour A·2), and in a window too short for
/// it (720 × 480), where the open popover must still fit under the page's icon.
const AREA_H: f32 = 144.0;
const AREA_SHORT: f32 = 56.0;
/// The window height from which the area has its drawn height.
const TALL_WINDOW: f32 = 640.0;
/// The hue strip's height.
const STRIP: f32 = 16.0;
/// «Hex» before the field, and the field.
const HEX_LABEL: f32 = 32.0;
const HEX_FIELD: f32 = 128.0;

/// «Outra cor…»: the last target of the swatches' row, a disc of every hue; ↵ or a click opens the
/// picker under the swatches.
fn other_swatch(t: &Theme, tr: &T) -> El {
    el().key("colors-other")
        .role("radio")
        .label(tr.other_color_name())
        .help(tr.other_color())
        .checked(false)
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .size(SWATCH, SWATCH)
        .radius(radius::FULL)
        .center()
        .hover_fill(t.tint_hover)
        .child(
            el().key("colors-other-disc")
                .size(DISC, DISC)
                .radius(radius::FULL)
                .linear_gradient(std::f32::consts::FRAC_PI_2, crate::theme::hue_stops()),
        )
        .on_press(crate::screens::color::expand)
}

fn marker(t: &Theme, key: &str, x: f32, y: f32) -> El {
    el().key(key)
        .absolute(x - MARK / 2.0, y - MARK / 2.0)
        .size(MARK, MARK)
        .radius(radius::FULL)
        .border(size::FOCUS_RING, t.surface)
}

/// A preview tile: the project's icon and name in one theme's own colours.
fn tile(project: &SidebarRow, shown: Option<Rgb>, dark: bool, tr: &T) -> El {
    let look = crate::theme::preview(dark);
    let glyph = icon(
        if project.from_host {
            &icons::BOOK
        } else {
            &icons::FOLDER
        },
        size::ICON,
    )
    .color(shown.map_or(look.text_muted, crate::theme::chosen));
    let caption = if dark { tr.on_dark() } else { tr.on_light() };
    col()
        .key(if dark {
            "colors-preview-dark"
        } else {
            "colors-preview-light"
        })
        .label(caption)
        .grow(1.0)
        .min_w(0.0)
        .px(space::S8)
        .py(space::S8)
        .radius(radius::MD)
        .border(size::STROKE, look.border)
        .fill(look.surface)
        .child(
            row().gap(space::S8).items_center().child(glyph).child(
                text(project.name.clone())
                    .font(type_::SMALL)
                    .color(look.text)
                    .min_w(0.0)
                    .truncate(),
            ),
        )
        .child(
            text(caption)
                .font(type_::HINT)
                .color(look.text_muted)
                .mt(space::S4),
        )
}

/// «Outra cor…» open (board `projeto/cabecalho`, colour A·2): under a divider, the saturation and
/// lightness area, the hue strip, «Hex» with its field and «Aplicar», the line that says what is
/// wrong with the hex, and the icon in each theme; the popover keeps its width.
fn custom(project: &SidebarRow, c: &Custom, t: &Theme, tr: &T, window_h: f32) -> El {
    let inner = size::COLORS - 2.0 * space::S16;
    let area_h = if window_h >= TALL_WINDOW {
        AREA_H
    } else {
        AREA_SHORT
    };
    let (across, down) = crate::theme::area_stops(c.h);
    let area = el()
        .key(AREA)
        .role("slider")
        .label(tr.area_said(c.s, c.l))
        .focusable(true)
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .w(inner)
        .h(area_h)
        .radius(radius::MD)
        .linear_gradient(std::f32::consts::FRAC_PI_2, across)
        .child(
            el().absolute(0.0, 0.0)
                .w(inner)
                .h(area_h)
                .radius(radius::MD)
                .linear_gradient(std::f32::consts::PI, down),
        )
        .child(marker(
            t,
            "colors-area-mark",
            c.s * inner,
            (1.0 - c.l) * area_h,
        ))
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            crate::screens::color::area_at(s, d.x, d.y, d.w, d.h)
        });
    let hue = el()
        .key(HUE)
        .role("slider")
        .label(tr.hue_said(c.h))
        .focusable(true)
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .mt(space::S8)
        .w(inner)
        .h(STRIP)
        .radius(radius::FULL)
        .linear_gradient(std::f32::consts::FRAC_PI_2, crate::theme::hue_stops())
        .child(marker(
            t,
            "colors-hue-mark",
            c.h / 360.0 * inner,
            STRIP / 2.0,
        ))
        .on_drag(|s: &mut State, d: &mut rune::Drag, _: &mut Tx| {
            crate::screens::color::hue_at(s, d.x, d.w)
        });
    let field = text_input(&c.hex, type_::MONO)
        .key(HEX)
        .label(tr.hex_label())
        .color(t.text)
        .w_full()
        .on_edit_opt(|s: &mut State| {
            s.colors
                .open
                .as_mut()
                .and_then(|p| p.custom.as_mut())
                .map(|c| &mut c.hex)
        })
        .on_input_change(|s: &mut State, _: &mut Tx| crate::screens::color::hex_edited(s))
        .on_submit(|s: &mut State, _: &mut Tx| crate::screens::color::apply(s))
        // The field keeps its keys from the popover's: Esc here goes back to the swatches too.
        .on_input_key(|s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx| {
            ev.key == rune::Key::Escape && crate::screens::color::on_key(s, ev, tx)
        });
    // The last colour that was one: the preview keeps it while the field is wrong.
    let shown = Some(c.color());
    let hex_row = row()
        .key("colors-hex-row")
        .mt(space::S8)
        .gap(space::S8)
        .items_center()
        .child(
            text(tr.hex_label())
                .key("colors-hex-label")
                .font(type_::SMALL)
                .color(t.text_muted)
                .w(HEX_LABEL),
        )
        .child(
            field_box(
                t,
                "colors-hex-box",
                FieldLook {
                    focused: c.hex.focused,
                    error: c.bad,
                    ..FieldLook::default()
                },
                field,
            )
            .w(HEX_FIELD),
        )
        .child(row().grow(1.0))
        .child(
            Button::new("colors-apply", tr.apply())
                .size(Size::Sm)
                .disabled(c.bad)
                .on_press(crate::screens::color::apply)
                .el(t),
        );
    let help = text(if c.bad {
        tr.not_a_color(c.hex.text.trim())
    } else {
        String::new()
    })
    .key("colors-hex-error")
    .role(if c.bad { "alert" } else { "status" })
    .font(type_::HINT)
    .color(t.danger_text)
    .min_h(type_::SMALL.line_height)
    .mt(space::S4)
    .pl(HEX_LABEL + space::S8)
    .wrap();
    col()
        .key("colors-custom")
        .mt(space::S8)
        .mx(-space::S16)
        .px(space::S16)
        .pt(space::S8)
        .border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider)
        .child(area)
        .child(hue)
        .child(hex_row)
        .child(help)
        .child(
            row()
                .key("colors-preview")
                .gap(space::S8)
                .mt(space::S4)
                .child(tile(project, shown, true, tr))
                .child(tile(project, shown, false, tr)),
        )
}

#[cfg(test)]
mod tests;
