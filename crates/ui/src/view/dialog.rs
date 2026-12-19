//! O menu "mais" de cada mensagem e o diálogo de apagar para sempre (board 07): a única ação
//! destrutiva do app, feita só pelo botão destrutivo do diálogo.

use ibid_core::ids::MessageId;
use rune::{Align, El, Side, Tx, col, el, icon, row, text};

use super::message::{act, with_chat};
use super::parts::{Button, Tag, button, strong, tag};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, PurgeDialog, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::Job;

fn more_key(id: MessageId) -> String {
    format!("more-{}", id.0)
}

/// O botão "mais" de uma mensagem, à direita dela: abre o menu, também pelo teclado.
pub(crate) fn more(t: &Theme, tr: &T, id: MessageId) -> El {
    row()
        .key(more_key(id))
        .role("button")
        .label(tr.more_actions())
        .focusable(true)
        .press_on_return()
        .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
        .w(size::CONTROL_SM)
        .h(size::CONTROL_SM)
        .radius(radius::MD)
        .center()
        // Na margem à direita da mensagem, fora da coluna do texto: não toma largura dele.
        .pin(None, Some(0.0), Some(-space::S32), None)
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(&icons::MORE, size::ICON).color(t.text_muted))
        .on_press(move |s: &mut State| {
            with_chat(s, |c| {
                c.menu = if c.menu == Some(id) { None } else { Some(id) }
            });
        })
}

/// O menu aberto abaixo do "mais", com "Apagar para sempre…" já em foco; Esc ou um clique fora
/// fecham, e o foco volta ao "mais".
pub(crate) fn menu(t: &Theme, tr: &T, id: MessageId) -> El {
    let item = row()
        .key(format!("menu-purge-{}", id.0))
        .role("menuitem")
        .focusable(true)
        .press_on_return()
        .autofocus()
        .focus_ring(size::FOCUS_RING, 0.0, t.focus)
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::SM)
        .items_center()
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(
            text(tr.purge_menu())
                .font(type_::SMALL)
                .color(t.danger_text),
        )
        .on_press(move |s: &mut State| open(s, id));
    col()
        .key(format!("menu-{}", id.0))
        .role("menu")
        .anchored(more_key(id), Side::Bottom, Align::End, space::S4)
        .modal_tx(true, |s: &mut State, _: &mut Tx| {
            with_chat(s, |c| c.menu = None);
        })
        .focus_return(more_key(id))
        .padding(space::S4)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::Y, shadow::BLUR, t.shadow)
        .child(item)
}

/// "Apagar para sempre…": fecha o menu, abre o diálogo e pede a prévia ao trabalhador.
fn open(s: &mut State, id: MessageId) {
    with_chat(s, |c| {
        c.menu = None;
        c.purge = Some(PurgeDialog {
            id,
            preview: None,
            error: None,
        });
    });
    act(s, id, Job::Preview(id));
}

fn close(s: &mut State) {
    with_chat(s, |c| c.purge = None);
}

