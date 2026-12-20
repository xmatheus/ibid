//! The image viewer (board `chat/12`): the scrim over the whole window and, in the middle, the
//! toolbar (counter, previous, next, close) above the image, fitted inside the window with a
//! margin and never drawn larger than its own pixels.

use std::collections::HashMap;

use rune::{El, Pixels, SurfaceFit, Tx, col, el, row, text};

use super::button::{Button, Kind, Size};
use super::parts::{icon_button, scrim, spinner};
use crate::i18n::T;
use crate::icons;
use crate::screens::viewer::{self, Pic, Viewer};
use crate::theme::{Theme, radius, shadow, size, space, type_};

/// What stays between the dialog and the window's edge.
const MARGIN: f32 = space::S24;
/// The loading block when there is no thumbnail to take the shape from.
const LOADING_W: f32 = 480.0;
const LOADING_H: f32 = 320.0;

/// The size the image is drawn at: its own, or smaller to fit `room`, aspect kept.
pub(crate) fn fitted((w, h): (u32, u32), room: (f32, f32)) -> (f32, f32) {
    let (w, h) = (w as f32, h as f32);
    let k = (room.0 / w).min(room.1 / h).min(1.0);
    (w * k, h * k)
}

/// The room for the image: the window minus the margins and the toolbar.
pub(crate) fn room(window: (f32, f32)) -> (f32, f32) {
    (
        (window.0 - 2.0 * MARGIN).max(1.0),
        (window.1 - 2.0 * MARGIN - size::CONTROL_SM - space::S8).max(1.0),
    )
}

/// The size of the block that stands in for an image still being read: the thumbnail's aspect under
/// the final image's box rules. A thumbnail smaller than its box (`THUMB_PX`) is the image itself,
/// never upscaled; a full-size one stands for an image that fills the room. An image in between
/// arrives smaller than the block: the thumbnail does not say by how much.
fn loading_size(thumb: Option<&Pixels>, room: (f32, f32)) -> (f32, f32) {
    let Some(px) = thumb else {
        return (LOADING_W.min(room.0), LOADING_H.min(room.1));
    };
    let (w, h) = px.size();
    if w.max(h) < crate::attach::THUMB_PX {
        return fitted((w, h), room);
    }
    let k = (room.0 / w as f32).min(room.1 / h as f32);
    (w as f32 * k, h as f32 * k)
}

pub(crate) fn view(
    v: &Viewer,
    thumbs: &HashMap<String, Option<Pixels>>,
    window: (f32, f32),
    t: &Theme,
    tr: &T,
) -> El {
    let room = room(window);
    let total = v.images.len();
    let body = match v.current() {
        Some(Pic::Ready(px)) => {
            let (w, h) = fitted(px.size(), room);
            el().key("viewer-image")
                .role("img")
                .label(tr.image_n(v.at + 1, total))
                .w(w)
                .h(h)
                .radius(radius::MD)
                .clip_rounded(radius::MD)
                .pixels_fit(px, SurfaceFit::Fit)
        }
        Some(Pic::Unreadable) => unreadable(t, tr),
        // Still reading, or nothing yet: a block in the image's place.
        _ => {
            let thumb = v
                .images
                .get(v.at)
                .and_then(|sha| thumbs.get(sha))
                .and_then(Option::as_ref);
            let (w, h) = loading_size(thumb, room);
            row()
                .key("viewer-loading")
                .w(w)
                .h(h)
                .radius(radius::MD)
                .fill(t.fill_2)
                .center()
                .child(spinner(t, "viewer-spin"))
        }
    };
    let mut bar = row()
        .key("viewer-bar")
        .gap(space::S4)
        .items_center()
        .padding(space::S4)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring);
    if total > 1 {
        bar = bar
            .child(
                text(tr.n_of(v.at + 1, total))
                    .key("viewer-count")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .px(space::S8),
            )
            .child(
                icon_button(t, viewer::PREV, &icons::CHEVRON_LEFT, tr.prev_image())
                    .on_press(|s: &mut crate::state::State| viewer::step(s, false)),
            )
            .child(
                icon_button(t, viewer::NEXT, &icons::CHEVRON_RIGHT, tr.next_image())
                    .on_press(|s: &mut crate::state::State| viewer::step(s, true)),
            );
    }
    bar = bar.child(
        icon_button(t, viewer::CLOSE, &icons::CLOSE, tr.close_window())
            .on_press(|s: &mut crate::state::State, tx: &mut Tx| viewer::close(s, tx)),
    );
    let panel = col()
        .key("viewer-dialog")
        .role("dialog")
        .label(tr.image())
        .modal_tx(true, |s: &mut crate::state::State, tx: &mut Tx| {
            viewer::close(s, tx)
        })
        .gap(space::S8)
        .child(row().w_full().justify_end().child(bar))
        .child(row().w_full().justify_center().child(body));
    scrim(t, "viewer-scrim", None, panel)
}

/// In the image's place: what happened and «Fechar».
fn unreadable(t: &Theme, tr: &T) -> El {
    col()
        .key("viewer-error")
        .gap(space::S16)
        .padding(space::S24)
        .items_center()
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        .child(
            text(tr.image_unreadable())
                .key("viewer-error-text")
                .font(type_::BODY)
                .color(t.text),
        )
        .child(
            Button::new("viewer-error-close", tr.close_window())
                .kind(Kind::Bordered)
                .size(Size::Md)
                .on_press(|s: &mut crate::state::State, tx: &mut Tx| viewer::close(s, tx))
                .el(t),
        )
}
