//! A message of the flow: the time in the margin, the text with its tags and what happened to it.

use std::ops::Range;

use ibid_core::card::Card;
use ibid_core::model::{MessageState, StructureFailure};
use ibid_core::tags::{TagKind, tag_name, tag_spans};
use rune::{El, Tx, col, row, text};

use ibid_core::ids::MessageId;

use super::actions::card_error;
use super::parts::{Button, Tag, chip, error_row, link, spinner, tag, thumb_button, thumb_n};
use super::{ask, dialog, result};
use crate::health::ProviderHealth;
use crate::i18n::T;
use crate::state::{Chat, STILL_AFTER, State};
use crate::theme::{Theme, size, space, type_};
use crate::worker::Job;

/// Above this the text arrives cut, with "Mostrar tudo (N linhas)": 12 lines, or as many
/// letters as 12 lines of 80 take (a paragraph with no breaks is long too).
const CLAMP_OVER: usize = 12;
const CLAMP_CHARS: usize = CLAMP_OVER * 80;
/// `.msg .text.is-clamped { max-height: 72px }`: three lines of 24.
const CLAMP_LINES: usize = 3;

/// The text as it appears, with the tags (`#projeto`, `@pessoa`, `dono/repo#12`) the core reads
/// and where to draw each one. A quoted name (`#"água viva"`) appears without them. A lone `#14`
/// stays as text: it depends on the project. Overlapping ones, the first wins.
pub(crate) fn chips(text: &str) -> (String, Vec<Range<usize>>) {
    let mut shown = String::with_capacity(text.len());
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut from = 0;
    for (r, kind) in tag_spans(text) {
        if kind == TagKind::BareItem || r.start < from {
            continue;
        }
        shown.push_str(&text[from..r.start]);
        let start = shown.len();
        let tag = &text[r.clone()];
        if matches!(kind, TagKind::Project | TagKind::Person) {
            shown.push_str(&tag[..1]);
            shown.push_str(tag_name(tag));
        } else {
            shown.push_str(tag);
        }
        out.push(start..shown.len());
        from = r.end;
    }
    shown.push_str(&text[from..]);
    (shown, out)
}

/// When a note was sent, for the names of its controls: «às 14h32», or, from another day, «em
/// 17/12 às 14h32» (the time too, so two notes of one day are not called the same).
pub(crate) fn note_when(chat: &Chat, card: &Card, tr: &T) -> String {
    let tz = chat.shell.tz;
    let today = chat.shell.now.with_timezone(&tz).date_naive();
    let at = card.message.sent_at.with_timezone(&tz).naive_local();
    let time = tr.read_at(today.and_time(at.time()), today);
    if at.date() == today {
        time
    } else {
        format!("{} {time}", tr.read_at(at, today))
    }
}