/// O diálogo sobre a janela inteira: o véu e o painel de 384 no meio. Abre com o foco em
/// "Cancelar" (Enter nunca apaga); Esc cancela; só o botão destrutivo apaga.
pub(crate) fn layers(chat: &Chat, d: &PurgeDialog, t: &Theme, tr: &T) -> Vec<El> {
    let id = d.id;
    let body = match &d.preview {
        Some(p) => {
            let back: Vec<_> = p
                .comes_back
                .iter()
                .map(|c| (c.kind, c.text.clone()))
                .collect();
            tr.purge_body(p.items, p.images, &back)
        }
        None => tr.purge_reading().to_owned(),
    };
    let busy = chat.acting.values().any(|m| *m == id);
    let confirm = row()
        .key("purge-confirm")
        .role("button")
        .label(tr.purge_confirm())
        .h(size::CONTROL)
        .px(space::S16)
        .radius(radius::MD)
        .items_center()
        .fill(t.surface);
    // `.btn.danger`: borda neutra, texto vermelho; desabilitado até a prévia chegar e enquanto
    // apaga (um segundo aperto não apaga de novo).
    let confirm = if d.preview.is_none() || busy {
        confirm
            .disabled(true)
            .border(size::STROKE, t.divider)
            .child(
                text(tr.purge_confirm())
                    .font(type_::SMALL)
                    .color(t.text_disabled),
            )
    } else {
        confirm
            .focusable(true)
            .press_on_return()
            .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
            .border(size::STROKE, t.border)
            .hover_border(t.border_hover)
            .press_fill(t.fill_1)
            .child(
                text(tr.purge_confirm())
                    .font(type_::SMALL)
                    .color(t.danger_text),
            )
            .on_press(move |s: &mut State| {
                act(s, id, Job::Purge(id));
            })
    };
    let mut panel = col()
        .key("purge-dialog")
        .role("alertdialog")
        .label(tr.purge_title())
        .labelled_by("purge-title")
        .described_by("purge-body")
        .modal_tx(false, |s: &mut State, _: &mut Tx| close(s))
        .focus_return(more_key(id))
        .w(size::PANEL)
        .max_w_frac(1.0)
        .padding(space::S16)
        .fill(t.surface)
        .radius(radius::LG)
        .border(size::STROKE, t.shadow_ring)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong)
        .child(
            text(tr.purge_title())
                .key("purge-title")
                .font(strong(type_::BODY))
                .color(t.text)
                .wrap()
                .mb(space::S8),
        )
        .child(
            text(body)
                .key("purge-body")
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
        );
    if d.error.is_some() {
        panel = panel.child(
            row()
                .mt(space::S8)
                .gap(space::S8)
                .items_center()
                .flex_wrap()
                .child(tag(t, Tag::Danger, "purge-error", tr.not_purged().into()))
                .child(
                    text(tr.purge_no_answer())
                        .key("purge-error-why")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .min_w(0.0)
                        .wrap(),
                ),
        );
    }
    panel = panel.child(
        row()
            .mt(space::S16)
            .justify_end()
            .gap(space::S8)
            .child(
                button(t, Button::Bordered, "purge-cancel", tr.cancel())
                    .autofocus()
                    .on_press(close),
            )
            .child(confirm),
    );
    vec![
        el().key("purge-scrim")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(t.overlay)
            .a11y_hidden(),
        col()
            .key("purge-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .padding(space::S16)
            .center()
            .child(panel),
    ]
}

#[cfg(test)]
mod tests {
    use ibid_core::model::ClaimKind;
    use ibid_core::state::Standing;
    use rune::{Key, Mods};

    use crate::i18n::{Lang, T};
    use crate::sample::replaced;
    use crate::state::Screen;
    use crate::testing::{chat_of, click, el, key, press, settle, tab_to, text_of, with_model};
    use crate::worker::{Event, Job, JobError, Worker};

    const SENTENCE: &str = "A mensagem, a imagem anexada e os 2 itens que vieram dela saem do banco. A decisão anterior, \"Banco: Postgres\", volta a valer. Não dá para desfazer.";

    #[test]
    fn the_sentence_counts_items_and_images_in_the_singular_and_the_plural() {
        let pt = T(Lang::Pt);
        let back = [(ClaimKind::Decision, "Banco: Postgres".to_owned())];
        assert_eq!(pt.purge_body(2, 1, &back), SENTENCE);
        assert_eq!(
            pt.purge_body(1, 0, &[]),
            "A mensagem e o item que veio dela saem do banco. Não dá para desfazer."
        );
        assert_eq!(
            pt.purge_body(2, 2, &[]),
            "A mensagem, as 2 imagens anexadas e os 2 itens que vieram dela saem do banco. Não dá para desfazer."
        );
        assert_eq!(
            pt.purge_body(0, 1, &[]),
            "A mensagem e a imagem anexada saem do banco. Não dá para desfazer."
        );
        assert_eq!(
            pt.purge_body(0, 0, &[]),
            "A mensagem sai do banco. Não dá para desfazer."
        );
        let two = [
            (ClaimKind::Decision, "Banco: Postgres".to_owned()),
            (ClaimKind::Task, "Migrar o banco".to_owned()),
        ];
        assert_eq!(
            pt.purge_body(2, 0, &two),
            "A mensagem e os 2 itens que vieram dela saem do banco. Voltam a valer: \"Banco: Postgres\" e \"Migrar o banco\". Não dá para desfazer."
        );
        assert_eq!(
            T(Lang::En).purge_body(2, 1, &back),
            "The message, the attached image and the 2 items that came from it leave the database. The previous decision, \"Banco: Postgres\", holds again. This cannot be undone."
        );
    }

