//! O cartão de pergunta (boards 01, 07 e 08): a pergunta do modelo, uma opção por botão,
//! "Responder com texto" (um campo no lugar das opções) e "Descartar"; depois de responder, a
//! resposta citada acima do estado da organização.

use ibid_core::card::Card;
use ibid_core::ids::{MessageId, QuestionId};
use ibid_core::model::Question;
use rune::{El, Key, KeyEvent, Span, TextEdit, Tx, auto_grow, col, rich, row, text, text_input};

use super::actions::{busy, error_parts};
use super::message::{act, with_chat};
use super::parts::{Tag, button_sm, button_sm_disabled, kbd, link, tag};
use crate::i18n::T;
use crate::state::{Answering, Chat, Screen, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::{Job, JobError};

/// O campo de resposta cresce até 4 linhas e depois rola (board 08).
const ANSWER_LINES: usize = 4;

/// `.ask`: a caixa com a etiqueta "Pergunta" e o texto da pergunta.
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

/// A pergunta aberta: as opções, "Responder com texto" e "Descartar"; ou, aberto, o campo da
/// resposta com "Responder" e a dica de teclas. Embaixo, o erro do último pedido, se houver.
pub(crate) fn question(
    chat: &Chat,
    card: &Card,
    q: &Question,
    err: Option<&(Job, JobError)>,
    t: &Theme,
    tr: &T,
) -> El {
    let id = card.message.id;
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
                button_sm(t, &format!("{}-{i}", k("option")), o).on_press(move |s: &mut State| {
                    act(s, id, Job::Answer(qid, answer.clone()));
                })
            });
            b = b.child(
                row()
                    .key(k("options"))
                    .flex_wrap()
                    .items_center()
                    .gap(space::S8)
                    .children(options)
                    .child(
                        link(t, &k("answer-text"), tr.answer_in_text().into())
                            .ml(space::S8)
                            .on_press(move |s: &mut State, tx: &mut Tx| open(s, tx, id)),
                    )
                    .child(
                        link(t, &k("dismiss"), tr.dismiss().into())
                            .ml(space::S8)
                            .on_press(move |s: &mut State| {
                                act(s, id, Job::Dismiss(qid));
                            }),
                    ),
            );
        }
    }
    if let Some(e) = err {
        b = b.child(
            row()
                .key(k("ask-error"))
                .mt(space::S8)
                .gap(space::S8)
                .items_center()
                .flex_wrap()
                .children(error_parts(chat, card, e, t, tr)),
        );
    }
    b
}

/// Respondida: a pergunta, a resposta citada e, abaixo, `status`, o estado da organização
/// (board 08). Sem resposta, só `status`.
pub(crate) fn answered(chat: &Chat, card: &Card, status: El, t: &Theme, tr: &T) -> El {
    let Some((q, said)) = card.answered.last() else {
        return status;
    };
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    // `.ask .said`: um bloco só que quebra onde precisar; a resposta (`b`) na cor do texto.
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
    // O erro de um pedido deste cartão (tentar de novo, por exemplo) fica dentro da caixa.
    if let Some(e) = chat.stream.card_errors.get(&id) {
        b = b.child(
            row()
                .key(k("ask-error"))
                .mt(space::S8)
                .gap(space::S8)
                .items_center()
                .flex_wrap()
                .children(error_parts(chat, card, e, t, tr)),
        );
    }
    b
}

