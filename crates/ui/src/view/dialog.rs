//! O menu "mais" de cada mensagem e o diálogo de apagar para sempre (board 07): a única ação
//! destrutiva do app, feita só pelo botão destrutivo do diálogo.

use ibid_core::ids::MessageId;
use rune::{Align, El, Side, Tx, col, el, icon, row, text};

use super::actions::{busy, store_why};
use super::message::{act, with_chat};
use super::parts::{Button, Tag, button, button_sm, strong, tag};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, PurgeDialog, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::{Job, JobError};

fn more_key(id: MessageId) -> String {
    format!("more-{}", id.0)
}

/// O botão "mais" de uma mensagem, sob a hora: abre o menu, também pelo teclado.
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
        .hover_fill(t.tint_hover)
        .press_fill(t.tint_pressed)
        .child(icon(&icons::MORE, size::ICON).color(t.text_muted))
        .on_press(move |s: &mut State| {
            with_chat(s, |c| {
                c.stream.menu = if c.stream.menu == Some(id) {
                    None
                } else {
                    Some(id)
                }
            });
        })
}

/// O menu aberto abaixo do "mais", com "Apagar para sempre…" já em foco; Esc ou um clique fora
/// fecham, e o foco volta ao "mais".
/// Com um pedido desta mensagem no caminho, o item fica desabilitado: o diálogo não abre.
pub(crate) fn menu(chat: &Chat, t: &Theme, tr: &T, id: MessageId) -> El {
    let item = row()
        .key(format!("menu-purge-{}", id.0))
        .role("menuitem")
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::MD)
        .items_center();
    let item = if busy(chat, id) {
        item.disabled(true).child(
            text(tr.purge_menu())
                .font(type_::SMALL)
                .color(t.text_disabled),
        )
    } else {
        item.focusable(true)
            .press_on_return()
            .autofocus()
            .focus_ring(size::FOCUS_RING, 0.0, t.focus)
            .hover_fill(t.tint_hover)
            .press_fill(t.tint_pressed)
            .child(
                text(tr.purge_menu())
                    .font(type_::SMALL)
                    .color(t.danger_text),
            )
            .on_press(move |s: &mut State| open(s, id))
    };
    col()
        .key(format!("menu-{}", id.0))
        .role("menu")
        .anchored(more_key(id), Side::Bottom, Align::Start, space::S4)
        .modal_tx(true, |s: &mut State, _: &mut Tx| {
            with_chat(s, |c| c.stream.menu = None);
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
        c.stream.menu = None;
        c.stream.purge = Some(PurgeDialog {
            id,
            preview: None,
            error: None,
        });
    });
    act(s, id, Job::Preview(id));
}

/// "Tentar de novo" depois de a prévia não vir.
fn read_again(s: &mut State, id: MessageId) {
    with_chat(s, |c| {
        if let Some(d) = c.stream.purge.as_mut() {
            d.error = None;
        }
    });
    act(s, id, Job::Preview(id));
}