pub(crate) fn view(
    chat: &Chat,
    card: &Card,
    open: bool,
    on: crate::screens::picker::OnCards,
    t: &Theme,
    tr: &T,
) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let local = card.message.sent_at.with_timezone(&chat.shell.tz);
    let time = text(tr.time(local.time()))
        .key(k("time"))
        .font(type_::TIME)
        .color(t.text_muted);
    let full = &card.message.text;
    let lines = full.lines().count();
    let long = lines > CLAMP_OVER || full.chars().count() > CLAMP_CHARS;
    let clamped = long && !chat.stream.full_text.contains(&id);
    let shown = if clamped {
        full.lines()
            .take(CLAMP_LINES)
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        full.clone()
    };
    let (shown, ranges) = chips(&shown);
    let pills: Vec<_> = ranges.into_iter().map(|r| (r, chip(t))).collect();
    let mut message = text(shown)
        .key(k("text"))
        .font(type_::BODY)
        .color(t.text)
        .wrap_anywhere()
        .selectable(true)
        .pills(pills);
    if clamped {
        message = message.max_lines(CLAMP_LINES);
    }
    // The note's focus ring goes around the body, not the line with the time.
    let mut body = col().key(k("body")).grow(1.0).min_w(0.0).focus_ring_for(
        k("msg"),
        size::FOCUS_RING,
        size::FOCUS_OFFSET,
        t.focus,
    );
    // An images-only note has no text line.
    if !full.is_empty() {
        body = body.child(message);
    }
    if clamped {
        body = body.child(row().mt(space::S8).child(
            link(t, &k("show-all"), tr.show_all(lines), false).on_press(move |s: &mut State| {
                with_chat(s, |c| c.stream.full_text.insert(id));
            }),
        ));
    }
    let images = &card.message.attachments;
    if !images.is_empty() {
        // `.msg .attach`: the thumbnails, between the text and what happened.
        let total = images.len();
        let shown = images.iter().enumerate().map(|(i, a)| {
            let px = chat.stream.thumbs.get(&a.sha256).and_then(Option::as_ref);
            let name = tr.open_image(i + 1, total);
            // A sent image opens in the viewer; the ones still in the field only have their ×.
            let key = crate::screens::viewer::thumb_key(id, i);
            col()
                .w(size::THUMB_W)
                .h(size::THUMB_H)
                .child(thumb_button(
                    t,
                    &key,
                    &name,
                    px,
                    move |s: &mut State, tx: &mut Tx| crate::screens::viewer::open(s, tx, id, i),
                ))
                .child(thumb_n(t, &format!("{key}-n"), i + 1))
        });
        let mut row_ = row().flex_wrap().gap(space::S8).children(shown);
        if !full.is_empty() {
            row_ = row_.mt(space::S8);
        }
        body = body.child(row_);
    }
    // The error of this card's last request: inside the question or in the open card's foot, if
    // they show it; otherwise, on a line right below.
    let err = chat.stream.card_errors.get(&id);
    let (shown_outcome, told) = outcome(chat, card, open, on, t, tr);
    body = body.child(shown_outcome);
    if let (Some(e), false) = (err, told) {
        body = body.child(
            super::actions::card_error(chat, card, e, t, tr)
                .row(t)
                .mt(space::S8),
        );
    }
    // GitHub items that closed after this note: it may have become overdue.
    let closed: Vec<El> = chat
        .shell
        .stale
        .iter()
        .filter(|(_, messages)| messages.contains(&id))
        .enumerate()
        .map(|(i, (item, messages))| {
            let twin = chat
                .shell
                .stale
                .iter()
                .any(|(o, _)| o.at.number == item.at.number && o.at.repo != item.at.repo);
            tag(
                t,
                Tag::Warn,
                &k(&format!("stale-{i}")),
                tr.stale_tag(item, messages.len(), twin),
            )
        })
        .collect();
    if !closed.is_empty() {
        body = body.child(
            row()
                .mt(space::S8)
                .gap(space::S8)
                .flex_wrap()
                .children(closed),
        );
    }
    // A single line, even with several images; not while waiting nor under the note that was not
    // organized (there the failure notice already says what happened). Only in this session: it is
    // not stored.
    let organized = matches!(
        card.state,
        MessageState::Structured | MessageState::AwaitingAnswer
    );
    if chat.stream.images_not_read.contains(&id) && organized {
        body = body.child(
            text(tr.images_not_read(images.len()))
                .key(k("not-read"))
                .mt(space::S8)
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap(),
        );
    }
    // An item of the flow: the arrows move between messages, Enter opens or closes the card
    // (`nav::keys`). Only by keyboard: a click on the text selects, it does not set focus.
    let mut msg = row()
        .key(k("msg"))
        .role("listitem")
        .label(if full.trim().is_empty() {
            tr.image_note(images.len())
        } else {
            full.clone()
        })
        .focusable(true)
        .keyboard_focus_only()
        .no_focus_ring()
        .on_focus_change(move |s: &mut State, on: bool, _: &mut rune::Tx| {
            with_chat(s, |c| {
                if on {
                    c.stream.on_message = Some(id);
                } else if c.stream.on_message == Some(id) {
                    c.stream.on_message = None;
                }
            });
        })
        .on_focus_within_change(move |s: &mut State, inside: bool, _: &mut rune::Tx| {
            with_chat(s, |c| {
                if inside {
                    c.stream.focused = Some(id);
                } else if c.stream.focused == Some(id) {
                    c.stream.focused = None;
                } else {
                    return;
                }
                c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
            });
        })
        .gap(space::S8)
        .mb(space::S24)
        // The "mais" sits under the time: inside the column, without taking width from the text or
        // covering it.
        .child(
            col()
                .w(size::TIME)
                .gap(space::S4)
                .child(time)
                .child(dialog::more(t, tr, id, &note_when(chat, card, tr))),
        )
        .child(body);
    if chat.stream.menu == Some(id) {
        msg = msg.child(dialog::menu(chat, card, t, tr));
    }
    msg
}