/// `.ask .reply`: o campo de uma linha que cresce até 4 e "Responder ↵" com borda.
fn reply(chat: &Chat, id: MessageId, a: &Answering, qid: QuestionId, t: &Theme, tr: &T) -> El {
    let k = |part: &str| format!("{part}-{}", id.0);
    let field = text_input(&a.field, type_::BODY)
        .key(k("answer-field"))
        .label(tr.answer_placeholder())
        .placeholder(tr.answer_placeholder(), t.text_placeholder)
        .color(t.text)
        .w_full()
        .on_edit_opt(move |s: &mut State| match (&s.screen, &mut s.chat) {
            (Screen::Chat, c) => c.stream.drafts.get_mut(&id).map(|a| &mut a.field),
            (Screen::Fatal(_), _) => None,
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
    let edge = if a.field.focused { t.focus } else { t.border };
    let field_box = col()
        .key(k("answer-box"))
        .grow(1.0)
        .min_w(0.0)
        .min_h(size::CONTROL)
        .border(size::STROKE, edge)
        .hover_border(if a.field.focused {
            t.focus
        } else {
            t.border_hover
        })
        .radius(radius::MD)
        .fill(t.surface)
        .px(space::S8)
        .py(space::S4 - size::STROKE)
        .child(auto_grow(field, 1, ANSWER_LINES));
    let send_button = if a.field.text.trim().is_empty() || busy(chat, id) {
        button_sm_disabled(t, &k("answer-send"), tr.answer_send())
    } else {
        button_sm(t, &k("answer-send"), tr.answer_send())
            .on_press(move |s: &mut State| send(s, id, qid))
    }
    .gap(space::S8)
    .child(kbd(t, tr.enter()))
    .mb(space::S4);
    row()
        .items_end()
        .gap(space::S8)
        .child(field_box)
        .child(send_button)
}

/// `.ask .hint`: as teclas de nova linha e de voltar às opções.
fn hint(t: &Theme, tr: &T, id: MessageId) -> El {
    let hint_text = |s: &'static str| text(s).font(type_::HINT).color(t.text_muted);
    row()
        .mt(space::S8)
        .items_center()
        .gap(space::S8)
        .clip_x()
        .child(kbd(t, tr.shift_enter()))
        .child(hint_text(tr.hint_newline()))
        .child(kbd(t, tr.esc()))
        .child(hint_text(tr.hint_back_to_options()).key(format!("answer-hint-{}", id.0)))
}

/// "Responder com texto": o campo abre no lugar das opções, com o que já se tinha escrito.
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

/// Enter ou "Responder": a resposta vai para o trabalhador; o campo fica até ela ser guardada.
fn send(s: &mut State, id: MessageId, qid: QuestionId) {
    let answer = match (&s.screen, &s.chat) {
        (Screen::Chat, c) => c
            .stream
            .drafts
            .get(&id)
            .map(|a| a.field.text.trim().to_owned()),
        (Screen::Fatal(_), _) => None,
    };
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
        assert_eq!(text_of(&rt, &key("answer-text", id)), "Responder com texto");
        assert_eq!(text_of(&rt, &key("dismiss", id)), "Descartar");
        assert!(!el(&rt, &format!("{}-0", key("option", id))).disabled);
    }

    #[test]
    fn picking_an_option_calls_the_model_again_and_the_card_becomes_the_you_answered_line() {
        let (notes, id) = asking();
        let (mut rt, model) = with_model(&notes);
        click(&mut rt, &format!("{}-0", key("option", id)));
        settle(&mut rt, "a resposta guardada", |rt| {
            state_of(rt, id) == MessageState::Waiting
        });
        assert!(text_of(&rt, &key("said", id)).contains("\"Muda só em api\""));
        model.send(decision_in_api()).unwrap();
        settle(&mut rt, "organizada", |rt| {
            state_of(rt, id) == MessageState::Structured
        });
        assert_eq!(
            text_of(&rt, &key("summary", id)),
            "Guardada como decisão em api · você respondeu \"Muda só em api\""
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
        assert!(el(&rt, &field).focused, "o campo abre em foco");
        assert!(
            rt.find(&format!("{}-0", key("option", id))).is_none(),
            "no lugar das opções"
        );
        assert!(text_of(&rt, &key("answer-hint", id)).contains("volta às opções"));
        assert!(
            el(&rt, &key("answer-send", id)).disabled,
            "vazio, Responder espera"
        );
        typ(&mut rt, "só até o Rafael terminar");
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find(&field).is_none(), "Esc volta às opções");
        assert!(
            el(&rt, &key("answer-text", id)).focused,
            "o foco volta ao link"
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
            "o rascunho ficou"
        );
        let one_line = el(&rt, &field).rect[3];
        assert!(one_line > 32.0, "duas linhas: {one_line}");
        // Ctrl Z dentro da resposta é da resposta, não do cartão.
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
        settle(&mut rt, "a resposta guardada", |rt| {
            state_of(rt, id) == MessageState::Waiting
        });
        assert!(
            chat_of(&rt).stream.drafts.is_empty(),
            "guardada, o rascunho sai"
        );
        assert!(text_of(&rt, &key("said", id)).contains(typed));
        model.send(decision_in_api()).unwrap();
        settle(&mut rt, "organizada", |rt| {
            state_of(rt, id) == MessageState::Structured
        });
        assert!(
            text_of(&rt, &key("summary", id))
                .ends_with("você respondeu \"só até o Rafael terminar…\""),
            "{}",
            text_of(&rt, &key("summary", id))
        );
    }

    #[test]
    fn an_answer_whose_organizing_fails_is_kept_and_offers_try_again() {
        let (notes, id) = asking();
        let (mut rt, model) = with_model(&notes);
        click(&mut rt, &format!("{}-1", key("option", id)));
        settle(&mut rt, "a resposta guardada", |rt| {
            state_of(rt, id) == MessageState::Waiting
        });
        // Demorou demais (sem rede, seria "Na fila" com a faixa: ver `banner`).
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
        assert!(text_of(&rt, &key("said", id)).contains("\"Muda nos dois\""));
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
            "Guardada sem itens · pergunta descartada"
        );
        assert!(rt.find(&key("redo", id)).is_none(), "nada a refazer");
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
            assert!(sx + sw <= bx + bw, "{len}: a resposta sai do cartão");
            assert!(sh > 24.0, "{len}: quebra em mais de uma linha");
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
        click(&mut rt, &key("more", a));
        click(&mut rt, &key("menu-purge", a));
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
            "nada se perdeu"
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
                .expect("o pedido");
            assert!(matches!(job, Job::Answer(..)));
            rt.update(move |s, tx| {
                crate::events::apply(s, tx, Event::Failed(Some(seq), JobError::Store(e)))
            });
            rt.frame(0.016);
        };
        click(&mut rt, &format!("{}-0", key("option", id)));
        fail(&mut rt, StoreError::Backend("disco cheio".into()));
        assert_eq!(
            text_of(&rt, &key("card-error", id)),
            "Resposta não guardada"
        );
        assert_eq!(
            text_of(&rt, &key("card-error-why", id)),
            "o banco de notas não respondeu"
        );
        assert!(chat_of(&rt).stream.drafts.is_empty(), "nenhum campo aberto");
        assert_eq!(el(&rt, &key("card-retry", id)).role, "button");
        click(&mut rt, &key("card-retry", id));
        fail(&mut rt, StoreError::NotFound);
        assert_eq!(
            text_of(&rt, &key("card-error-why", id)),
            "a nota não existe mais"
        );
        assert!(
            rt.find(&key("card-retry", id)).is_none(),
            "tentar de novo não adianta"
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
            .expect("o pedido");
        assert!(matches!(job, Job::Answer(_, ref t) if t == "muda só em api, por enquanto"));
        press(&mut rt, Key::Enter, Mods::default());
        assert!(inbox.try_recv().is_err(), "um pedido por vez");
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
        assert_eq!(
            text_of(&rt, &key("card-error", id)),
            "Resposta não guardada"
        );
        assert!(text_of(&rt, &key("card-error-why", id)).contains("A resposta continua no campo"));
        assert_eq!(
            chat_of(&rt).composer.send_error,
            None,
            "o erro é do cartão, não do campo de baixo"
        );
        press(&mut rt, Key::Enter, Mods::default());
        assert!(
            matches!(inbox.try_recv(), Ok((_, Job::Answer(..)))),
            "Enter tenta de novo"
        );
    }

    #[test]
    fn a_card_awaiting_an_answer_offers_no_undo_and_ctrl_z_leaves_it() {
        let (notes, id) = asking();
        let (mut rt, _model) = with_model(&notes);
        assert!(rt.find(&key("undo", id)).is_none(), "sem Desfazer");
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !chat_of(&rt).stream.acting.values().any(|(m, _)| *m == id),
            "o Ctrl Z não desfaz a nota que espera a resposta"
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
            "o rascunho saiu com a pergunta"
        );
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !chat_of(&rt).stream.acting.is_empty(),
            "o Ctrl Z volta a desfazer um cartão"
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
        assert!(sx + sw <= bx + bw, "a resposta sem espaços fica no cartão");
        assert!(sh > 24.0, "quebra em mais de uma linha");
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
            "duas cores na linha"
        );
        // Nenhuma letra da resposta é desenhada fora do cartão, nem abaixo da linha dela.
        let outside = rt
            .instances()
            .iter()
            .filter(|i| near(i.fill, rgba(t.text)) && i.rect[1] >= sy - 1.0 && i.rect[1] < sy + sh)
            .any(|i| i.rect[0] + i.rect[2] > bx + bw + 0.5);
        assert!(!outside, "nenhuma letra fora do cartão");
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
            "o rótulo cinza vem antes da resposta na cor do texto"
        );
    }
}