    #[test]
    fn the_dialog_opens_from_the_more_menu_by_keyboard_and_enter_on_open_cancels() {
        let (notes, _old, new) = replaced(true);
        let (mut rt, _model) = with_model(&notes);
        tab_to(&mut rt, &key("more", new));
        press(&mut rt, Key::Enter, Mods::default());
        assert!(
            el(&rt, &key("menu-purge", new)).focused,
            "o menu abre no item"
        );
        assert_eq!(text_of(&rt, &key("menu-purge", new)), "Apagar para sempre…");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        assert_eq!(
            text_of(&rt, "purge-title"),
            "Apagar esta mensagem para sempre?"
        );
        assert_eq!(text_of(&rt, "purge-body"), SENTENCE);
        assert!(
            el(&rt, "purge-cancel").focused,
            "abre com o foco em Cancelar"
        );
        press(&mut rt, Key::Enter, Mods::default());
        assert!(chat_of(&rt).purge.is_none(), "Enter cancelou");
        std::thread::sleep(std::time::Duration::from_millis(100));
        rt.frame(0.016);
        assert!(rt.find(&key("msg", new)).is_some(), "nada foi apagado");

        click(&mut rt, &key("more", new));
        click(&mut rt, &key("menu-purge", new));
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        press(&mut rt, Key::Escape, Mods::default());
        assert!(chat_of(&rt).purge.is_none(), "Esc cancela");
        assert!(rt.find(&key("msg", new)).is_some());
    }

    #[test]
    fn the_destructive_button_removes_the_message_and_the_old_decision_holds_again() {
        let (notes, old, new) = replaced(true);
        let (mut rt, _model) = with_model(&notes);
        click(&mut rt, &key("more", new));
        click(&mut rt, &key("menu-purge", new));
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        assert_eq!(text_of(&rt, "purge-confirm"), "Apagar para sempre");
        click(&mut rt, "purge-confirm");
        settle(&mut rt, "apagada", |rt| rt.find(&key("msg", new)).is_none());
        settle(&mut rt, "a antiga vale de novo", |rt| {
            chat_of(rt).cards[0].lines[0].standing == Standing::Current
        });
        assert_eq!(chat_of(&rt).cards[0].message.id, old);
        let c = chat_of(&rt);
        assert!(c.purge.is_none() && c.menu.is_none());
        assert!(c.thumbs.is_empty(), "a miniatura dela saiu da memória");
        assert!(rt.find(&key("superseded", old)).is_none());
    }

    #[test]
    fn a_double_press_deletes_once_and_a_failed_delete_keeps_the_message_and_says_why() {
        let (notes, _old, new) = replaced(true);
        let (worker, inbox) = Worker::idle();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::state(Screen::Chat(Box::new(notes.chat())))
        });
        click(&mut rt, &key("more", new));
        click(&mut rt, &key("menu-purge", new));
        let jobs: Vec<_> = inbox.try_iter().collect();
        let (asked, _) = jobs
            .iter()
            .find(|(_, j)| *j == Job::Preview(new))
            .expect("pediu a prévia");
        let asked = *asked;
        assert!(el(&rt, "purge-confirm").disabled, "espera a prévia");
        let preview =
            pollster::block_on(ibid_core::usecases::purge_preview(notes.store(), new)).unwrap();
        rt.update(move |s, tx| {
            crate::events::apply(s, tx, Event::Preview(new, preview));
            crate::events::apply(s, tx, Event::Done(asked));
        });
        rt.frame(0.016);
        click(&mut rt, "purge-confirm");
        click(&mut rt, "purge-confirm");
        let purges: Vec<_> = inbox
            .try_iter()
            .filter(|(_, j)| *j == Job::Purge(new))
            .collect();
        assert_eq!(purges.len(), 1, "apaga uma vez");
        let seq = purges[0].0;
        rt.update(move |s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Failed(
                    Some(seq),
                    JobError::Store(ibid_core::ports::StoreError::NotFound),
                ),
            )
        });
        rt.frame(0.016);
        assert!(rt.find(&key("msg", new)).is_some(), "a mensagem fica");
        assert_eq!(text_of(&rt, "purge-error"), "Não apagada");
        assert!(text_of(&rt, "purge-error-why").contains("A mensagem continua"));
        assert!(!el(&rt, "purge-confirm").disabled, "dá para tentar de novo");
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Removed(new)));
        rt.frame(0.016);
        assert!(
            chat_of(&rt).purge.is_none(),
            "apagada por outro pedido: o diálogo fecha"
        );
    }
}