/// Asks the worker for a card's job: one per message at a time (a second
/// press does nothing until the first answers). Without a worker (scenes), nothing happens.
pub(crate) fn act(s: &mut State, id: MessageId, job: Job) -> bool {
    let State {
        screen,
        chat,
        worker,
        ..
    } = s;
    let (true, c, Some(w)) = (screen.live(), chat, worker.as_ref()) else {
        return false;
    };
    if super::actions::busy(c, id) {
        return false;
    }
    let job_kept = job.clone();
    let Ok(seq) = w.send(job) else {
        return false;
    };
    c.stream.acting.insert(seq, (id, job_kept));
    c.stream.card_errors.remove(&id);
    c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
    true
}

/// What happened to the message, below the text, and whether it already said the error of the last
/// request.
fn outcome(
    chat: &Chat,
    card: &Card,
    open: bool,
    on: crate::screens::picker::OnCards,
    t: &Theme,
    tr: &T,
) -> (El, bool) {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    // `.msg .status`: 13/20, gray, 24 minimum height, with 8 spacing between the pieces.
    let status = || {
        row()
            .min_h(size::STATUS)
            .mt(space::S8)
            .gap(space::S8)
            .items_center()
            .flex_wrap()
    };
    let small = |key: String, s: String| text(s).key(key).font(type_::SMALL).color(t.text_muted);
    let err = chat.stream.card_errors.get(&id);
    let shown = match (&card.state, &card.question) {
        // With nobody to organize, the note waits stored, without the ring (board 04: the label).
        (MessageState::Waiting, _)
            if chat.shell.queued && !chat.stream.started.contains_key(&id) =>
        {
            status().child(tag(t, Tag::Neutral, &k("waiting"), tr.queued().into()))
        }
        // No model answer because the network (or the login) went down: it waits for the return,
        // "Na fila"; the top strip has the "Tentar agora". The one that arrived during the drop and
        // has not gone yet too.
        (
            MessageState::Unstructured(
                StructureFailure::ProviderUnavailable
                | StructureFailure::ProviderLoggedOut
                | StructureFailure::ProviderOffline
                | StructureFailure::Timeout,
            )
            | MessageState::Waiting,
            _,
        ) if chat.shell.health.down_since().is_some() && !chat.stream.started.contains_key(&id) => {
            let mut line = status().child(tag(t, Tag::Neutral, &k("queued"), tr.queued().into()));
            let local =
                |since: chrono::DateTime<chrono::Utc>| since.with_timezone(&chat.shell.tz).time();
            match chat.shell.health {
                ProviderHealth::Offline { since } => {
                    line = line.child(small(k("offline-since"), tr.offline_since(local(since))));
                }
                ProviderHealth::NoAnswer { since } => {
                    line = line.child(small(k("offline-since"), tr.no_answer_since(local(since))));
                }
                _ => {}
            }
            line
        }
        (MessageState::Waiting, _) => status()
            .child(spinner(t, &k("spin")))
            .children(organizing_parts(chat, id, k("waiting"), t, tr)),
        // Cancelled by the person: it is not an error (neutral label) and it is only organized
        // again when they ask.
        (MessageState::Unstructured(StructureFailure::Cancelled), _) => {
            let keys = [k("failed"), k("reason"), k("organize")];
            status().children(cancelled_parts(id, keys, t, tr))
        }
        (MessageState::Unstructured(why), _) => error_row(
            t,
            &k("failed"),
            tr.not_organized(),
            small(
                k("reason"),
                tr.failure(*why, chat.shell.provider.as_deref()),
            ),
            Some(
                Button::new(&k("retry"), tr.try_again())
                    .on_press(move |s: &mut State| {
                        if let Some(w) = &s.worker {
                            let _ = w.send(Job::Retry(id));
                        }
                    })
                    .el(t),
            ),
        )
        .mt(space::S8),
        (MessageState::AwaitingAnswer, Some(q)) => {
            let err = err.map(|e| card_error(chat, card, e, t, tr).row(t));
            return (ask::question(chat, q, err, t, tr), true);
        }
        // With no items (nothing to save) there is no card to open: only the compact row. The
        // undone one opens dimmed, with "Refazer".
        _ if open && (!card.lines.is_empty() || card.undone) => {
            return result::card(chat, card, on, t, tr);
        }
        _ => return (result::compact(chat, card, t, tr), false),
    };
    // Answered and waiting (or not organized): the question, the answer and the state.
    let told = !card.answered.is_empty();
    (ask::answered(chat, card, shown, t, tr), told)
}

