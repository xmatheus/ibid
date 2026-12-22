//! The question card (boards 01, 07 and 08): the model's question, one option per button,
//! "Escrever resposta" (a field in place of the options) and "Descartar"; after answering, the
//! answer quoted above the organizing state.

use ibid_core::card::Card;
use ibid_core::ids::{MessageId, QuestionId};
use ibid_core::model::Question;
use rune::{El, Key, KeyEvent, Span, TextEdit, Tx, auto_grow, col, rich, row, text, text_input};

use super::actions::{busy, card_error, store_why};
use super::message::{act, with_chat};
use super::parts::{Button, FieldLook, Tag, error_row, field_box, key_hints, link, tag};
use crate::i18n::T;
use crate::state::{Answering, Chat, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::{Job, JobError};

/// The answer field grows up to 4 lines and then scrolls (board 08).
const ANSWER_LINES: usize = 4;

/// `.ask`: the box with the "Pergunta" label and the question text.
fn boxed(t: &Theme, tr: &T, id: MessageId, q: &Question) -> El {
    let k = |part: &str| format!("{part}-{}", id.0);
    col()
        .key(k("ask"))
        .mt(space::S8)
        .border(size::STROKE, t.border_hover)
        .radius(radius::LG)
        .padding(space::S16)
        .child(row().mb(space::S4).child(tag(
            t,
            Tag::Neutral,
            &k("ask-tag"),
            tr.question_tag().into(),
        )))
        .child(
            text(q.text.clone())
                .key(k("question"))
                .font(type_::SMALL)
                .color(t.text)
                .wrap()
                .mb(space::S8),
        )
}

/// The open question: the options, "Escrever resposta" and "Descartar"; or, open, the answer
/// field with "Responder" and the key hint. Below, the error of the last request, if any.
pub(crate) fn question(chat: &Chat, q: &Question, err: Option<El>, t: &Theme, tr: &T) -> El {
    let id = q.message;
    let k = |part: &str| format!("{part}-{}", id.0);
    let mut b = boxed(t, tr, id, q);
    let qid = q.id;
    match chat.stream.drafts.get(&id).filter(|a| a.open) {
        Some(a) => {
            b = b
                .child(reply(chat, id, a, qid, t, tr))
                .child(hint(t, tr, id));
        }
        None => {
            let options = q.options.iter().enumerate().map(|(i, o)| {
                let answer = o.clone();
                Button::new(&format!("{}-{i}", k("option")), o)
                    .on_press(move |s: &mut State| {
                        act(s, id, Job::Answer(qid, answer.clone()));
                    })
                    .el(t)
            });
            b = b.child(
                row()
                    .key(k("options"))
                    .flex_wrap()
                    .items_center()
                    .gap(space::S8)
                    .children(options)
                    .child(
                        link(t, &k("answer-text"), tr.answer_in_text().into(), false)
                            .ml(space::S8)
                            .on_press(move |s: &mut State, tx: &mut Tx| open(s, tx, id)),
                    )
                    .child(
                        link(t, &k("dismiss"), tr.dismiss().into(), false)
                            .ml(space::S8)
                            .on_press(move |s: &mut State| {
                                act(s, id, Job::Dismiss(qid));
                            }),
                    ),
            );
        }
    }
    b.children(err.map(|e| e.key(k("ask-error")).mt(space::S8)))
}

/// The open question on a project page, where its card may not be loaded: the same box, with why
/// the last request did not work.
pub(crate) fn on_page(chat: &Chat, q: &Question, t: &Theme, tr: &T) -> El {
    let err = chat.stream.card_errors.get(&q.message).map(|(job, e)| {
        let what = if matches!(job, Job::Answer(..)) {
            tr.answer_not_saved()
        } else {
            tr.not_done()
        };
        let why = match e {
            JobError::Store(e) => store_why(tr, e),
            _ => tr.internal_error(),
        };
        let why = text(why.to_owned())
            .font(type_::SMALL)
            .color(t.text_muted)
            .wrap();
        error_row(t, "ask-error-tag", what, why, None)
    });
    question(chat, q, err, t, tr)
}

/// Where the focus goes when the box of `q` opens: its first option, or «Escrever resposta».
pub(crate) fn first_control(chat: &Chat, q: &Question) -> String {
    let id = q.message;
    if chat.stream.drafts.get(&id).is_some_and(|a| a.open) {
        format!("answer-field-{}", id.0)
    } else if q.options.is_empty() {
        format!("answer-text-{}", id.0)
    } else {
        format!("option-{}-0", id.0)
    }
}

/// Answered: the question, the quoted answer and, below, `status`, the organizing state
/// (board 08). Without an answer, only `status`.
pub(crate) fn answered(chat: &Chat, card: &Card, status: El, t: &Theme, tr: &T) -> El {
    let Some((q, said)) = card.answered.last() else {
        return status;
    };
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    // `.ask .said`: a single block that wraps where needed; the answer (`b`) in the text color.
    let label = tr.you_answered_label();
    let line = format!("{label} {}", tr.said(said));
    let answer = Span::new(label.len() + 1, line.len()).color(t.text);
    let mut b = boxed(t, tr, id, q)
        .child(
            rich(line, vec![answer])
                .key(k("said"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .w_full()
                .min_w(0.0)
                .wrap_anywhere(),
        )
        .child(status);
    // The error of a request of this card (retry, for example) stays inside the box.
    if let Some(e) = chat.stream.card_errors.get(&id) {
        b = b.child(
            card_error(chat, card, e, t, tr)
                .row(t)
                .key(k("ask-error"))
                .mt(space::S8),
        );
    }
    b
}

/// `.ask .reply`: the one-line field that grows up to 4 and "Responder ↵" with a border.
fn reply(chat: &Chat, id: MessageId, a: &Answering, qid: QuestionId, t: &Theme, tr: &T) -> El {
    let k = |part: &str| format!("{part}-{}", id.0);
    let field = super::parts::tab_stop(text_input(&a.field, type_::BODY))
        .key(k("answer-field"))
        .label(tr.answer_placeholder())
        .placeholder(tr.answer_placeholder(), t.text_placeholder)
        .color(t.text)
        .w_full()
        .on_edit_opt(move |s: &mut State| {
            s.screen
                .live()
                .then(|| s.chat.stream.drafts.get_mut(&id).map(|a| &mut a.field))
                .flatten()
        })
        .on_input_change(|s: &mut State, _: &mut Tx| {
            with_chat(s, |_| ());
        })
        .on_input_key(move |s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key != Key::Escape || ev.mods.shift || ev.mods.ctrl || ev.mods.alt {
                return false;
            }
            with_chat(s, |c| {
                if let Some(a) = c.stream.drafts.get_mut(&id) {
                    a.open = false;
                }
            });
            tx.focus_when_shown(format!("answer-text-{}", id.0), true);
            true
        })
        .on_submit(move |s: &mut State, _: &mut Tx| send(s, id, qid));
    let field_box = field_box(
        t,
        &k("answer-box"),
        FieldLook {
            focused: a.field.focused,
            ..FieldLook::default()
        },
        auto_grow(field, 1, ANSWER_LINES),
    );
    let send_button = Button::new(&k("answer-send"), tr.answer_send())
        .cap(tr.enter())
        .disabled(a.field.text.trim().is_empty() || busy(chat, id))
        .on_press(move |s: &mut State| send(s, id, qid))
        .el(t)
        .mb(space::S4);
    row()
        .items_end()
        .gap(space::S8)
        .child(field_box)
        .child(send_button)
}

/// `.ask .hint`: the new-line and back-to-options keys.
fn hint(t: &Theme, tr: &T, id: MessageId) -> El {
    key_hints(
        t,
        &format!("answer-hint-{}", id.0),
        &[
            (tr.shift_enter(), tr.hint_newline()),
            (tr.esc(), tr.hint_back_to_options()),
        ],
    )
    .mt(space::S8)
}

/// "Escrever resposta": the field opens in place of the options, with what had already been
/// written.
fn open(s: &mut State, tx: &mut Tx, id: MessageId) {
    with_chat(s, |c| {
        c.stream
            .drafts
            .entry(id)
            .or_insert_with(|| Answering {
                field: TextEdit::new(""),
                open: false,
            })
            .open = true;
    });
    tx.focus_when_shown(format!("answer-field-{}", id.0), false);
}

/// Enter or "Responder": the answer goes to the worker; the field stays until it is saved.
fn send(s: &mut State, id: MessageId, qid: QuestionId) {
    let answer = s
        .screen
        .live()
        .then(|| s.chat.stream.drafts.get(&id))
        .flatten()
        .map(|a| a.field.text.trim().to_owned());
    if let Some(answer) = answer.filter(|a| !a.is_empty()) {
        act(s, id, Job::Answer(qid, answer));
    }
}

#[cfg(test)]
mod tests {
    use ibid_core::model::{MessageState, StructureFailure};
    use rune::{Key, Mods};

    use crate::sample::{Item, asking, item, reply};
    use crate::testing::{
        CTRL, Reply, chat_of, click, el, key, press, settle, tab_to, text_of, typ, with_model,
    };
    use crate::worker::{Event, Job, JobError, Worker};

    fn state_of(
        rt: &rune::Runtime<crate::state::State>,
        id: ibid_core::ids::MessageId,
    ) -> MessageState {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .find(|c| c.message.id == id)
            .unwrap()
            .state
    }

    fn decision_in_api() -> Reply {
        Reply::Ok(reply(
            &[Item {
                pending: true,
                ..item("decision", "Autenticação via OAuth device flow", &["api"])
            }],
            &[],
            None,
        ))
    }

    #[test]
    fn under_a_banner_the_open_question_stays_answerable_and_never_queued() {
        let (notes, id) = asking();
        let mut chat = notes.chat();
        chat.shell.health = crate::health::ProviderHealth::Offline {
            since: chrono::DateTime::parse_from_rfc3339("2026-12-18T17:20:00Z")
                .unwrap()
                .to_utc(),
        };
        let rt = crate::testing::chat_rt(chat);
        assert!(rt.find("banner").is_some());
        assert!(text_of(&rt, &key("question", id)).ends_with("Em notas ela continua?"));
        assert!(!el(&rt, &format!("{}-0", key("option", id))).disabled);
        assert!(rt.find(&key("queued", id)).is_none());
    }

    #[test]
    fn the_question_card_shows_the_question_each_option_the_text_link_and_dismiss() {
        let (notes, id) = asking();
        let rt = crate::testing::chat_rt(notes.chat());
        assert!(text_of(&rt, &key("question", id)).ends_with("Em notas ela continua?"));
        assert_eq!(
            text_of(&rt, &format!("{}-0", key("option", id))),
            "Muda só em api"
        );
        assert_eq!(
            text_of(&rt, &format!("{}-1", key("option", id))),
            "Muda nos dois"
        );
        assert_eq!(text_of(&rt, &key("answer-text", id)), "Escrever resposta");
        assert_eq!(text_of(&rt, &key("dismiss", id)), "Descartar");
        assert!(!el(&rt, &format!("{}-0", key("option", id))).disabled);
    }

    #[test]
    fn picking_an_option_calls_the_model_again_and_the_card_becomes_the_you_answered_line() {
        let (notes, id) = asking();
        let (mut rt, model) = with_model(&notes);
        click(&mut rt, &format!("{}-0", key("option", id)));
        settle(&mut rt, "a resposta salva", |rt| {
            state_of(rt, id) == MessageState::Waiting
        });
        assert!(text_of(&rt, &key("said", id)).contains("«Muda só em api»"));
        model.send(decision_in_api()).unwrap();
        settle(&mut rt, "organizada", |rt| {
            state_of(rt, id) == MessageState::Structured
        });
        assert_eq!(
            text_of(&rt, &key("summary", id)),
            "Salva como decisão em api · você respondeu «Muda só em api»"
        );
        assert!(rt.find(&key("ask", id)).is_none());
    }

    #[test]
    fn the_text_answer_opens_by_keyboard_takes_two_lines_escape_goes_back_and_enter_answers() {
        let (notes, id) = asking();
        let (mut rt, model) = with_model(&notes);
        tab_to(&mut rt, &key("answer-text", id));
        press(&mut rt, Key::Enter, Mods::default());
        let field = key("answer-field", id);
        assert!(el(&rt, &field).focused, "the field opens focused");
        assert!(
            rt.find(&format!("{}-0", key("option", id))).is_none(),
            "in place of the options"
        );
        assert!(
            text_of(&rt, &format!("{}-1", key("answer-hint", id))).contains("voltar às opções")
        );
        assert!(
            el(&rt, &key("answer-send", id)).disabled,
            "empty, Responder waits"
        );
        typ(&mut rt, "só até o Rafael terminar");
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find(&field).is_none(), "Esc goes back to the options");
        assert!(
            el(&rt, &key("answer-text", id)).focused,
            "focus goes back to the link"
        );
        press(&mut rt, Key::Enter, Mods::default());
        assert!(el(&rt, &field).focused);
        press(&mut rt, Key::End, Mods::default());
        press(
            &mut rt,
            Key::Enter,
            Mods {
                shift: true,
                ..Mods::NONE
            },
        );
        typ(&mut rt, "depois muda nos dois");
        let typed = "só até o Rafael terminar\ndepois muda nos dois";
        assert_eq!(
            chat_of(&rt).stream.drafts[&id].field.text,
            typed,
            "the draft stayed"
        );
        let one_line = el(&rt, &field).rect[3];
        assert!(one_line > 32.0, "two lines: {one_line}");
        // Ctrl Z inside the answer belongs to the answer, not to the card.
        press(&mut rt, Key::Command('z'), CTRL);
        assert_ne!(chat_of(&rt).stream.drafts[&id].field.text, typed);
        press(
            &mut rt,
            Key::Command('z'),
            Mods {
                shift: true,
                ..CTRL
            },
        );
        assert_eq!(chat_of(&rt).stream.drafts[&id].field.text, typed);
        assert!(!chat_of(&rt).stream.cards.iter().any(|c| c.undone));
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "a resposta salva", |rt| {
            state_of(rt, id) == MessageState::Waiting
        });
        assert!(
            chat_of(&rt).stream.drafts.is_empty(),
            "saved, the draft goes away"
        );
        assert!(text_of(&rt, &key("said", id)).contains(typed));
        model.send(decision_in_api()).unwrap();
        settle(&mut rt, "organizada", |rt| {
            state_of(rt, id) == MessageState::Structured
        });
        assert!(
            text_of(&rt, &key("summary", id))
                .ends_with("você respondeu «só até o Rafael terminar…»"),
            "{}",
            text_of(&rt, &key("summary", id))
        );
    }

    #[test]
    fn an_answer_whose_organizing_fails_is_kept_and_offers_try_again() {
        let (notes, id) = asking();
        let (mut rt, model) = with_model(&notes);
        click(&mut rt, &format!("{}-1", key("option", id)));
        settle(&mut rt, "a resposta salva", |rt| {
            state_of(rt, id) == MessageState::Waiting
        });
        // Took too long (offline, it would be "Na fila" with the strip: see `banner`).
        model
            .send(Reply::Err(ibid_core::ports::StructurerError::Timeout))
            .unwrap();
        settle(&mut rt, "não organizada", |rt| {
            matches!(state_of(rt, id), MessageState::Unstructured(_))
        });
        assert_eq!(
            state_of(&rt, id),
            MessageState::Unstructured(StructureFailure::Timeout)
        );
        assert!(text_of(&rt, &key("said", id)).contains("«Muda nos dois»"));
        assert_eq!(text_of(&rt, &key("failed", id)), "Não organizada");
        assert!(rt.find(&key("retry", id)).is_some());
    }

    #[test]
    fn dismiss_closes_the_question_and_keeps_the_note() {
        let (notes, id) = asking();
        let (mut rt, _model) = with_model(&notes);
        click(&mut rt, &key("dismiss", id));
        settle(&mut rt, "descartada", |rt| {
            state_of(rt, id) == MessageState::Structured
        });
        assert!(rt.find(&key("ask", id)).is_none());
        assert!(rt.find(&key("msg", id)).is_some());
    }

    #[test]
    fn a_dismissed_question_reads_as_dismissed_never_as_undone() {
        let (notes, id) = asking();
        let (mut rt, _model) = with_model(&notes);
        click(&mut rt, &key("dismiss", id));
        settle(&mut rt, "descartada", |rt| {
            state_of(rt, id) == MessageState::Structured
        });
        assert_eq!(
            text_of(&rt, &key("summary", id)),
            "Salva sem itens · pergunta descartada"
        );
        assert!(rt.find(&key("redo", id)).is_none(), "nothing to redo");
        assert!(rt.find(&key("undone-at", id)).is_none());
        let c = chat_of(&rt)
            .stream
            .cards
            .iter()
            .find(|c| c.message.id == id)
            .unwrap();
        assert!(!c.undone && c.dismissed);
    }

    #[test]
    fn a_long_quoted_answer_wraps_inside_the_card() {
        use ibid_core::ports::Store;
        for len in [107, 287] {
            let (notes, id) = asking();
            let q = pollster::block_on(notes.store().questions_of_message(id)).unwrap()[0]
                .question
                .id;
            let answer: String = "só até o Rafael terminar a migração do importador "
                .chars()
                .cycle()
                .take(len)
                .collect();
            pollster::block_on(ibid_core::usecases::answer(
                notes.store(),
                notes.clock(),
                q,
                &answer,
            ))
            .unwrap();
            let rt = crate::testing::chat_rt(notes.chat());
            let [bx, _, bw, _] = el(&rt, &key("ask", id)).rect;
            let [sx, _, sw, sh] = el(&rt, &key("said", id)).rect;
            assert!(sx + sw <= bx + bw, "{len}: the answer leaves the card");
            assert!(sh > 24.0, "{len}: wraps onto more than one line");
        }
    }

    #[test]
    fn each_question_keeps_its_own_draft_and_a_dialog_does_not_drop_it() {
        let (notes, a) = asking();
        notes.at("2026-12-18T17:10:00Z");
        let b = notes.note(
            "no #api a sessão expira em 1 h",
            Some(Ok(reply(
                &[Item {
                    pending: true,
                    ..item("decision", "Sessão expira em 1 h", &["api"])
                }],
                &[],
                Some(("Vale para notas também?", &["Sim", "Não"])),
            ))),
        );
        let (mut rt, _model) = with_model(&notes);
        click(&mut rt, &key("answer-text", a));
        typ(&mut rt, "só em api");
        click(&mut rt, &key("answer-text", b));
        typ(&mut rt, "também em notas");
        let drafts = |rt: &rune::Runtime<crate::state::State>| {
            let d = &chat_of(rt).stream.drafts;
            (d[&a].field.text.clone(), d[&b].field.text.clone())
        };
        assert_eq!(drafts(&rt), ("só em api".into(), "também em notas".into()));
        rt.update(move |s, _| crate::view::dialog::open(s, a));
        settle(&mut rt, "a prévia", |rt| {
            chat_of(rt)
                .stream
                .purge
                .as_ref()
                .is_some_and(|d| d.preview.is_some())
        });
        std::thread::sleep(std::time::Duration::from_millis(50));
        rt.frame(0.016);
        press(&mut rt, Key::Escape, Mods::default());
        assert!(chat_of(&rt).stream.purge.is_none());
        assert_eq!(
            drafts(&rt),
            ("só em api".into(), "também em notas".into()),
            "nothing was lost"
        );
    }

    #[test]
    fn an_option_whose_answer_is_not_stored_says_why_without_the_field_and_offers_try_again() {
        use ibid_core::ports::StoreError;
        let (notes, id) = asking();
        let (worker, inbox) = Worker::idle();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(notes.chat())
        });
        let fail = |rt: &mut rune::Runtime<crate::state::State>, e: StoreError| {
            let (seq, job) = inbox
                .try_iter()
                .find(|(_, j)| *j != Job::ReadHost)
                .expect("the request");
            assert!(matches!(job, Job::Answer(..)));
            rt.update(move |s, tx| {
                crate::events::apply(s, tx, Event::Failed(Some(seq), JobError::Store(e)))
            });
            rt.frame(0.016);
        };
        click(&mut rt, &format!("{}-0", key("option", id)));
        fail(&mut rt, StoreError::Backend("disco cheio".into()));
        assert_eq!(text_of(&rt, &key("card-error", id)), "Resposta não salva");
        assert_eq!(
            text_of(&rt, &key("card-error-why", id)),
            "o banco de notas não respondeu"
        );
        assert!(chat_of(&rt).stream.drafts.is_empty(), "no field open");
        assert_eq!(el(&rt, &key("card-retry", id)).role, "button");
        click(&mut rt, &key("card-retry", id));
        fail(&mut rt, StoreError::NotFound);
        assert_eq!(
            text_of(&rt, &key("card-error-why", id)),
            "a nota não existe mais"
        );
        assert!(
            rt.find(&key("card-retry", id)).is_none(),
            "trying again would not help"
        );
        click(&mut rt, &format!("{}-1", key("option", id)));
        fail(&mut rt, StoreError::Conflict);
        assert_eq!(
            text_of(&rt, &key("card-error-why", id)),
            "a nota mudou; tente de novo"
        );
    }

    #[test]
    fn an_answer_that_is_not_stored_stays_in_the_field_with_the_reason() {
        let (notes, id) = asking();
        let (worker, inbox) = Worker::idle();
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            ..crate::testing::chat_state(notes.chat())
        });
        click(&mut rt, &key("answer-text", id));
        typ(&mut rt, "muda só em api, por enquanto");
        press(&mut rt, Key::Enter, Mods::default());
        let (seq, job) = inbox
            .try_iter()
            .find(|(_, j)| *j != Job::ReadHost)
            .expect("the request");
        assert!(matches!(job, Job::Answer(_, ref t) if t == "muda só em api, por enquanto"));
        press(&mut rt, Key::Enter, Mods::default());
        assert!(inbox.try_recv().is_err(), "one request at a time");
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
        assert_eq!(
            chat_of(&rt).stream.drafts[&id].field.text,
            "muda só em api, por enquanto"
        );
        assert_eq!(text_of(&rt, &key("card-error", id)), "Resposta não salva");
        assert!(text_of(&rt, &key("card-error-why", id)).contains("A resposta continua no campo"));
        assert_eq!(
            chat_of(&rt).composer.send_error,
            None,
            "the error belongs to the card, not the field below"
        );
        press(&mut rt, Key::Enter, Mods::default());
        assert!(
            matches!(inbox.try_recv(), Ok((_, Job::Answer(..)))),
            "Enter tries again"
        );
    }

    #[test]
    fn a_card_awaiting_an_answer_offers_no_undo_and_ctrl_z_leaves_it() {
        let (notes, id) = asking();
        let (mut rt, _model) = with_model(&notes);
        assert!(rt.find(&key("undo", id)).is_none(), "no Desfazer");
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !chat_of(&rt).stream.acting.values().any(|(m, _)| *m == id),
            "Ctrl Z does not undo the note that waits for the answer"
        );
    }

    #[test]
    fn dismissing_with_a_closed_draft_drops_it_and_ctrl_z_undoes_cards_again() {
        let (notes, id) = asking();
        let (mut rt, _model) = with_model(&notes);
        click(&mut rt, &key("answer-text", id));
        typ(&mut rt, "só em api");
        press(&mut rt, Key::Escape, Mods::default());
        click(&mut rt, &key("dismiss", id));
        settle(&mut rt, "descartada", |rt| {
            state_of(rt, id) == MessageState::Structured && chat_of(rt).stream.acting.is_empty()
        });
        assert_eq!(
            chat_of(&rt).stream.drafts.len(),
            0,
            "the draft left with the question"
        );
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !chat_of(&rt).stream.acting.is_empty(),
            "Ctrl Z undoes a card again"
        );
    }

    #[test]
    fn a_card_that_comes_back_without_its_question_takes_its_draft_away() {
        use ibid_core::ports::Store;
        let (notes, id) = asking();
        let q = pollster::block_on(notes.store().questions_of_message(id)).unwrap()[0]
            .question
            .id;
        let with_draft = || {
            let mut chat = notes.chat();
            chat.stream.drafts.insert(
                id,
                crate::state::Answering {
                    field: rune::TextEdit::new("só em api"),
                    open: false,
                },
            );
            crate::testing::chat_rt(chat)
        };
        let mut changed = with_draft();
        let mut loaded = with_draft();
        notes.clock().advance(60);
        pollster::block_on(ibid_core::usecases::dismiss(
            notes.store(),
            notes.clock(),
            q,
        ))
        .unwrap();
        let card = pollster::block_on(ibid_core::usecases::card_of(notes.store(), id))
            .unwrap()
            .unwrap();
        let fresh = Box::new(notes.chat());
        for (rt, ev) in [
            (&mut changed, Event::Changed(card)),
            (&mut loaded, Event::Loaded(fresh)),
        ] {
            rt.update(move |s, tx| crate::events::apply(s, tx, ev));
            rt.frame(0.016);
            assert!(chat_of(rt).stream.drafts.is_empty());
        }
    }

    #[test]
    fn the_quoted_answer_is_drawn_stronger_and_a_long_word_stays_in_the_card() {
        use ibid_core::ports::Store;
        let (notes, id) = asking();
        let q = pollster::block_on(notes.store().questions_of_message(id)).unwrap()[0]
            .question
            .id;
        let answer: String = "migraçãodoimportador".chars().cycle().take(300).collect();
        pollster::block_on(ibid_core::usecases::answer(
            notes.store(),
            notes.clock(),
            q,
            &answer,
        ))
        .unwrap();
        let rt = crate::testing::chat_rt(notes.chat());
        let [bx, _, bw, _] = el(&rt, &key("ask", id)).rect;
        let [sx, sy, sw, sh] = el(&rt, &key("said", id)).rect;
        assert!(
            sx + sw <= bx + bw,
            "the answer without spaces stays in the card"
        );
        assert!(sh > 24.0, "wraps onto more than one line");
        let t = crate::theme::theme(false);
        let rgba = |c: rune::Color| {
            let h = c.hex();
            let ch = |i: usize| {
                f32::from(u8::from_str_radix(&h[1 + 2 * i..3 + 2 * i], 16).unwrap()) / 255.0
            };
            [ch(0), ch(1), ch(2)]
        };
        let near = |a: [f32; 4], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 0.02);
        let glyphs: Vec<_> = rt
            .instances()
            .iter()
            .filter(|i| {
                let [x, y, w, h] = i.rect;
                x >= sx - 1.0 && y >= sy - 1.0 && x + w <= sx + sw + 1.0 && y + h <= sy + sh + 1.0
            })
            .collect();
        let strong: Vec<_> = glyphs
            .iter()
            .filter(|i| near(i.fill, rgba(t.text)))
            .collect();
        let muted: Vec<_> = glyphs
            .iter()
            .filter(|i| near(i.fill, rgba(t.text_muted)))
            .collect();
        assert!(
            !strong.is_empty() && !muted.is_empty(),
            "two colors on the line"
        );
        // No letter of the answer is drawn outside the card, nor below its line.
        let outside = rt
            .instances()
            .iter()
            .filter(|i| near(i.fill, rgba(t.text)) && i.rect[1] >= sy - 1.0 && i.rect[1] < sy + sh)
            .any(|i| i.rect[0] + i.rect[2] > bx + bw + 0.5);
        assert!(!outside, "no letter outside the card");
        let label_end = muted
            .iter()
            .filter(|i| i.rect[1] < sy + 20.0)
            .map(|i| i.rect[0])
            .fold(0.0, f32::max);
        let answer_start = strong
            .iter()
            .filter(|i| i.rect[1] < sy + 20.0)
            .map(|i| i.rect[0])
            .fold(f32::MAX, f32::min);
        assert!(
            answer_start > label_end,
            "the gray label comes before the answer in the text color"
        );
    }
}
