//! The note flow: scrolls, sticks to the end, splits the days and asks for earlier ones at the
//! top.

use chrono::NaiveDate;
use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::model::MessageState;
use rune::{El, ScrollPos, ScrollSpec, Tx, col, el, row, text};

use super::message::{self, with_chat};
use super::parts::{Button, Size};
use crate::i18n::T;
use crate::icons;
use crate::load::add_older;
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::Job;

/// At this distance from the top (in points) it already asks for the earlier messages.
const NEAR_TOP: f32 = 240.0;

/// The newest organized one: only it opens its card by itself (the answered one stays on the line
/// that says the answer, board 07); the others open with a click or with Enter.
fn newest_structured(chat: &Chat) -> Option<MessageId> {
    chat.stream
        .cards
        .iter()
        .rev()
        .find(|c| c.state == MessageState::Structured)
        .map(|c| c.message.id)
}

fn is_open(chat: &Chat, newest: Option<MessageId>, card: &Card) -> bool {
    let id = card.message.id;
    (Some(id) == newest && card.answered.is_empty() && !chat.stream.collapsed.contains(&id))
        || chat.stream.expanded.contains(&id)
}

/// Enter on a message: opens the closed card, closes the open one. Without a card (waiting,
/// failed), nothing, and the key goes on.
pub(crate) fn toggle(c: &mut Chat, id: MessageId) -> bool {
    let newest = newest_structured(c);
    let Some(card) = c.stream.cards.iter().find(|k| k.message.id == id) else {
        return false;
    };
    if !matches!(
        card.state,
        MessageState::Structured | MessageState::AwaitingAnswer
    ) {
        return false;
    }
    let open = is_open(c, newest, card);
    let default = Some(id) == newest && card.answered.is_empty();
    match (open, default) {
        (true, true) => c.stream.collapsed.insert(id),
        (true, false) => c.stream.expanded.remove(&id),
        (false, true) => c.stream.collapsed.remove(&id),
        (false, false) => c.stream.expanded.insert(id),
    };
    c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
    true
}

pub(crate) fn view(chat: &Chat, on: crate::screens::picker::OnCards, t: &Theme, tr: &T) -> El {
    let newest = newest_structured(chat);
    let today = chat.shell.now.with_timezone(&chat.shell.tz).date_naive();
    let mut rows = Vec::new();
    let mut last_day = None;
    for card in &chat.stream.cards {
        let day = card
            .message
            .sent_at
            .with_timezone(&chat.shell.tz)
            .date_naive();
        if last_day != Some(day) {
            rows.push(divider(t, tr, day, today));
            last_day = Some(day);
        }
        let open = is_open(chat, newest, card);
        // Only the message controls with focus enter the Tab order.
        let off = chat.stream.focused != Some(card.message.id);
        rows.push(super::parts::outside_tab(off, || {
            message::view(chat, card, open, on, t, tr)
        }));
    }
    let list = col()
        .key("stream")
        .grow(1.0)
        .min_h(0.0)
        // A page in the past does not stick to its end: the later pages arrive there.
        .scroll(if chat.stream.more_below {
            ScrollSpec::default()
        } else {
            ScrollSpec::stick_bottom()
        })
        .scroll_anchor()
        .scroll_edge_fade(space::S48)
        .on_near_top(NEAR_TOP, |s: &mut State, near| {
            if !near {
                return;
            }
            let first = with_chat(s, |c| {
                let ask = c.stream.more_above && !c.stream.loading_older;
                c.stream.loading_older |= ask;
                c.stream.cards.first().map(|f| f.message.id).filter(|_| ask)
            });
            if let (Some(first), Some(w)) = (first, &s.worker)
                && w.send(Job::LoadOlder(first)).is_err()
            {
                with_chat(s, |c| c.stream.loading_older = false);
            }
        })
        .on_far_from_bottom(0.0, |s: &mut State, far| {
            with_chat(s, |c| c.stream.far_from_bottom = far);
        })
        // The scroll bar follows in live values; near the end of a page in the past, the later
        // messages are asked for.
        .on_scroll_offset_state(|s: &mut State, pos: ScrollPos, tx: &mut Tx| {
            let f = crate::screens::history::follow(&mut s.chat.stream, pos);
            let last = s.chat.stream.cards.last().map(|c| c.message.id);
            if let (true, Some(last), Some(w)) = (f.newer, last, &s.worker)
                && w.send(Job::LoadNewer(last)).is_ok()
            {
                with_chat(s, |c| c.stream.loading_newer = true);
            } else if !f.redraw {
                tx.live_only();
            }
        })
        .child(
            // `.stream { justify-content: flex-end }`: few messages stay next to the
            // field.
            col()
                .w_full()
                .min_h_frac(1.0)
                .justify_end()
                .px(space::S24)
                .items_center()
                .child({
                    // The flow is a single Tab stop, on the newest message; the
                    // arrows move through it.
                    let list = col()
                        .w_full()
                        .max_w(crate::screens::width::content(&chat.shell))
                        .role("list")
                        .label(tr.stream_label())
                        .focus_group()
                        .children(rows);
                    // The note where focus is stays active: Tab leaves
                    // through its controls.
                    let active =
                        chat.stream
                            .focused
                            .or(chat.stream.cards.last().map(|c| c.message.id));
                    match active {
                        Some(id) => list.focus_group_active(format!("msg-{}", id.0)),
                        None => list,
                    }
                }),
        );
    let mut pane = col().grow(1.0).min_h(0.0).child(list);
    if chat.stream.far_from_bottom || chat.stream.more_below {
        pane = pane.child(
            row()
                .pin(Some(0.0), None, Some(0.0), Some(space::S16))
                .justify_center()
                .child(jump(t, tr)),
        );
    }
    pane
}