/// After the ring, while the model organizes: the seconds and, after `STILL_AFTER`, «Cancelar»
/// (board 08), only on the note with the model (`started`). Pressed, «Cancelando…» with the button
/// disabled in the same place: the earlier text stays invisible, keeping the width. Serves the flow
/// and the project page row; `label_key` is the text's key.
pub(crate) fn organizing_parts(
    chat: &Chat,
    id: MessageId,
    label_key: String,
    t: &Theme,
    tr: &T,
) -> Vec<El> {
    let small = |s: String| text(s).font(type_::SMALL).color(t.text_muted);
    let secs = chat
        .stream
        .started
        .get(&id)
        .map(|at| (chat.shell.clock - at).max(0.0));
    let cancelling = chat.stream.cancelling.contains(&id);
    let label = match secs {
        _ if cancelling => {
            let before = secs.unwrap_or(STILL_AFTER);
            row()
                .child(small(tr.organizing_for(before as u64, true)).opacity(0.0))
                .child(
                    small(tr.cancelling().into())
                        .key(label_key)
                        .absolute(0.0, 0.0),
                )
        }
        Some(secs) => small(tr.organizing_for(secs as u64, secs >= STILL_AFTER)).key(label_key),
        None => small(tr.organizing().into()).key(label_key),
    };
    let mut parts = vec![label];
    if cancelling || secs.is_some_and(|s| s >= STILL_AFTER) {
        let key = format!("cancel-{}", id.0);
        parts.push(
            Button::new(&key, tr.cancel_organizing())
                .disabled(cancelling)
                .on_press(move |s: &mut State| {
                    with_chat(s, |c| c.stream.cancelling.insert(id));
                    if let Some(w) = &s.worker {
                        let _ = w.send(Job::Cancel(id));
                    }
                })
                .el(t),
        );
    }
    parts
}

/// The note the person cancelled: neutral label «Não organizada», «você cancelou» and «Organizar»
/// (`Job::Retry`). `keys`: the label's, the text's and the button's.
pub(crate) fn cancelled_parts(id: MessageId, keys: [String; 3], t: &Theme, tr: &T) -> Vec<El> {
    let [tag_key, reason_key, organize_key] = keys;
    vec![
        tag(t, Tag::Neutral, &tag_key, tr.not_organized().into()),
        text(tr.you_cancelled())
            .key(reason_key)
            .font(type_::SMALL)
            .color(t.text_muted),
        Button::new(&organize_key, tr.organize())
            .on_press(move |s: &mut State| {
                if let Some(w) = &s.worker {
                    let _ = w.send(Job::Retry(id));
                }
            })
            .el(t),
    ]
}

/// Changes what the flow shows: the flow is mounted again.
pub(crate) fn with_chat<R>(s: &mut State, f: impl FnOnce(&mut Chat) -> R) -> R {
    let c = &mut s.chat;
    c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
    f(c)
}

#[cfg(test)]
mod tests {
    use super::chips;

    mod cancel {
        use ibid_core::ids::MessageId;
        use ibid_core::model::{MessageState, StructureFailure};
        use rune::Runtime;

        use crate::sample::{Notes, item, reply};
        use crate::state::State;
        use crate::testing::{chat_of, chat_rt, click, key, settle, text_of, with_model};
        use crate::worker::{Event, Job};

        const SLOW: &str = "o cache do build quebrou de novo, terceira vez na semana";

        /// Two notes in the queue, the first with the model (without a worker: the test counts the
        /// events).
        fn two_waiting() -> (Notes, MessageId, MessageId, Runtime<State>) {
            let notes = Notes::new();
            let a = notes.note(SLOW, None);
            let b = notes.note("lembrar de renovar o domínio", None);
            let mut rt = chat_rt(notes.chat());
            apply(&mut rt, Event::Started(a));
            (notes, a, b, rt)
        }

        fn apply(rt: &mut Runtime<State>, ev: Event) {
            rt.update(move |s, tx| crate::events::apply(s, tx, ev));
            rt.frame(0.016);
        }

