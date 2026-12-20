//! The "more" menu of each message and the delete-forever dialog (board 07): the app's only
//! destructive action, done only by the dialog's destructive button.

use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use rune::{Align, El, Side, Tx, col, row, text};

use super::actions::{busy, store_why};
use super::message::{act, with_chat};
use super::parts::{Button, Kind, Size, error_row, icon_button, scrim, strong};
use crate::i18n::T;
use crate::icons;
use crate::state::{Chat, PurgeDialog, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::{Job, JobError};

fn more_key(id: MessageId) -> String {
    format!("more-{}", id.0)
}

/// A message's "more" button, under the time: opens the menu, by keyboard too.
pub(crate) fn more(t: &Theme, tr: &T, id: MessageId, when: &str) -> El {
    let name = tr.with_note(tr.more_actions(), when);
    icon_button(t, &more_key(id), &icons::MORE, &name).on_press(move |s: &mut State| {
        with_chat(s, |c| {
            c.stream.menu = if c.stream.menu == Some(id) {
                None
            } else {
                Some(id)
            }
        });
    })
}

/// What the "more" menu of a note offers: «Excluir a nota» while it has items in effect (the
/// note's undo, kept in «Excluídos»); otherwise, an excluded note or one with no items, «Apagar
/// definitivamente…».
fn deletes(card: &Card) -> bool {
    !card.undone && !card.lines.is_empty()
}

/// The menu open below the "more" button, with its one entry already focused; Esc or a click
/// outside close it, and focus returns to the "more". With a request of this message in the way,
/// the entry is disabled.
pub(crate) fn menu(chat: &Chat, card: &Card, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let delete = deletes(card);
    let (key, label, color) = if delete {
        (format!("menu-delete-{}", id.0), tr.delete_note(), t.text)
    } else {
        (
            format!("menu-purge-{}", id.0),
            tr.purge_menu(),
            t.danger_text,
        )
    };
    let item = row()
        .key(key)
        .role("menuitem")
        .h(size::ROW)
        .px(space::S8)
        .radius(radius::MD)
        .items_center();
    let item = if busy(chat, id) {
        item.disabled(true)
            .child(text(label).font(type_::SMALL).color(t.text_disabled))
    } else {
        item.focusable(true)
            .press_on_return()
            .autofocus()
            .focus_ring(size::FOCUS_RING, 0.0, t.focus)
            .hover_fill(t.tint_hover)
            .press_fill(t.tint_pressed)
            .child(text(label).font(type_::SMALL).color(color))
            .on_press(move |s: &mut State| {
                if delete {
                    with_chat(s, |c| c.stream.menu = None);
                    act(s, id, Job::Undo(id));
                } else {
                    open(s, id);
                }
            })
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

/// "Apagar para sempre…": closes the menu, opens the dialog and asks the worker for the preview.
pub(crate) fn open(s: &mut State, id: MessageId) {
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

/// "Tentar de novo" after the preview did not arrive.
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

/// The dialog over the whole window: the scrim and the 384 panel in the middle. Opens with focus on
/// "Cancelar" (Enter never deletes); Esc cancels; only the destructive button deletes.
pub(crate) fn layers(chat: &Chat, d: &PurgeDialog, t: &Theme, tr: &T) -> El {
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
    // `.btn.danger`: neutral border, red text; disabled until the preview arrives and while
    // deleting (a second press does not delete again).
    let confirm = Button::new("purge-confirm", tr.purge_confirm())
        .kind(Kind::Danger)
        .size(Size::Md)
        .disabled(d.preview.is_none() || busy)
        .on_press(move |s: &mut State| {
            act(s, id, Job::Purge(id));
        })
        .el(t);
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
        // The preview did not come: nothing was deleted, only the count is missing.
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
                        Button::new("purge-retry", tr.try_again())
                            .on_press(move |s: &mut State| read_again(s, id))
                            .el(t),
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
                error_row(
                    t,
                    "purge-error",
                    tr.not_purged(),
                    text(why)
                        .key("purge-error-why")
                        .font(type_::SMALL)
                        .color(t.text_muted)
                        .wrap(),
                    None,
                )
                .key("purge-error-row")
                .mt(space::S8),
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
                Button::new("purge-cancel", tr.cancel())
                    .size(Size::Md)
                    .on_press(close)
                    .el(t)
                    .autofocus(),
            )
            .child(confirm),
    );
    scrim(t, "purge-scrim", None, panel)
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

    const SENTENCE: &str = "A mensagem, a imagem anexada e os 2 itens que vieram dela saem do banco. A decisão anterior, «Banco: Postgres», volta a ficar ativa. Não dá para desfazer.";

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
            "A mensagem e os 2 itens que vieram dela saem do banco. Voltam a ficar ativos: «Banco: Postgres» e «Migrar o banco». Não dá para desfazer."
        );
        let task = [(ClaimKind::Task, "Migrar o banco".to_owned())];
        assert_eq!(
            pt.purge_body(1, 0, &task),
            "A mensagem e o item que veio dela saem do banco. A tarefa «Migrar o banco» volta a ficar aberta. Não dá para desfazer."
        );
        assert_eq!(
            T(Lang::En).purge_body(2, 1, &back),
            "The message, the attached image and the 2 items that came from it will be removed from the database. The previous decision, “Banco: Postgres”, is active again. This cannot be undone."
        );
    }

    #[test]
    fn the_dialog_opens_from_the_more_menu_by_keyboard_and_enter_on_open_cancels() {
        let (notes, _old, new) = replaced(true);
        // Only an excluded note (or one with no items) offers the permanent delete.
        notes.undo(new);
        let (mut rt, _model) = with_model(&notes);
        tab_to(&mut rt, &key("more", new));
        press(&mut rt, Key::Enter, Mods::default());
        assert!(
            el(&rt, &key("menu-purge", new)).focused,
            "the menu opens on the item"
        );
        assert_eq!(
            text_of(&rt, &key("menu-purge", new)),
            "Apagar definitivamente…"
        );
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
            "Apagar esta nota definitivamente?"
        );
        assert!(
            text_of(&rt, "purge-body").starts_with(
                "A mensagem, a imagem anexada e os 2 itens que vieram dela saem do banco."
            ),
            "{}",
            text_of(&rt, "purge-body")
        );
        assert!(
            el(&rt, "purge-cancel").focused,
            "opens with focus on Cancelar"
        );
        press(&mut rt, Key::Enter, Mods::default());
        assert!(chat_of(&rt).stream.purge.is_none(), "Enter cancelled");
        std::thread::sleep(std::time::Duration::from_millis(100));
        rt.frame(0.016);
        assert!(rt.find(&key("msg", new)).is_some(), "nothing was deleted");

        rt.update(move |s, _| super::open(s, new));
        rt.frame(0.016);
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        press(&mut rt, Key::Escape, Mods::default());
        assert!(chat_of(&rt).stream.purge.is_none(), "Esc cancels");
        assert!(rt.find(&key("msg", new)).is_some());
    }

    #[test]
    fn a_live_note_offers_delete_and_an_excluded_one_the_permanent_delete() {
        let (notes, _old, new) = replaced(false);
        let (worker, inbox) = Worker::idle();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(notes.chat())
        });
        click(&mut rt, &key("more", new));
        assert_eq!(text_of(&rt, &key("menu-delete", new)), "Excluir a nota");
        assert!(rt.find(&key("menu-purge", new)).is_none());
        click(&mut rt, &key("menu-delete", new));
        assert!(chat_of(&rt).stream.menu.is_none(), "the menu closes");
        assert!(inbox.try_iter().any(|(_, j)| j == Job::Undo(new)));
        notes.undo(new);
        let mut rt = crate::testing::chat_rt(notes.chat());
        click(&mut rt, &key("more", new));
        assert_eq!(
            text_of(&rt, &key("menu-purge", new)),
            "Apagar definitivamente…"
        );
        assert!(rt.find(&key("menu-delete", new)).is_none());
    }

    #[test]
    fn the_destructive_button_removes_the_message_and_the_old_decision_holds_again() {
        let (notes, old, new) = replaced(true);
        let (mut rt, _model) = with_model(&notes);
        rt.update(move |s, _| super::open(s, new));
        rt.frame(0.016);
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        assert_eq!(text_of(&rt, "purge-confirm"), "Apagar definitivamente");
        click(&mut rt, "purge-confirm");
        settle(&mut rt, "apagada", |rt| rt.find(&key("msg", new)).is_none());
        settle(&mut rt, "a antiga vale de novo", |rt| {
            chat_of(rt).stream.cards[0].lines[0].standing == Standing::Current
        });
        assert_eq!(chat_of(&rt).stream.cards[0].message.id, old);
        let c = chat_of(&rt);
        assert!(c.stream.purge.is_none() && c.stream.menu.is_none());
        assert!(c.stream.thumbs.is_empty(), "its thumbnail left memory");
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
        rt.update(move |s, _| super::open(s, old));
        rt.frame(0.016);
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
            "no extra card at the end"
        );
    }

    #[test]
    fn delete_by_keyboard_alone_with_tab_kept_inside_the_dialog_and_focus_back_in_the_field() {
        let (notes, _old, new) = replaced(true);
        notes.undo(new);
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
            "Tab stays in the dialog: {seen:?}"
        );
        if focused(&rt).as_deref() != Some("purge-confirm") {
            press(&mut rt, Key::Tab, Mods::default());
        }
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "apagada", |rt| rt.find(&key("msg", new)).is_none());
        rt.frame(0.016);
        assert!(
            el(&rt, "field").focused,
            "focus goes back to the compose field"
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
            "not even the error that arrived later"
        );
        assert!(!c.stream.drafts.contains_key(&new));
        assert!(c.stream.menu.is_none() && c.stream.acting.is_empty());
        assert_eq!(
            c.composer.send_error, None,
            "its error does not go to the field below"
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
        rt.update(move |s, _| super::open(s, new));
        rt.frame(0.016);
        let (asked, _) = inbox
            .try_iter()
            .find(|(_, j)| *j == Job::Preview(new))
            .expect("asked for the preview");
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
            "no \"Não apagada\": nothing was tried"
        );
        assert!(el(&rt, "purge-confirm").disabled);
        assert_eq!(
            el(&rt, "purge-retry").role,
            "button",
            "no frame: button, not link"
        );
        // The guide (`.dialog`): 24 margin inside the panel and above the actions.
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
        assert_eq!(previews(&inbox), 1, "asked again");
        assert!(rt.find("purge-error-why").is_none());
        // With the preview still on its way, closing and reopening the menu does not open
        // another dialog.
        press(&mut rt, Key::Escape, Mods::default());
        click(&mut rt, &key("more", new));
        assert!(
            el(&rt, &key("menu-delete", new)).disabled,
            "request on its way"
        );
        click(&mut rt, &key("menu-delete", new));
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
        assert_eq!(text_of(&rt, &key("blocked", new)), "Não restaurada");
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
            assert!(mx + mw <= tx, "the text starts after the button");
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
        rt.update(move |s, _| super::open(s, new));
        rt.frame(0.016);
        let jobs: Vec<_> = inbox.try_iter().collect();
        let (asked, _) = jobs
            .iter()
            .find(|(_, j)| *j == Job::Preview(new))
            .expect("asked for the preview");
        let asked = *asked;
        assert!(el(&rt, "purge-confirm").disabled, "waits for the preview");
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
        assert_eq!(purges.len(), 1, "deletes once");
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
        assert!(rt.find(&key("msg", new)).is_some(), "the message stays");
        assert_eq!(text_of(&rt, "purge-error"), "Não apagada");
        assert!(text_of(&rt, "purge-error-why").contains("A mensagem continua"));
        assert!(!el(&rt, "purge-confirm").disabled, "it can be tried again");
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Removed(new)));
        rt.frame(0.016);
        assert!(
            chat_of(&rt).stream.purge.is_none(),
            "deleted by another request: the dialog closes"
        );
    }
}