/// `.day`: the day between two rules.
fn divider(t: &Theme, tr: &T, day: NaiveDate, today: NaiveDate) -> El {
    let rule = || el().h(size::STROKE).grow(1.0).fill(t.divider);
    row()
        .key(format!("day-{day}"))
        .items_center()
        .gap(space::S16)
        .mt(space::S24)
        .mb(space::S16)
        .child(rule())
        .child(
            text(tr.day(day, today))
                .font(type_::HINT)
                .color(t.text_muted),
        )
        .child(rule())
}

/// `.btn.bordered.jump`: back to the end of the flow; round, with a shadow and 8 before the arrow.
fn jump(t: &Theme, tr: &T) -> El {
    Button::new("jump", tr.jump_latest())
        .size(Size::Md)
        .icon(&icons::ARROW_DOWN)
        .on_press(|s: &mut State, tx: &mut Tx| {
            // Away from the newest page: it is read, and the stream goes to its end.
            if s.chat.stream.more_below {
                crate::screens::history::to_latest(s);
            } else {
                tx.scroll_to_bottom("stream");
            }
        })
        .el(t)
        .pl(space::S8)
        .radius(radius::FULL)
        .shadow(shadow::Y, shadow::BLUR, t.shadow)
}

/// The page the chat jumped to arrived: it takes the place of the loaded ones. From an instant, the
/// stream opens at its first note and says the date; the newest page opens at the end.
pub(crate) fn jumped(c: &mut Chat, tx: &mut Tx, tr: &T, page: crate::load::Page) {
    let s = &mut c.stream;
    s.cards = page.cards;
    s.more_above = page.more_above;
    s.more_below = page.more_below;
    s.older = page.older;
    s.days = page.days;
    s.loading_older = false;
    s.loading_newer = false;
    s.stream_rev = s.stream_rev.wrapping_add(1);
    match (page.at, s.cards.is_empty()) {
        (Some(at), false) => {
            let day = at.with_timezone(&c.shell.tz).date_naive();
            tx.scroll_to_instant("stream", 0.0, 0.0);
            tx.announce(tr.notes_from(day), rune::LiveRegion::Polite);
        }
        _ => tx.scroll_to_bottom_instant("stream"),
    }
}