        #[test]
        fn board_08_cancel_appears_after_ten_seconds() {
            let (_notes, a, b, mut rt) = two_waiting();
            rt.frame(9.9);
            assert!(text_of(&rt, &key("waiting", a)).starts_with("Organizando · 9 s"));
            assert!(
                rt.find(&key("cancel", a)).is_none(),
                "up to 10 s, no button"
            );
            rt.frame(0.2);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Ainda organizando · 10 s");
            assert_eq!(text_of(&rt, &key("cancel", a)), "Cancelar");
            assert!(rt.find(&key("cancel", b)).is_none(), "never in the queue");
            assert_eq!(text_of(&rt, &key("waiting", b)), "Organizando");
        }

        #[test]
        fn pressing_cancel_shows_cancelling_with_the_button_the_same_size() {
            let (_notes, a, _, mut rt) = two_waiting();
            rt.frame(12.0);
            rt.frame(0.016);
            let before = rt.presented(&key("cancel", a)).unwrap().0;
            let line = rt.presented(&key("waiting", a)).unwrap().0;
            click(&mut rt, &key("cancel", a));
            assert!(chat_of(&rt).stream.cancelling.contains(&a));
            assert_eq!(text_of(&rt, &key("waiting", a)), "Cancelando…");
            let button = crate::testing::el(&rt, &key("cancel", a));
            assert!(button.disabled && !button.focusable);
            assert_eq!(text_of(&rt, &key("cancel", a)), "Cancelar");
            let after = rt.presented(&key("cancel", a)).unwrap().0;
            assert_eq!(
                (before[2], before[3]),
                (after[2], after[3]),
                "the same size"
            );
            assert_eq!(before[0], after[0], "the button does not move");
            let now = rt.presented(&key("waiting", a)).unwrap().0;
            assert_eq!(line[1], now[1], "the line does not jump");
            // The seconds advance and the sentence stays until the worker reports the end.
            rt.frame(3.0);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Cancelando…");
        }

        /// A «Cancelar» pressed when the note had already finished does not carry over to its next
        /// time.
        #[test]
        fn a_late_cancel_does_not_carry_over_to_the_next_time_the_note_is_organized() {
            let notes = Notes::new();
            let a = notes.note(SLOW, None);
            let mut rt = chat_rt(notes.chat());
            rt.update(move |s, _| {
                s.chat.stream.cancelling.insert(a);
            });
            apply(&mut rt, Event::Started(a));
            assert!(!chat_of(&rt).stream.cancelling.contains(&a));
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 0 s");
            rt.frame(10.5);
            let button = crate::testing::el(&rt, &key("cancel", a));
            assert!(!button.disabled);
        }

        #[test]
        fn the_card_wins_when_it_arrives_while_cancelling() {
            let (notes, a, _, mut rt) = two_waiting();
            rt.frame(12.0);
            click(&mut rt, &key("cancel", a));
            assert_eq!(text_of(&rt, &key("waiting", a)), "Cancelando…");
            // The answer arrived before the cutoff: the note was organized.
            let model = ibid_core::testing::FakeStructurer::replying(vec![Ok(&reply(
                &[item("task", "Limpar o cache do build", &[])],
                &[],
                None,
            ))]);
            pollster::block_on(ibid_core::usecases::structure_next(
                notes.store(),
                &model,
                notes.clock(),
            ))
            .unwrap();
            let card = pollster::block_on(ibid_core::usecases::card_of(notes.store(), a))
                .unwrap()
                .unwrap();
            assert_eq!(card.state, MessageState::Structured);
            apply(
                &mut rt,
                Event::Finished(card, std::time::Duration::from_secs(13)),
            );
            assert!(!chat_of(&rt).stream.cancelling.contains(&a));
            assert!(rt.find(&key("cancel", a)).is_none());
            assert!(rt.find(&key("waiting", a)).is_none());
            assert!(rt.find(&key("organize", a)).is_none());
            let heard = rt.take_announcements();
            assert!(
                heard.iter().any(|(t, _)| t.starts_with("Organizada: ")),
                "{heard:?}"
            );
        }

