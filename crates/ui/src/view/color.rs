//! A project's icon (`.pic`): the book with a linked GitHub repository, the folder without, drawn
//! in the colour the person chose; and the popover that chooses it (`.popup.is-colors`, board
//! `projeto/03`).

use ibid_core::ids::EntityId;
use ibid_core::model::ProjectColor;
use ibid_core::usecases::SidebarRow;
use rune::{
    Align, El, FocusGroupAxis, FocusGroupMove, Side, Tx, col, el, icon, row, text, text_input,
};

use super::parts::{Button, FieldLook, Kind, field_box, key_hints, link};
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
pub(crate) fn popover(s: &State, p: &ColorPopover, t: &Theme, tr: &T) -> Option<El> {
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
            if let Some(c) = moves.get(mv.index) {
                focused(s, *c);
            }
        })
        .children(
            all.into_iter()
                .map(|c| swatch(t, tr, c, c == chosen, c == p.focus && p.custom.is_none())),
        );
    let name = row()
        .key("colors-name")
        .mt(space::S8)
        .h(type_::SMALL.line_height)
        .gap(space::S4)
        .items_center()
        .child(
            text(tr.color_name(p.focus))
                .key("colors-name-text")
                .font(type_::SMALL)
                .color(t.text),
        )
        .children((p.focus == chosen).then(|| {
            text(format!("· {}", tr.color_chosen()))
                .key("colors-name-chosen")
                .font(type_::SMALL)
                .color(t.text_muted)
        }))
        .child(row().grow(1.0))
        .children(p.custom.is_none().then(|| {
            link(t, "colors-other", tr.other_color().into(), false)
                .on_press(crate::screens::color::expand)
        }));
    let hints = if p.custom.is_some() {
        key_hints(
            t,
            "colors-hint",
            &[
                (tr.tab_parts(), tr.hint_parts()),
                (tr.enter(), tr.hint_apply()),
                (tr.esc(), tr.hint_back_to_options()),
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
    let made = p.custom.as_ref().map(|c| custom(project, c, t, tr));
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
/// The area's height: the open popover fits under the page's icon in the 720 × 480 window.
const AREA_H: f32 = 120.0;
/// The hue strip's height.
const STRIP: f32 = 12.0;
/// A preview tile: the icon on the dark ground and on the light one.
const TILE: f32 = 32.0;

fn marker(t: &Theme, key: &str, x: f32, y: f32) -> El {
    el().key(key)
        .absolute(x - MARK / 2.0, y - MARK / 2.0)
        .size(MARK, MARK)
        .radius(radius::FULL)
        .border(size::FOCUS_RING, t.surface)
}

/// «Outra cor…»: the saturation and lightness area, the hue strip, the hex field with «Aplicar»
/// and the icon on a dark and on a light ground, in the popover's same width.
fn custom(project: &SidebarRow, c: &Custom, t: &Theme, tr: &T) -> El {
    let inner = size::COLORS - 2.0 * space::S16;
    let tall = AREA_H;
    let (across, down) = crate::theme::area_stops(c.h);
    let area = el()
        .key(AREA)
        .role("slider")
        .label(tr.area_said(c.s, c.l))
        .focusable(true)
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .w(inner)
        .h(tall)
        .radius(radius::MD)
        .linear_gradient(std::f32::consts::FRAC_PI_2, across)
        .child(
            el().absolute(0.0, 0.0)
                .w(inner)
                .h(tall)
                .radius(radius::MD)
                .linear_gradient(std::f32::consts::PI, down),
        )
        .child(marker(
            t,
            "colors-area-mark",
            c.s * inner,
            (1.0 - c.l) * tall,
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
        .mt(space::S16)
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
    let shown = (!c.bad).then(|| c.color());
    let (dark, light) = crate::theme::preview_grounds();
    let tile = |key: &str, ground, label: &str| {
        let glyph = icon(
            if project.from_host {
                &icons::BOOK
            } else {
                &icons::FOLDER
            },
            size::ICON,
        );
        let glyph = match shown {
            Some(made) => glyph.color(crate::theme::chosen(made)),
            None => glyph.color(t.text_muted),
        };
        el().key(key)
            .label(label.to_owned())
            .size(TILE, TILE)
            .radius(radius::MD)
            .border(size::STROKE, t.border)
            .fill(ground)
            .center()
            .child(glyph)
    };
    let hex_row = row()
        .key("colors-hex-row")
        .mt(space::S16)
        .gap(space::S8)
        .items_center()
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
            .grow(1.0)
            .min_w(0.0),
        )
        .child(
            Button::new("colors-apply", tr.apply())
                .kind(Kind::Primary)
                .disabled(c.bad)
                .on_press(crate::screens::color::apply)
                .el(t),
        )
        .child(tile("colors-preview-dark", dark, tr.on_dark()))
        .child(tile("colors-preview-light", light, tr.on_light()));
    let mut out = col()
        .key("colors-custom")
        .mt(space::S16)
        .child(area)
        .child(hue)
        .child(hex_row);
    if c.bad {
        out = out.child(
            text(tr.not_a_color(c.hex.text.trim()))
                .key("colors-hex-error")
                .role("alert")
                .font(type_::SMALL)
                .color(t.danger_text)
                .mt(space::S4)
                .wrap(),
        );
    }
    out
}

#[cfg(test)]
mod tests;