fn close(s: &mut State) {
    with_chat(s, |c| c.stream.purge = None);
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
    let busy = busy(chat, id);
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
        .padding(space::S24)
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
    match &d.error {
        // A prévia não veio: nada foi apagado, só falta contar.
        Some((Job::Preview(_), _)) => {
            panel = panel.child(
                row()
                    .key("purge-error-row")
                    .mt(space::S8)
                    .gap(space::S8)
                    .items_center()
                    .flex_wrap()
                    .child(
                        text(tr.preview_failed())
                            .key("purge-error-why")
                            .font(type_::SMALL)
                            .color(t.text_muted)
                            .min_w(0.0)
                            .wrap(),
                    )
                    .child(
                        button_sm(t, "purge-retry", tr.try_again())
                            .on_press(move |s: &mut State| read_again(s, id)),
                    ),
            );
        }
        Some((_, e)) => {
            let why = match e {
                JobError::Store(
                    e @ (ibid_core::ports::StoreError::NotFound
                    | ibid_core::ports::StoreError::Conflict),
                ) => store_why(tr, e).to_owned(),
                _ => tr.purge_no_answer().to_owned(),
            };
            panel = panel.child(
                row()
                    .key("purge-error-row")
                    .mt(space::S8)
                    .gap(space::S8)
                    .items_center()
                    .flex_wrap()
                    .child(tag(t, Tag::Danger, "purge-error", tr.not_purged().into()))
                    .child(
                        text(why)
                            .key("purge-error-why")
                            .font(type_::SMALL)
                            .color(t.text_muted)
                            .min_w(0.0)
                            .wrap(),
                    ),
            );
        }
        None => {}
    }
    panel = panel.child(
        row()
            .mt(space::S24)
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
        let task = [(ClaimKind::Task, "Migrar o banco".to_owned())];
        assert_eq!(
            pt.purge_body(1, 0, &task),
            "A mensagem e o item que veio dela saem do banco. A tarefa \"Migrar o banco\" volta a ficar aberta. Não dá para desfazer."
        );
        assert_eq!(
            T(Lang::En).purge_body(2, 1, &back),
            "The message, the attached image and the 2 items that came from it will be removed from the database. The previous decision, \"Banco: Postgres\", is back in effect. This cannot be undone."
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
        assert_eq!(
            el(&rt, &key("menu-purge", new)).radius,
            crate::theme::radius::MD
        );
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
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
        assert!(chat_of(&rt).stream.purge.is_none(), "Enter cancelou");
        std::thread::sleep(std::time::Duration::from_millis(100));
        rt.frame(0.016);
        assert!(rt.find(&key("msg", new)).is_some(), "nada foi apagado");

        click(&mut rt, &key("more", new));
        click(&mut rt, &key("menu-purge", new));
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        press(&mut rt, Key::Escape, Mods::default());
        assert!(chat_of(&rt).stream.purge.is_none(), "Esc cancela");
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
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        assert_eq!(text_of(&rt, "purge-confirm"), "Apagar para sempre");
        click(&mut rt, "purge-confirm");
        settle(&mut rt, "apagada", |rt| rt.find(&key("msg", new)).is_none());
        settle(&mut rt, "a antiga vale de novo", |rt| {
            chat_of(rt).stream.cards[0].lines[0].standing == Standing::Current
        });
        assert_eq!(chat_of(&rt).stream.cards[0].message.id, old);
        let c = chat_of(&rt);
        assert!(c.stream.purge.is_none() && c.stream.menu.is_none());
        assert!(
            c.stream.thumbs.is_empty(),
            "a miniatura dela saiu da memória"
        );
        assert!(rt.find(&key("superseded", old)).is_none());
    }

    #[test]
    fn purging_the_older_note_redraws_the_newer_card_without_the_deleted_text() {
        let (notes, old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        let replaces = |rt: &rune::Runtime<crate::state::State>| {
            let c = chat_of(rt)
                .stream
                .cards
                .iter()
                .find(|c| c.message.id == new)
                .unwrap();
            c.lines[0].replaces.len()
        };
        assert_eq!(replaces(&rt), 1);
        click(&mut rt, &key("more", old));
        click(&mut rt, &key("menu-purge", old));
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        click(&mut rt, "purge-confirm");
        settle(&mut rt, "apagada", |rt| rt.find(&key("msg", old)).is_none());
        settle(&mut rt, "a nova sem o texto apagado", |rt| {
            replaces(rt) == 0
        });
        assert!(rt.find(&format!("{}-0", key("rem", new))).is_none());
        assert_eq!(
            chat_of(&rt).stream.cards.len(),
            1,
            "nenhum cartão a mais no fim"
        );
    }

    #[test]
    fn delete_by_keyboard_alone_with_tab_kept_inside_the_dialog_and_focus_back_in_the_field() {
        let (notes, _old, new) = replaced(true);
        let (mut rt, _model) = with_model(&notes);
        tab_to(&mut rt, &key("more", new));
        press(&mut rt, Key::Enter, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        rt.frame(0.016);
        let focused = |rt: &rune::Runtime<crate::state::State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.focused)
                .and_then(|e| e.key)
        };
        let mut seen = Vec::new();
        for _ in 0..4 {
            press(&mut rt, Key::Tab, Mods::default());
            seen.push(focused(&rt).unwrap_or_default());
        }
        assert!(
            seen.iter()
                .all(|k| k == "purge-cancel" || k == "purge-confirm"),
            "o Tab fica no diálogo: {seen:?}"
        );
        if focused(&rt).as_deref() != Some("purge-confirm") {
            press(&mut rt, Key::Tab, Mods::default());
        }
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "apagada", |rt| rt.find(&key("msg", new)).is_none());
        rt.frame(0.016);
        assert!(
            el(&rt, "field").focused,
            "o foco volta ao campo de escrever"
        );
    }

    #[test]
    fn removed_drops_everything_kept_for_that_message_and_a_late_failure_leaves_nothing() {
        let (notes, _old, new) = replaced(true);
        let mut chat = notes.chat();
        chat.stream
            .took
            .insert(new, std::time::Duration::from_secs(4));
        chat.stream.expanded.insert(new);
        chat.stream.full_text.insert(new);
        chat.stream.all_items.insert(new);
        chat.stream.images_not_read.insert(new);
        chat.stream.card_errors.insert(
            new,
            (
                Job::Undo(new),
                JobError::Store(ibid_core::ports::StoreError::NotFound),
            ),
        );
        chat.stream.drafts.insert(
            new,
            crate::state::Answering {
                field: rune::TextEdit::new("rascunho"),
                open: true,
            },
        );
        chat.stream.menu = Some(new);
        chat.stream.acting.insert(9, (new, Job::Redo(new)));
        let mut rt = crate::testing::chat_rt(chat);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Removed(new)));
        rt.update(move |s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Failed(
                    Some(9),
                    JobError::Store(ibid_core::ports::StoreError::NotFound),
                ),
            )
        });
        rt.frame(0.016);
        let c = chat_of(&rt);
        assert!(!c.stream.took.contains_key(&new));
        assert!(!c.stream.expanded.contains(&new));
        assert!(!c.stream.full_text.contains(&new));
        assert!(!c.stream.all_items.contains(&new));
        assert!(!c.stream.images_not_read.contains(&new));
        assert!(
            !c.stream.card_errors.contains_key(&new),
            "nem o erro que chegou depois"
        );
        assert!(!c.stream.drafts.contains_key(&new));
        assert!(c.stream.menu.is_none() && c.stream.acting.is_empty());
        assert_eq!(
            c.composer.send_error, None,
            "o erro dela não vai para o campo de baixo"
        );
    }

    #[test]
    fn a_failed_preview_offers_try_again_and_the_menu_is_disabled_while_a_request_is_on_its_way() {
        let (notes, _old, new) = replaced(true);
        let (worker, inbox) = Worker::idle();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(notes.chat())
        });
        click(&mut rt, &key("more", new));
        click(&mut rt, &key("menu-purge", new));
        let (asked, _) = inbox
            .try_iter()
            .find(|(_, j)| *j == Job::Preview(new))
            .expect("pediu a prévia");
        rt.update(move |s, tx| {
            crate::events::apply(
                s,
                tx,
                Event::Failed(
                    Some(asked),
                    JobError::Store(ibid_core::ports::StoreError::Backend("disco cheio".into())),
                ),
            )
        });
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, "purge-error-why"),
            "Não foi possível contar o que sai junto."
        );
        assert!(
            rt.find("purge-error").is_none(),
            "nada de \"Não apagada\": nada foi tentado"
        );
        assert!(el(&rt, "purge-confirm").disabled);
        assert_eq!(
            el(&rt, "purge-retry").role,
            "button",
            "sem quadro: botão, não link"
        );
        // O guia (`.dialog`): 24 de margem dentro do painel e acima das ações.
        let panel = el(&rt, "purge-dialog").rect;
        let title = el(&rt, "purge-title").rect;
        assert_eq!(title[0] - panel[0], 24.0);
        assert_eq!(title[1] - panel[1], 24.0);
        let body = el(&rt, "purge-error-row").rect;
        let cancel = el(&rt, "purge-cancel").rect;
        assert_eq!(cancel[1] - (body[1] + body[3]), 24.0);
        click(&mut rt, "purge-retry");
        let previews = |inbox: &std::sync::mpsc::Receiver<(crate::worker::Seq, Job)>| {
            inbox
                .try_iter()
                .filter(|(_, j)| *j == Job::Preview(new))
                .count()
        };
        assert_eq!(previews(&inbox), 1, "pediu de novo");
        assert!(rt.find("purge-error-why").is_none());
        // Com a prévia ainda a caminho, fechar e reabrir o menu não abre outro diálogo.
        press(&mut rt, Key::Escape, Mods::default());
        click(&mut rt, &key("more", new));
        assert!(
            el(&rt, &key("menu-purge", new)).disabled,
            "pedido a caminho"
        );
        click(&mut rt, &key("menu-purge", new));
        assert!(chat_of(&rt).stream.purge.is_none());
        assert_eq!(previews(&inbox), 0);
    }

    #[test]
    fn a_failed_redo_is_tagged_not_redone() {
        let (notes, _old, new) = replaced(false);
        notes.undo(new);
        let mut chat = notes.chat();
        chat.stream.card_errors.insert(
            new,
            (
                Job::Redo(new),
                JobError::Undo(ibid_core::usecases::UndoError::Store(
                    ibid_core::ports::StoreError::Conflict,
                )),
            ),
        );
        let rt = crate::testing::chat_rt(chat);
        assert_eq!(text_of(&rt, &key("blocked", new)), "Não refeita");
        assert_eq!(
            text_of(&rt, &key("blocked-why", new)),
            "a nota mudou; tente de novo"
        );
    }

    #[test]
    fn a_redrawn_card_outside_the_loaded_page_does_not_join_the_end_of_the_stream() {
        let (notes, old, new) = replaced(false);
        let mut chat = notes.chat();
        let outside = chat.stream.cards.remove(0);
        assert_eq!(outside.message.id, old);
        let mut rt = crate::testing::chat_rt(chat);
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Changed(outside)));
        rt.frame(0.016);
        let ids: Vec<_> = chat_of(&rt)
            .stream
            .cards
            .iter()
            .map(|c| c.message.id)
            .collect();
        assert_eq!(ids, [new]);
    }

    #[test]
    fn the_more_button_sits_inside_the_message_and_never_over_its_text() {
        let (notes, old, new) = replaced(true);
        let rt = crate::testing::chat_rt(notes.chat());
        for id in [old, new] {
            let [mx, my, mw, mh] = el(&rt, &key("more", id)).rect;
            let [rx, ry, rw, rh] = el(&rt, &key("msg", id)).rect;
            let [tx, ..] = el(&rt, &key("text", id)).rect;
            assert!(mx >= rx && my >= ry && mx + mw <= rx + rw && my + mh <= ry + rh);
            assert!(mx + mw <= tx, "o texto começa depois do botão");
        }
    }

    #[test]
    fn a_double_press_deletes_once_and_a_failed_delete_keeps_the_message_and_says_why() {
        let (notes, _old, new) = replaced(true);
        let (worker, inbox) = Worker::idle();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(notes.chat())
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
                    JobError::Store(ibid_core::ports::StoreError::Backend("disco cheio".into())),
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
            chat_of(&rt).stream.purge.is_none(),
            "apagada por outro pedido: o diálogo fecha"
        );
    }
}