        #[test]
        fn a_cancelled_note_offers_organizar_and_says_who_cancelled() {
            let notes = Notes::new();
            let (mut rt, model) = with_model(&notes);
            rt.state
                .worker
                .as_ref()
                .unwrap()
                .send(Job::Send {
                    text: SLOW.into(),
                    images: vec![],
                })
                .unwrap();
            settle(&mut rt, "começou a organizar", |rt| {
                !chat_of(rt).stream.started.is_empty()
            });
            let a = *chat_of(&rt).stream.started.keys().next().unwrap();
            rt.frame(10.5);
            rt.take_announcements();
            click(&mut rt, &key("cancel", a));
            settle(&mut rt, "cancelada", |rt| {
                rt.find(&key("organize", a)).is_some()
            });
            let card = chat_of(&rt)
                .stream
                .cards
                .iter()
                .find(|c| c.message.id == a)
                .unwrap()
                .clone();
            assert_eq!(
                card.state,
                MessageState::Unstructured(StructureFailure::Cancelled)
            );
            assert_eq!(text_of(&rt, &key("failed", a)), "Não organizada");
            assert_eq!(text_of(&rt, &key("reason", a)), "você cancelou");
            assert_eq!(text_of(&rt, &key("organize", a)), "Organizar");
            assert!(rt.find(&key("retry", a)).is_none());
            let heard = rt.take_announcements();
            assert!(
                heard.iter().any(|(t, _)| t == "Organização cancelada"),
                "{heard:?}"
            );
            // «Organizar»: goes back to the queue and the model organizes.
            click(&mut rt, &key("organize", a));
            settle(&mut rt, "o anel de novo", |rt| {
                rt.find(&key("spin", a)).is_some()
            });
            model
                .send(crate::testing::Reply::Ok(reply(
                    &[item("task", "Limpar o cache do build", &[])],
                    &[],
                    None,
                )))
                .unwrap();
            settle(&mut rt, "organizada", |rt| {
                rt.find(&key("result", a)).is_some()
            });
        }
    }

    fn shown(text: &str) -> Vec<String> {
        let (shown, ranges) = chips(text);
        ranges.into_iter().map(|r| shown[r].to_owned()).collect()
    }

    /// An images-only note has a name for the screen reader.
    #[test]
    fn an_image_only_note_has_an_accessible_label() {
        let notes = crate::sample::Notes::new();
        let png = crate::sample::print_png(64, 64);
        let id = notes.note_with("", vec![("image/png".into(), png)], None);
        let rt = crate::testing::chat_rt(notes.chat());
        let label = crate::testing::el(&rt, &format!("msg-{}", id.0)).label;
        assert_eq!(label.as_deref(), Some("Nota com 1 imagem"));
    }

    #[test]
    fn projects_people_and_issues_become_chips() {
        assert_eq!(
            shown("mudamos pra sqlite. o @João revê a migração até sexta #notas"),
            ["@João", "#notas"]
        );
        assert_eq!(
            shown("no #api, ver acme/site#12 e #água-viva."),
            ["#api", "acme/site#12", "#água-viva"]
        );
        assert_eq!(
            shown("#site-institucional-da-cooperativa-2027"),
            ["#site-institucional-da-cooperativa-2027"]
        );
    }

    #[test]
    fn what_the_core_does_not_read_as_a_tag_stays_text() {
        for text in [
            "e#1 a@b.com issue #14 # @ #12",
            "acme/site#012",
            "./site#12",
            "acme/site#99999999999999999999999",
            "#٣٤",
        ] {
            assert!(shown(text).is_empty(), "{text}: {:?}", shown(text));
        }
        assert_eq!(shown("fim de frase #notas."), ["#notas"]);
        // Two overlapping tags: the first stays.
        assert_eq!(shown("#a/b#12"), ["#a"]);
    }

    #[test]
    fn a_quoted_name_is_one_chip_shown_without_the_quotes() {
        let text =
            r#"reunião do #"água viva" com @"Maria Fernanda de Albuquerque Santos" e #notas"#;
        assert_eq!(
            shown(text),
            [
                "#água viva",
                "@Maria Fernanda de Albuquerque Santos",
                "#notas"
            ]
        );
        assert_eq!(
            chips(text).0,
            "reunião do #água viva com @Maria Fernanda de Albuquerque Santos e #notas"
        );
        // Without the closing quote, nothing becomes a tag and the text stays as written.
        assert_eq!(chips(r#"#"água viva"#).0, r#"#"água viva"#);
        assert!(shown(r#"#"água viva"#).is_empty());
    }
}
