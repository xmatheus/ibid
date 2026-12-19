//! As peças das imagens no campo de escrever (board 07): as miniaturas, "Anexar", o lugar de
//! soltar e a linha que diz o que está sendo lido, o que vai junto ou o que não entrou.

use rune::{El, col, icon, row, text};

use super::composer::with_field;
use super::parts::{Tag, link, tag, thumb};
use crate::attach::{self, Refused};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, size, space, type_};

/// `.composer .attach`: as miniaturas do que vai com a nota, cada uma com o × de tirar.
pub(crate) fn thumbs(chat: &Chat, t: &Theme, tr: &T) -> El {
    let shown = chat.composer.attached.iter().map(|a| {
        let id = a.id;
        let x = row()
            .key(format!("thumb-x-{id}"))
            .role("button")
            .label(tr.remove_image())
            .focusable(true)
            .press_on_return()
            .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
            .absolute(
                size::THUMB_W - size::THUMB_X + size::THUMB_X_OUT,
                -size::THUMB_X_OUT,
            )
            .w(size::THUMB_X)
            .h(size::THUMB_X)
            .radius(radius::FULL)
            .fill(t.surface)
            .border(size::STROKE, t.border)
            .hover_border(t.border_hover)
            .center()
            .child(icon(&icons::CLOSE, size::THUMB_X_ICON).color(t.text))
            .on_press(move |s: &mut State| {
                with_field(s, |c, _| attach::remove(c, id));
            });
        let label = a.image.name.as_deref().unwrap_or(tr.image());
        col()
            .w(size::THUMB_W)
            .h(size::THUMB_H)
            .child(thumb(t, &format!("thumb-{id}"), label, a.thumb.as_ref()))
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

/// `.btn.sm.plain` com o clipe: o seletor de arquivos do sistema.
pub(crate) fn button(t: &Theme, tr: &T) -> El {
    row()
        .key("attach")
        .role("button")
        .label(tr.attach())
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .h(size::CONTROL)
        .px(space::S8)
        .radius(radius::MD)
        .items_center()
        .gap(space::S8)
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(&icons::CLIP, size::ICON).color(t.text))
        .child(text(tr.attach()).font(type_::SMALL).color(t.text))
        .on_press(attach::choose)
}

/// `.composer.is-drop .input`: o ícone e "Solte para anexar à nota", sobre o texto escondido.
pub(crate) fn drop_here(t: &Theme, tr: &T) -> El {
    row()
        .key("drop-here")
        .absolute(space::S16, space::S16)
        .items_center()
        .gap(space::S8)
        .child(icon(&icons::IMAGE, size::ICON).color(t.text_muted))
        .child(text(tr.drop_here()).font(type_::BODY).color(t.text_muted))
}

/// No lugar da dica de teclas: o que está sendo lido, o que não entrou ou o que vai junto.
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
        // Uma leitura que trava: dá para desistir dela e enviar.
        return Some(
            row()
                .items_center()
                .gap(space::S8)
                .min_w(0.0)
                .shrink()
                .child(hint(tr.reading_images(chat.composer.reading)))
                .child(link(t, "cancel-read", tr.cancel_read().into()).on_press(
                    |s: &mut State| {
                        if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                            attach::cancel_reading(c);
                        }
                    },
                )),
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

/// "Não anexado" e por quê (board 07).
fn refused(t: &Theme, tr: &T, r: &Refused) -> El {
    row()
        .key("attach-error")
        .shrink()
        .min_w(0.0)
        .clip_x()
        .items_center()
        .gap(space::S8)
        .child(tag(
            t,
            Tag::Danger,
            "attach-error-tag",
            tr.not_attached().into(),
        ))
        .child(
            text(tr.not_attached_why(r.name.as_deref(), r.count, (!r.mixed).then_some(r.why)))
                .key("attach-error-why")
                .font(type_::HINT)
                .color(t.text_muted)
                .min_w(0.0)
                .shrink()
                .wrap(),
        )
}
