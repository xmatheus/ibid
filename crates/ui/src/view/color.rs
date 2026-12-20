//! A project's icon (`.pic`): the book with a linked GitHub repository, the folder without, drawn
//! in the colour the person chose; and the popover that chooses it (`.popup.is-colors`, board
//! `projeto/03`).

use ibid_core::ids::EntityId;
use ibid_core::model::ProjectColor;
use ibid_core::usecases::SidebarRow;
use rune::{Align, El, FocusGroupAxis, FocusGroupMove, Side, Tx, col, el, icon, row, text};

use super::parts::key_hints;
use crate::i18n::T;
use crate::icons;
use crate::screens::color::{
    ColorFrom, ColorPopover, HEAD_BUTTON, choose, close, focused, row_icon_key, row_of,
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
        .key(format!("swatch-{}", c.as_str()))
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
            el().key(format!("swatch-{}-disc", c.as_str()))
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
    let swatches = row()
        .key("colors-swatches")
        .role("radiogroup")
        .label(tr.color_group())
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Horizontal)
        // The arrows only move: the colour changes on Enter or a click (manual activation).
        .no_focus_follows()
        .gap(space::S8)
        .on_focus_group_move(|s: &mut State, mv: FocusGroupMove, _: &mut Tx| {
            if let Some(c) = ProjectColor::ALL.get(mv.index) {
                focused(s, *c);
            }
        })
        .children(ProjectColor::ALL.map(|c| swatch(t, tr, c, c == chosen, c == p.focus)));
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
        }));
    let hints = key_hints(
        t,
        "colors-hint",
        &[
            (tr.left_right(), tr.hint_choose()),
            (tr.enter(), tr.hint_apply()),
            (tr.esc(), tr.hint_closes()),
        ],
    );
    Some(
        col()
            .key("colors")
            .role("dialog")
            .label(tr.icon_color_of(&project.name))
            .anchored(anchor, Side::Bottom, Align::Start, space::S4)
            .modal_tx(true, |s: &mut State, _: &mut Tx| close(s))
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
                    .child(name),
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

#[cfg(test)]
mod tests;