/// The earlier messages arrived (the worker calls this): they enter at the top, and the message
/// that was at the top of the screen stays where it was.
pub fn apply_older(s: &mut State, tx: &mut Tx, older: Vec<Card>, limit: usize) {
    with_chat(s, |c| older_into(c, tx, older, limit));
}

/// `apply_older` on the chat: the first message of now stays where it is on screen.
pub(crate) fn older_into(c: &mut Chat, tx: &mut Tx, older: Vec<Card>, limit: usize) {
    if let Some(first) = c.stream.cards.first() {
        tx.keep_on_screen(format!("msg-{}", first.message.id.0));
    }
    add_older(c, older, limit);
    c.stream.stream_rev = c.stream.stream_rev.wrapping_add(1);
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::MessageId;
    use ibid_core::model::MessageState;

    use super::apply_older;
    use crate::load::{PAGE, load_older};
    use crate::sample::{Notes, board_01, item, long_log, meeting, reply};
    use crate::testing::{chat_of, chat_rt, click, el, key, text_of};

    fn last_five(notes: &Notes) -> Vec<MessageId> {
        let chat = notes.chat();
        chat.stream.cards[chat.stream.cards.len() - 5..]
            .iter()
            .map(|c| c.message.id)
            .collect()
    }

    /// A thin rule that starts at the text of `k` and runs over the letters: the strikethrough.
    fn struck(rt: &rune::Runtime<crate::state::State>, k: &str) -> bool {
        let [x, y, _, h] = rt.presented(k).unwrap().0;
        rt.instances().iter().any(|i| {
            let [ix, iy, iw, ih] = i.rect;
            ih <= 3.0 && iw > 40.0 && (ix - x).abs() < 2.0 && iy > y && iy + ih < y + h
        })
    }

    /// The note with this text.
    fn id_of(chat: &crate::state::Chat, text: &str) -> MessageId {
        chat.stream
            .cards
            .iter()
            .find(|c| c.message.text == text)
            .unwrap_or_else(|| panic!("no note «{text}»"))
            .message
            .id
    }

    fn top(rt: &rune::Runtime<crate::state::State>, k: &str) -> f32 {
        rt.presented(k)
            .unwrap_or_else(|| panic!("no «{k}» on screen"))
            .0[1]
    }

    #[test]
    fn board_01_shows_its_five_messages_in_order_each_in_its_state() {
        let notes = board_01();
        let ids = last_five(&notes);
        let rt = chat_rt(notes.chat());
        let ys: Vec<f32> = ids.iter().map(|id| top(&rt, &key("msg", *id))).collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "in order: {ys:?}");
        let times: Vec<String> = ids
            .iter()
            .map(|id| text_of(&rt, &key("time", *id)))
            .collect();
        assert_eq!(times, ["13h40", "13h52", "13h58", "14h02", "14h03"]);

        // 13h40: the compact row, with the link that opens it.
        assert_eq!(
            text_of(&rt, &key("summary", ids[0])),
            "Concluiu uma tarefa em api"
        );
        assert_eq!(text_of(&rt, &key("open", ids[0])), "abrir");
        assert!(rt.find(&key("result", ids[0])).is_none());

        // 13h52: not organized, the reason and "Tentar de novo".
        assert_eq!(text_of(&rt, &key("failed", ids[1])), "Não organizada");
        assert_eq!(
            text_of(&rt, &key("reason", ids[1])),
            "sem resposta do Claude Code"
        );
        assert_eq!(text_of(&rt, &key("retry", ids[1])), "Tentar de novo");
        assert!(!el(&rt, &key("retry", ids[1])).disabled);
        assert_eq!(
            text_of(&rt, &key("text", ids[1])),
            "print do erro do deploy na Fly, @Maria acha que é o healthcheck"
        );

        // 13h58: the question card with the options.
        assert_eq!(text_of(&rt, &key("ask-tag", ids[2])), "Pergunta");
        assert_eq!(
            text_of(&rt, &key("question", ids[2])),
            "A decisão antiga, \"Autenticação via gh CLI\", vale para notas e api. Em notas ela continua?"
        );
        assert_eq!(
            text_of(&rt, &format!("{}-0", key("option", ids[2]))),
            "Muda só em api"
        );
        assert_eq!(
            text_of(&rt, &format!("{}-1", key("option", ids[2]))),
            "Muda nos dois"
        );
        assert_eq!(
            text_of(&rt, &key("answer-text", ids[2])),
            "Escrever resposta"
        );

        // 14h02: the open card with the decision swap and the footer.
        let r = |part: &str, i: usize| format!("{}-{i}", key(part, ids[3]));
        assert!(rt.find(&key("result", ids[3])).is_some());
        assert_eq!(text_of(&rt, &r("kind", 0)), "Decisão");
        assert_eq!(
            text_of(&rt, &r("meta", 0)),
            "em notas · substitui a decisão de 02/12"
        );
        assert_eq!(text_of(&rt, &r("rem", 0)), "−");
        assert_eq!(
            text_of(&rt, &format!("{}-text", r("rem", 0))),
            "Banco: Postgres"
        );
        assert_eq!(text_of(&rt, &r("add", 0)), "+");
        assert_eq!(
            text_of(&rt, &format!("{}-text", r("add", 0))),
            "Banco: SQLite (Postgres era exagero)"
        );
        assert_eq!(text_of(&rt, &r("kind", 1)), "Tarefa");
        assert_eq!(
            text_of(&rt, &r("meta", 1)),
            "em notas · João · até sex 25/12"
        );
        assert_eq!(text_of(&rt, &r("what", 1)), "Rever a migração para SQLite");
        assert_eq!(text_of(&rt, &key("via", ids[3])), "Sonnet via Claude Code");
        assert!(top(&rt, &r("add", 0)) > top(&rt, &r("rem", 0)));
        // The old one struck through over the red; the new one, with no strike, over the
        // green.
        let light = crate::theme::theme(false);
        let rem = format!("{}-text", r("rem", 0));
        let add = format!("{}-text", r("add", 0));
        assert_eq!(el(&rt, &r("rem", 0)).fill.hex(), light.removed_bg.hex());
        assert_eq!(el(&rt, &r("add", 0)).fill.hex(), light.added_bg.hex());
        assert!(struck(&rt, &rem), "the old one struck through");
        assert!(!struck(&rt, &add), "the new one without a strike");
        // `.chip` without extra margin: the 14h02 note fits on one line at 1280.
        assert_eq!(rt.presented(&key("text", ids[3])).unwrap().0[3], 24.0);

        // 14h03: waiting, with the ring spinning.
        assert_eq!(text_of(&rt, &key("waiting", ids[4])), "Organizando");
        assert!(rt.find(&key("spin", ids[4])).is_some());
        let chat = chat_of(&rt);
        assert_eq!(
            chat.stream.cards.last().unwrap().state,
            MessageState::Waiting
        );
    }

    #[test]
    fn the_stream_speaks_english_with_24_hour_times() {
        let notes = board_01();
        let ids = last_five(&notes);
        let inbox = id_of(&notes.chat(), "lembrar de renovar o domínio");
        let mut s = crate::testing::chat_state(notes.chat());
        s.lang = crate::i18n::Lang::En;
        let rt = crate::testing::rt(s);
        assert_eq!(text_of(&rt, &key("time", ids[3])), "14:02");
        assert_eq!(text_of(&rt, "day-2026-12-18"), "Today · Dec 18");
        assert_eq!(
            text_of(&rt, &key("summary", ids[0])),
            "Completed a task in api"
        );
        assert_eq!(text_of(&rt, &key("failed", ids[1])), "Not organized");
        assert_eq!(
            text_of(&rt, &key("reason", ids[1])),
            "no response from Claude Code"
        );
        assert_eq!(
            text_of(&rt, &key("summary", inbox)),
            "Saved as a task in Notes without a project"
        );
        assert_eq!(text_of(&rt, &key("answer-text", ids[2])), "Write an answer");
        assert_eq!(
            text_of(&rt, &format!("{}-0", key("meta", ids[3]))),
            "in notas · replaces the decision from Dec 2"
        );
        assert_eq!(text_of(&rt, &key("waiting", ids[4])), "Organizing");
    }

    #[test]
    fn only_the_newest_organized_message_opens_its_card_and_a_click_opens_an_older_one() {
        let notes = board_01();
        let ids = last_five(&notes);
        let mut rt = chat_rt(notes.chat());
        let open: Vec<_> = chat_of(&rt)
            .stream
            .cards
            .iter()
            .filter(|c| rt.find(&key("result", c.message.id)).is_some())
            .map(|c| c.message.id)
            .collect();
        assert_eq!(open, [ids[3]], "only the newest organized");
        rt.click(&key("open", ids[0]));
        rt.frame(0.016);
        assert!(rt.find(&key("result", ids[0])).is_some(), "the click opens");
        assert!(rt.find(&key("open", ids[0])).is_none());
        assert!(
            rt.find(&key("result", ids[3])).is_some(),
            "the newest stays open"
        );
    }

    #[test]
    fn a_message_with_no_items_shows_the_compact_line_and_the_newest_undone_one_its_dimmed_card() {
        let notes = Notes::new();
        notes.project("notas");
        let empty = notes.note("bom dia, nada a guardar", Some(Ok(reply(&[], &[], None))));
        let undone = notes.note(
            "ideia: tema escuro #notas",
            Some(Ok(reply(
                &[item("idea", "Tema escuro", &["notas"])],
                &[],
                None,
            ))),
        );
        notes.undo(undone);
        let rt = chat_rt(notes.chat());
        assert!(rt.find(&key("result", empty)).is_none(), "no empty card");
        assert!(rt.find(&key("open", empty)).is_none(), "nothing to open");
        assert_eq!(text_of(&rt, &key("summary", empty)), "Salva sem itens");
        // Board 07: the undone one opens dimmed, with "Refazer".
        assert!(rt.find(&key("result", undone)).is_some());
        assert_eq!(text_of(&rt, &key("redo", undone)), "Restaurar");
        let notes2 = Notes::new();
        let older = notes2.note(
            "ideia: tema escuro",
            Some(Ok(reply(&[item("idea", "Tema escuro", &[])], &[], None))),
        );
        notes2.undo(older);
        notes2.note(
            "bom dia",
            Some(Ok(reply(&[item("fact", "Bom dia", &[])], &[], None))),
        );
        let rt = chat_rt(notes2.chat());
        assert_eq!(text_of(&rt, &key("summary", older)), "Itens excluídos");
        assert_eq!(text_of(&rt, &key("open", older)), "abrir", "opens to redo");
    }

    #[test]
    fn a_card_changed_in_the_store_is_drawn_again_after_a_reload() {
        let notes = Notes::new();
        notes.project("notas");
        let id = notes.note(
            "ideia: tema escuro #notas",
            Some(Ok(reply(
                &[item("idea", "Tema escuro", &["notas"])],
                &[],
                None,
            ))),
        );
        let chat = notes.chat();
        // The re-read clock stopped at the time of the first read: nothing in the flow's
        // key changes besides its version.
        let same_time = ibid_core::testing::FixedClock::at(&chat.shell.now.to_rfc3339());
        let mut rt = chat_rt(chat);
        assert!(rt.find(&key("result", id)).is_some());
        // Same number of cards: only the flow's version says it changed.
        notes.undo(id);
        let mut fresh =
            crate::load::load_chat(notes.store(), &same_time, crate::load::PAGE).unwrap();
        // As the worker reads: the same program and the same time zone as before.
        fresh.shell.provider = Some("claude".into());
        fresh.shell.tz = chat_of(&rt).shell.tz;
        rt.update(move |s, tx| {
            crate::events::apply(s, tx, crate::worker::Event::Loaded(Box::new(fresh)));
        });
        rt.frame(0.016);
        // The newest, undone: the dimmed card with "Refazer" (board 07).
        assert!(rt.find(&key("redo", id)).is_some());
    }

    #[test]
    fn a_long_paragraph_without_line_breaks_is_clamped_too() {
        for word in ["água-viva-", "migração "] {
            let notes = Notes::new();
            let long = word.repeat(4000 / word.chars().count());
            let id = notes.note(&long, None);
            let mut rt = chat_rt(notes.chat());
            assert_eq!(text_of(&rt, &key("show-all", id)), "Mostrar tudo", "{word}");
            let h = rt.presented(&key("text", id)).unwrap().0[3];
            assert!(h <= 72.0 + 0.5, "{word}: three lines of 24: {h}");
            click(&mut rt, &key("show-all", id));
            assert!(rt.presented(&key("text", id)).unwrap().0[3] > 72.0);
        }
    }

    #[test]
    fn a_superseded_line_says_when_and_leads_to_the_new_one_open_and_on_screen() {
        let notes = crate::sample::sheet_07();
        let chat = notes.chat();
        let old = id_of(&chat, "banco vai ser postgres #notas");
        let new = id_of(&chat, "mudamos pra sqlite, postgres era exagero #notas");
        let mut rt = chat_rt(chat);
        assert_eq!(
            text_of(&rt, &key("superseded", old)),
            "Substituída em 18/12"
        );
        assert_eq!(text_of(&rt, &key("open", old)), "ver a nova");
        click(&mut rt, &key("open", old));
        for _ in 0..30 {
            rt.frame(0.05);
        }
        assert!(rt.find(&key("result", new)).is_some(), "the new one open");
        let (msg, stream) = (
            rt.presented(&key("msg", new)).unwrap().0,
            rt.presented("stream").unwrap().0,
        );
        assert!(
            msg[1] >= stream[1] - 1.0 && msg[1] < stream[1] + stream[3],
            "the new one in view: {msg:?} {stream:?}"
        );
    }

    #[test]
    fn see_the_new_one_scrolls_to_it_when_it_is_off_screen() {
        let notes = Notes::new();
        notes.project("notas");
        let ok = |items: &[crate::sample::Item], rel: &[(&str, usize, &str)]| {
            Some(Ok(reply(items, rel, None)))
        };
        let old = notes.note(
            "banco vai ser postgres #notas",
            ok(&[item("decision", "Banco: Postgres", &["notas"])], &[]),
        );
        for i in 0..20 {
            // Organized with no items: a waiting note would take the next one's answer.
            notes.note(&format!("nota {i}: a migração não é só ação"), ok(&[], &[]));
        }
        let new = notes.note(
            "mudamos pra sqlite #notas",
            ok(
                &[item("decision", "Banco: SQLite", &["notas"])],
                &[("supersedes", 0, "k1")],
            ),
        );
        for i in 20..40 {
            notes.note(&format!("nota {i}: água viva"), ok(&[], &[]));
        }
        let mut rt = chat_rt(notes.chat());
        rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
        rt.frame(0.016);
        rt.frame(0.016);
        let stream = rt.presented("stream").unwrap().0;
        let on_screen = |rt: &rune::Runtime<crate::state::State>, k: &str| {
            rt.presented(k)
                .is_some_and(|(r, ..)| r[1] + r[3] > stream[1] && r[1] < stream[1] + stream[3])
        };
        assert!(on_screen(&rt, &key("open", old)), "the old one in view");
        assert!(!on_screen(&rt, &key("msg", new)), "the new one off screen");
        // `rt.click` aims where the piece was before scrolling: it presses where it is
        // drawn.
        let [x, y, w, h] = rt.presented(&key("open", old)).unwrap().0;
        rt.pointer_down(x + w / 2.0, y + h / 2.0);
        rt.pointer_up(x + w / 2.0, y + h / 2.0);
        for _ in 0..60 {
            rt.frame(0.05);
        }
        assert!(
            chat_of(&rt).stream.expanded.contains(&new),
            "the click opened the new one"
        );
        assert!(
            on_screen(&rt, &key("msg", new)),
            "the new one in view after the click"
        );
    }

    #[test]
    fn an_old_card_opened_shows_the_superseded_tag() {
        let notes = crate::sample::sheet_07();
        let mut chat = notes.chat();
        let old = id_of(&chat, "banco vai ser postgres #notas");
        chat.stream.expanded.insert(old);
        let rt = chat_rt(chat);
        let part = |p: &str| format!("{}-0", key(p, old));
        assert_eq!(text_of(&rt, &part("state")), "Substituída em 18/12");
    }

    #[test]
    fn an_old_card_opened_shows_items_that_no_longer_hold_with_their_quiet_tag() {
        let notes = Notes::new();
        notes.project("api");
        notes.at("2026-12-17T15:00:00Z");
        let first = notes.note(
            "#api corrigir o login",
            Some(Ok(reply(
                &[item("task", "Corrigir o login", &["api"])],
                &[],
                None,
            ))),
        );
        notes.at("2026-12-18T15:00:00Z");
        notes.note(
            "o login voltou #api",
            Some(Ok(reply(
                &[item("fact", "O login voltou", &["api"])],
                &[("concludes", 0, "k1")],
                None,
            ))),
        );
        let mut rt = chat_rt(notes.chat());
        click(&mut rt, &key("open", first));
        let part = |p: &str, i: usize| format!("{}-{i}", key(p, first));
        assert_eq!(text_of(&rt, &part("state", 0)), "Concluída em 18/12");
        assert!(
            rt.find(&part("state", 1)).is_none(),
            "what is valid stays without a label"
        );
        let light = crate::theme::theme(false);
        assert_eq!(
            el(&rt, &part("what", 0)).text_color.unwrap().hex(),
            light.text_muted.hex()
        );
    }

    #[test]
    fn days_and_today_follow_the_local_clock_not_utc() {
        let notes = Notes::new();
        // 23h30 at -03:00 is 02h30 the next day in UTC.
        notes.at("2026-12-18T02:30:00Z");
        let late = notes.note("fim do dia: migração revista", None);
        notes.at("2026-12-18T02:50:00Z");
        let rt = chat_rt(notes.chat());
        assert_eq!(text_of(&rt, &key("time", late)), "23h30");
        assert_eq!(text_of(&rt, "day-2026-12-17"), "Hoje · 17/12");
        assert!(rt.find("day-2026-12-18").is_none());
    }

    #[test]
    fn the_top_asks_for_nothing_when_there_is_nothing_above() {
        let notes = Notes::new();
        for i in 0..40 {
            notes.note(&format!("nota {i}: ação"), None);
        }
        let mut rt = chat_rt(notes.chat());
        assert!(!chat_of(&rt).stream.more_above);
        rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(
            !chat_of(&rt).stream.loading_older,
            "no earlier ones, no request"
        );
    }

    #[test]
    fn twelve_items_show_three_and_a_link_that_shows_all_twelve() {
        let notes = Notes::new();
        notes.project(crate::sample::SITE);
        let id = meeting(&notes);
        let mut rt = chat_rt(notes.chat());
        let claim = |i: usize| format!("{}-{i}", key("claim", id));
        assert!(rt.find(&claim(2)).is_some());
        assert!(rt.find(&claim(3)).is_none());
        assert_eq!(text_of(&rt, &key("show-more", id)), "Mostrar mais 9 itens");
        click(&mut rt, &key("show-more", id));
        assert!(rt.find(&claim(11)).is_some());
        assert!(rt.find(&key("show-more", id)).is_none());
    }

    #[test]
    fn a_412_line_note_is_clamped_with_show_all() {
        let notes = Notes::new();
        notes.project("infra");
        let id = notes.note(
            &long_log(),
            Some(Ok(reply(
                &[item(
                    "fact",
                    "O deploy na Fly falha no healthcheck",
                    &["infra"],
                )],
                &[],
                None,
            ))),
        );
        let mut rt = chat_rt(notes.chat());
        assert_eq!(
            text_of(&rt, &key("show-all", id)),
            "Mostrar tudo (412 linhas)"
        );
        let clamped = rt.presented(&key("text", id)).unwrap().0[3];
        assert!(clamped <= 72.0 + 0.5, "three lines of 24: {clamped}");
        click(&mut rt, &key("show-all", id));
        assert_eq!(text_of(&rt, &key("text", id)).lines().count(), 412);
        assert!(rt.find(&key("show-all", id)).is_none());
    }

    #[test]
    fn messages_on_two_days_get_two_dividers() {
        let notes = Notes::new();
        notes.at("2026-12-17T21:00:00Z");
        notes.note("ontem: migração adiada", None);
        notes.at("2026-12-18T15:00:00Z");
        notes.note("hoje: não é só trocar o banco", None);
        notes.at("2026-12-18T15:30:00Z");
        let last = notes.note("água viva na praia", None);
        let rt = chat_rt(notes.chat());
        let (msg, stream) = (
            rt.presented(&key("msg", last)).unwrap().0,
            rt.presented("stream").unwrap().0,
        );
        assert!(
            stream[1] + stream[3] - (msg[1] + msg[3]) <= 24.0 + 1.0,
            "few messages stay at the end, next to the field: {msg:?} {stream:?}"
        );
        let days: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("day-")))
            .map(|e| e.key.unwrap())
            .collect();
        assert_eq!(days, ["day-2026-12-17", "day-2026-12-18"]);
        assert_eq!(text_of(&rt, "day-2026-12-17"), "Ontem · 17/12");
        assert_eq!(text_of(&rt, "day-2026-12-18"), "Hoje · 18/12");
    }

    #[test]
    fn reaching_the_top_asks_for_older_ones_and_they_arrive_without_moving_the_view() {
        let notes = Notes::new();
        let ids: Vec<_> = (0..120)
            .map(|i| {
                notes.note(
                    &format!("nota {i}: a migração não é só trocar o banco"),
                    None,
                )
            })
            .collect();
        let mut rt = chat_rt(notes.chat());
        assert!(!chat_of(&rt).stream.loading_older);
        rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(
            chat_of(&rt).stream.loading_older,
            "at the top, asks for the earlier ones"
        );
        let first = key("msg", ids[70]);
        let before = top(&rt, &first);
        let older = load_older(notes.store(), ids[70], PAGE).unwrap();
        rt.update(move |s, tx| apply_older(s, tx, older, PAGE));
        rt.frame(0.016);
        rt.frame(0.016);
        let chat = chat_of(&rt);
        assert_eq!(chat.stream.cards.len(), 100);
        assert_eq!(chat.stream.cards[0].message.id, ids[20]);
        assert!(!chat.stream.loading_older);
        let after = top(&rt, &first);
        assert!(
            (after - before).abs() < 1.0,
            "the same message in the same place: {before} → {after}"
        );
    }

    #[test]
    fn scrolled_up_shows_jump_to_the_latest_which_goes_back_down() {
        let notes = Notes::new();
        let ids: Vec<_> = (0..60)
            .map(|i| notes.note(&format!("nota {i}: ação"), None))
            .collect();
        let mut rt = chat_rt(notes.chat());
        assert!(rt.find("jump").is_none(), "at the end, without the button");
        rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 400.0));
        rt.frame(0.016);
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "jump"), "Ir para a última");
        click(&mut rt, "jump");
        for _ in 0..60 {
            rt.frame(0.05);
        }
        assert!(rt.find("jump").is_none(), "back at the end");
        let last = rt.presented(&key("msg", ids[59])).unwrap().0;
        let stream = rt.presented("stream").unwrap().0;
        assert!(
            last[1] + last[3] <= stream[1] + stream[3] + 1.0,
            "the last one in view"
        );
    }
}
