//! The image pieces in the compose field (board 07): the thumbnails, "Anexar", the drop
//! target and the line that says what is being read, what goes along or what did not get in.

use rune::{El, col, icon, row, text};

use super::composer::with_field;
use super::parts::{Button, Kind, Size, error_row, link, thumb, thumb_n, thumb_x};
use crate::attach::{self, Refused};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, State};
use crate::theme::{Theme, size, space, type_};

/// `.composer .attach`: the thumbnails of what goes with the note, each with its remove ×.
pub(crate) fn thumbs(chat: &Chat, t: &Theme, tr: &T) -> El {
    let shown = chat.composer.attached.iter().enumerate().map(|(i, a)| {
        let id = a.id;
        let x = thumb_x(t, &format!("thumb-x-{id}"), tr.remove_image()).on_press(
            move |s: &mut State| {
                with_field(s, |c, _| attach::remove(c, id));
            },
        );
        let label = a.image.name.as_deref().unwrap_or(tr.image());
        col()
            .w(size::THUMB_W)
            .h(size::THUMB_H)
            .child(thumb(t, &format!("thumb-{id}"), label, a.thumb.as_ref()))
            .child(thumb_n(t, &format!("thumb-n-{id}"), i + 1))
            .child(x)
    });
    row()
        .key("attached")
        .flex_wrap()
        .gap(space::S8)
        .px(space::S16)
        .pt(space::S8)
        .pb(space::S8)
        .children(shown)
}

/// `.btn.plain` with the paperclip: the system file picker. 32 high, like the adjacent Enviar,
/// but with the 8 side padding of `.btn.sm`.
pub(crate) fn button(t: &Theme, tr: &T) -> El {
    Button::new("attach", tr.attach())
        .kind(Kind::Plain)
        .size(Size::Md)
        .icon(&icons::CLIP)
        .on_press(attach::choose)
        .el(t)
        .px(space::S8)
}

/// `.composer.is-drop .input`: the icon and "Solte para anexar à nota", over the hidden text.
pub(crate) fn drop_here(t: &Theme, tr: &T) -> El {
    row()
        .key("drop-here")
        .absolute(space::S16, space::S16)
        .items_center()
        .gap(space::S8)
        .child(icon(&icons::IMAGE, size::ICON).color(t.text_muted))
        .child(text(tr.drop_here()).font(type_::BODY).color(t.text_muted))
}

/// In place of the key hint: what is being read, what did not get in or what goes along.
pub(crate) fn status(chat: &Chat, t: &Theme, tr: &T) -> Option<El> {
    let hint = |s: String| {
        text(s)
            .key("attach-hint")
            .font(type_::HINT)
            .color(t.text_muted)
    };
    if chat.composer.reading > 0 {
        let slow = chat
            .composer
            .reading_since
            .is_some_and(|at| chat.shell.clock - at >= attach::CANCEL_AFTER);
        if !slow {
            return Some(hint(tr.reading_images(chat.composer.reading)));
        }
        // A read that hangs: it can be given up on and the note submitted.
        return Some(
            row()
                .items_center()
                .gap(space::S8)
                .min_w(0.0)
                .shrink()
                .child(hint(tr.reading_images(chat.composer.reading)))
                .child(
                    link(t, "cancel-read", tr.cancel_read().into(), false).on_press(
                        |s: &mut State| {
                            if let (true, c) = (s.screen.live(), &mut s.chat) {
                                attach::cancel_reading(c);
                            }
                        },
                    ),
                ),
        );
    }
    if let Some(r) = &chat.composer.refused {
        return Some(refused(t, tr, r));
    }
    (!chat.composer.attached.is_empty()).then(|| {
        hint(tr.images_hint(
            chat.composer.attached.len(),
            attach::total_bytes(&chat.composer.attached),
        ))
    })
}

/// "Não anexado" and why (board 07).
fn refused(t: &Theme, tr: &T, r: &Refused) -> El {
    error_row(
        t,
        "attach-error-tag",
        tr.not_attached(),
        text(tr.not_attached_why(r.name.as_deref(), r.count, (!r.mixed).then_some(r.why)))
            .key("attach-error-why")
            .font(type_::HINT)
            .color(t.text_muted)
            .wrap(),
        None,
    )
    .key("attach-error")
    .shrink()
    .min_w(0.0)
    .clip_x()
}
