//! What the model did with the message: the open card (`.result`) or the compact row
//! (`.result.compact`) of old messages.

use std::ops::Range;

use chrono::NaiveDate;
use ibid_core::card::{Card, CardLine};
use ibid_core::ids::ClaimId;
use ibid_core::model::{Author, Claim, INBOX_NAME};
use ibid_core::state::Standing;
use rune::{El, PillStyle, Tx, col, el, row, text};

use super::actions::{card_error, undo_key_acts, undo_target};
use super::message::{act, with_chat};
use super::parts::{Button, Tag, as_link, chip, link, strong, tag};
use super::picker;
use crate::i18n::{Ended, T, kind_name};
use crate::screens::picker::OnCards;
use crate::state::{Chat, State};
use crate::theme::{Theme, radius, size, space, type_};
use crate::worker::{Job, JobError};

/// What the dimmed state of the undone card uses: `.result.is-undone .what, .diff { opacity: .5 }`.
const UNDONE_OPACITY: f32 = 0.5;

/// With more items than this, the card shows the first ones and "Mostrar mais N itens".
const FIRST_ITEMS: usize = 3;

/// The name of a project as the person sees it: the reserved one is "Notas sem projeto".
fn project_name<'a>(tr: &T, name: &'a str) -> &'a str {
    if name == INBOX_NAME { tr.inbox() } else { name }
}

struct Days {
    tz: chrono::FixedOffset,
    today: NaiveDate,
}

impl Days {
    fn of(chat: &Chat) -> Self {
        Self {
            tz: chat.shell.tz,
            today: chat.shell.now.with_timezone(&chat.shell.tz).date_naive(),
        }
    }
    fn day(&self, c: &Claim) -> NaiveDate {
        c.created_at.with_timezone(&self.tz).date_naive()
    }
}

/// The open card: each item with its kind, where it ended up and what it swapped; in the foot, who
/// organized and "Desfazer". Undone, the dimmed items, when, what became valid again and "Refazer".
/// It also returns whether the foot already said the error of the last request (an undo that did
/// not work).
pub(crate) fn card(chat: &Chat, card: &Card, on: OnCards, t: &Theme, tr: &T) -> (El, bool) {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let days = Days::of(chat);
    let lines = &shown_lines(card);
    let all = chat.stream.all_items.contains(&id) || lines.len() <= FIRST_ITEMS;
    let shown = if all { lines.len() } else { FIRST_ITEMS };
    let mut result = col()
        .key(k("result"))
        .mt(space::S8)
        .border(size::STROKE, t.border)
        .radius(radius::LG)
        .clip_rounded(radius::LG);
    let mut told_on_line = false;
    for (i, line) in lines.iter().take(shown).enumerate() {
        let control = picker::line_control(chat, card, line, on.moved, t, tr);
        let error = picker::line_error(chat, card, line, t, tr);
        told_on_line |= error.is_some();
        let at = At {
            i,
            undone: card.undone,
            control,
            error,
        };
        result = result.child(claim(t, tr, &days, &k, line, at));
    }
    // Organized in this session: how long the model took ("Sonnet via Claude Code · 4 s").
    let via = card.lines.iter().find_map(|l| match &l.claim.author {
        Author::Model { provider, model } => Some(match chat.stream.took.get(&id) {
            Some(d) => format!(
                "{}{}{}",
                tr.via(provider, model),
                tr.meta_sep(),
                tr.seconds(d.as_secs())
            ),
            None => tr.via(provider, model),
        }),
        Author::User => None,
    });
    let mut foot = row()
        .key(k("foot"))
        .min_h(size::CONTROL)
        .items_center()
        .gap(space::S16)
        .py(space::S4)
        .pl(space::S16)
        .pr(space::S8)
        .fill(t.fill_1);
    if !lines.is_empty() {
        foot = foot.border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider);
    }
    if card.undone {
        // Board 07: «Excluída às 14h06», what became valid again and «Restaurar»; with an error
        // beside them, the foot wraps instead of pushing the button out.
        foot = foot.flex_wrap();
        if let Some(at) = card.undone_at {
            foot = foot.child(
                text(tr.undone_at(at.with_timezone(&chat.shell.tz).time()))
                    .key(k("undone-at"))
                    .font(strong(type_::SMALL))
                    .color(t.text),
            );
        }
        // Only what is valid now: what another note swapped later did not "become valid again".
        let back: Vec<&str> = card.holds_again.iter().map(|c| c.text.as_str()).collect();
        if !back.is_empty() {
            foot = foot.child(
                text(tr.holds_again(&back))
                    .key(k("back"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .min_w(0.0)
                    .wrap(),
            );
        }
        foot = foot.child(el().grow(1.0));
        let told = match chat.stream.card_errors.get(&id) {
            Some(e) => {
                foot = foot.children(card_error(chat, card, e, t, tr).parts(t));
                true
            }
            None => false,
        };
        foot = foot.child(
            Button::new(&k("redo"), tr.restore())
                .on_press(move |s: &mut State| {
                    act(s, id, Job::Redo(id));
                })
                .el(t),
        );
        return (result.child(foot), told || told_on_line);
    }
    // Board 07: an undo that did not work stays in the foot, in place of who organized and of
    // "Desfazer".
    if let Some(e @ (_, JobError::Undo(_))) = chat.stream.card_errors.get(&id) {
        return (
            result.child(foot.children(card_error(chat, card, e, t, tr).parts(t))),
            true,
        );
    }
    if let Some(via) = via {
        foot = foot.child(
            text(via)
                .key(k("via"))
                .font(type_::SMALL)
                .color(t.text_muted),
        );
    }
    foot = foot.child(el().grow(1.0));
    if !all {
        foot = foot.child(
            link(
                t,
                &k("show-more"),
                tr.show_more(lines.len() - FIRST_ITEMS),
                false,
            )
            .on_press(move |s: &mut State| {
                with_chat(s, |c| c.stream.all_items.insert(id));
            }),
        );
    }
    // «Desfazer» only on the note Ctrl Z undoes; an older one is deleted from its «⋯» menu.
    let undo = undo_target(chat)
        .is_some_and(|c| c.message.id == id)
        .then(|| {
            let undo_key = k("undo");
            let undo = Button::new(&undo_key, tr.undo()).on_press(move |s: &mut State| {
                act(s, id, Job::Undo(id));
            });
            // The shortcut shows only when the key acts.
            if undo_key_acts(chat) && !on.open {
                undo.cap(tr.ctrl_z()).el(t)
            } else {
                undo.el(t)
            }
        });
    (result.child(foot.children(undo)), told_on_line)
}

/// The items as the card shows them: the moved copy in place of the item it came from (with what it
/// replaced or concluded), and the moved item does not appear again. An undone card, the items
/// as they were.
pub(crate) fn shown_lines(card: &Card) -> Vec<CardLine> {
    let lines = if card.undone {
        &card.undone_lines
    } else {
        &card.lines
    };
    // A move's copy replaces an item of its own note (the model only replaces items of
    // earlier notes): by the relation, not by the state, which in an undone note is «retratado».
    let copy_of = |l: &CardLine| {
        lines.iter().find(|c| {
            c.claim.message == l.claim.message && c.replaces.iter().any(|r| r.id == l.claim.id)
        })
    };
    let copies: Vec<ClaimId> = lines
        .iter()
        .filter_map(copy_of)
        .map(|c| c.claim.id)
        .collect();
    lines
        .iter()
        .filter(|l| !copies.contains(&l.claim.id))
        .map(|origin| {
            let mut now = origin;
            while let Some(copy) = copy_of(now) {
                now = copy;
            }
            CardLine {
                replaces: origin.replaces.clone(),
                concludes: origin.concludes.clone(),
                ..now.clone()
            }
        })
        .collect()
}

/// `.result .claim`: the head (kind and where) and the text, or the `−old` / `+new` swap. Where the
/// row is in the card and what goes in it besides the item: the head's link or button and the error
/// line below.
struct At {
    i: usize,
    undone: bool,
    control: Option<El>,
    error: Option<El>,
}

fn claim(
    t: &Theme,
    tr: &T,
    days: &Days,
    k: &dyn Fn(&str) -> String,
    line: &CardLine,
    At {
        i,
        undone,
        control,
        error,
    }: At,
) -> El {
    let part = |p: &str| format!("{}-{i}", k(p));
    let mut meta: Vec<String> = Vec::new();
    if !line.projects.is_empty() {
        let names: Vec<&str> = line.projects.iter().map(|p| project_name(tr, p)).collect();
        meta.push(tr.in_projects(&names.join(tr.list_sep())));
    }
    meta.extend(line.people.iter().cloned());
    meta.extend(tr.due_of(line, days.today));
    let dated = |cs: &[Claim]| -> Vec<_> { cs.iter().map(|c| (c.kind, days.day(c))).collect() };
    if !line.replaces.is_empty() {
        meta.push(tr.replaces(&dated(&line.replaces), days.today));
    }
    if !line.concludes.is_empty() {
        meta.push(tr.concludes(&dated(&line.concludes), days.today));
    }
    // In an open old card, the item that is no longer valid carries the quiet label of its state.
    // The day it stopped being valid, the same as on the project page and in the panel.
    let day = line
        .ended_at
        .map(|at| at.with_timezone(&days.tz).date_naive());
    let kind = line.claim.kind;
    let ended = |how| tr.ended(how, kind, day, days.today);
    let state = match line.standing {
        Standing::SupersededBy(_) => Some(ended(Ended::of(line).unwrap_or(Ended::Replaced))),
        Standing::ConcludedBy(_) => Some(ended(Ended::Completed)),
        // The core removes undone items from the card: `Retracted` does not get here.
        Standing::Current | Standing::Pending(_) | Standing::Retracted => None,
    };
    let dim = if undone { UNDONE_OPACITY } else { 1.0 };
    let mut head = row()
        .items_baseline()
        .gap(space::S8)
        .child(
            row()
                .items_baseline()
                .gap(space::S4)
                .child(super::parts::kind_icon(t, line.claim.kind))
                .child(
                    text(kind_name(tr.0, line.claim.kind))
                        .key(part("kind"))
                        .font(strong(type_::SMALL))
                        .color(t.text),
                ),
        )
        .child(
            text(meta.join(tr.meta_sep()))
                .key(part("meta"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        );
    let quiet = state.is_some();
    if let Some(label) = state {
        head = head.child(tag(t, Tag::Neutral, &part("state"), label));
    }
    head = head.children(control);
    let at = (line.claim.message, line.claim.id);
    let mut item = col()
        .key(part("claim"))
        .py(space::S8)
        .px(space::S16)
        .on_hover_change(move |s: &mut State, on: bool, _: &mut Tx| {
            mark(s, at, on, |c| &mut c.stream.pointed);
        })
        .on_focus_within_change(move |s: &mut State, on: bool, _: &mut Tx| {
            mark(s, at, on, |c| &mut c.stream.focused_item);
        })
        .child(head);
    if i > 0 {
        item = item.border_sides([size::STROKE, 0.0, 0.0, 0.0], t.divider);
    }
    let item = if line.replaces.is_empty() {
        item.child(opens(
            t,
            text(line.claim.text.clone())
                .key(part("what"))
                .font(type_::SMALL)
                .color(if quiet { t.text_muted } else { t.text })
                .wrap()
                .mt(space::S4)
                .opacity(dim),
            line.claim.id,
            part("what"),
        ))
    } else {
        // `.diff`: mono 13/20; the old one struck through over the red, the new one over the green.
        // `.diff > div { gap: 8px }`: the sign and the text side by side; only the text is struck
        // through.
        let diff_row = |key: String, sign: &'static str, body: &str, fill, ink, struck: bool| {
            let mut words = text(body.to_owned())
                .key(format!("{key}-text"))
                .font(type_::MONO)
                .color(ink)
                .grow(1.0)
                .min_w(0.0)
                .wrap_anywhere();
            if struck {
                words = words.strike(0, body.len(), None);
            }
            row()
                .key(key)
                .py(size::DIFF_PAD)
                .px(space::S8)
                .gap(space::S8)
                .fill(fill)
                .child(text(sign).font(type_::MONO).color(ink))
                .child(words)
        };
        let mut diff = col()
            .key(part("diff"))
            .opacity(dim)
            .mt(space::S4)
            .radius(radius::SM)
            .clip_rounded(radius::SM);
        for (j, old) in line.replaces.iter().enumerate() {
            let key = if j == 0 {
                part("rem")
            } else {
                format!("{}-{j}", part("rem"))
            };
            diff = diff.child(diff_row(
                key,
                tr.removed_sign(),
                &old.text,
                t.removed_bg,
                t.removed_text,
                true,
            ));
        }
        diff = diff.child(
            opens(
                t,
                diff_row(
                    part("add"),
                    tr.added_sign(),
                    &line.claim.text,
                    t.added_bg,
                    t.added_text,
                    false,
                ),
                line.claim.id,
                part("add"),
            )
            .label(tr.with_item(tr.open_item(), &line.claim.text)),
        );
        item.child(diff)
    };
    item.children(error)
}

type ItemAt = (ibid_core::ids::MessageId, ClaimId);

/// The pointer or the focus entered or left item `at`: its «Mover de projeto» shows or hides.
fn mark(s: &mut State, at: ItemAt, on: bool, slot: fn(&mut Chat) -> &mut Option<ItemAt>) {
    with_chat(s, |c| {
        let slot = slot(c);
        if on {
            *slot = Some(at);
        } else if *slot == Some(at) {
            *slot = None;
        }
    });
}

/// The item's text on the card opens the item in the panel (role `link`, in Tab, Enter presses); on
/// closing, focus goes back to it.
fn opens(t: &Theme, el: El, id: ClaimId, key: String) -> El {
    as_link(t, el)
        .on_press(move |s: &mut State, tx: &mut Tx| crate::screens::item::open(s, tx, id, &key))
}

/// What the note turned into, in a few words: "Salva como tarefa", "Salva como 12 itens".
pub(crate) fn what_saved(card: &Card, tr: &T) -> String {
    match shown_lines(card).as_slice() {
        _ if card.undone => tr.undone().to_owned(),
        // Board 07: dismissing the question is not an undo; no "Refazer".
        [] if card.dismissed => format!(
            "{}{}{}",
            tr.saved_no_items(),
            tr.meta_sep(),
            tr.question_dismissed()
        ),
        // Its items left with their project («Excluídos»): they come back with it.
        [] if card.left_with_project => tr.items_in_deleted_project().to_owned(),
        [] => tr.saved_no_items().to_owned(),
        [one] => match one.concludes.first() {
            Some(done) => tr.concluded(done.kind),
            None => tr.saved_as(one.claim.kind),
        },
        many => tr.saved_items(many.len()),
    }
}

/// The compact row's sentence: what happened, where (the projects as chips) and what the person
/// answered. "Salva como tarefa em notas".
pub(crate) fn summary(card: &Card, t: &Theme, tr: &T) -> (String, Vec<(Range<usize>, PillStyle)>) {
    let what = what_saved(card, tr);
    let mut names: Vec<&str> = Vec::new();
    let lines = shown_lines(card);
    for p in lines.iter().flat_map(|l| &l.projects) {
        let p = project_name(tr, p);
        if !names.contains(&p) {
            names.push(p);
        }
    }
    let mut summary = what;
    let mut pills = Vec::new();
    if !names.is_empty() && !card.undone {
        summary.push_str(tr.in_word());
        for (i, n) in names.iter().enumerate() {
            if i > 0 {
                summary.push_str(tr.list_sep());
            }
            pills.push((summary.len()..summary.len() + n.len(), chip(t)));
            summary.push_str(n);
        }
    }
    // Board 07: the answered question stays on the row, with what the person answered.
    if let (false, Some((_, said))) = (card.undone, card.answered.last()) {
        summary.push_str(&tr.you_answered(said));
    }
    (summary, pills)
}

/// `.result.compact`: a row that says what happened and where, and "abrir".
pub(crate) fn compact(chat: &Chat, card: &Card, t: &Theme, tr: &T) -> El {
    let id = card.message.id;
    let k = |part: &str| format!("{part}-{}", id.0);
    let days = Days::of(chat);
    let sent = super::message::note_when(chat, card, tr);
    let (summary, pills) = summary(card, t, tr);
    let mut line = row()
        .key(k("compact"))
        .mt(space::S4)
        .items_center()
        .flex_wrap()
        .gap(space::S8)
        .child(
            text(summary)
                .key(k("summary"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .wrap()
                .pills(pills),
        );
    let lines = shown_lines(card);
    let replaced = lines.iter().find_map(|l| match l.standing {
        Standing::SupersededBy(_) => l.replaced_by.as_ref().map(|new| (l, new)),
        _ => None,
    });
    if let Some((l, new)) = replaced {
        let ended = l.ended_at.map_or_else(
            || days.day(new),
            |at| at.with_timezone(&days.tz).date_naive(),
        );
        let (msg, when) = (
            new.message,
            tr.superseded_on(l.claim.kind, ended, days.today),
        );
        // Board 07: the replaced one leads to the new one, open and in view.
        return line
            .child(tag(t, Tag::Neutral, &k("superseded"), when))
            .child(
                link(t, &k("open"), tr.open_new().into(), false)
                    .label(tr.with_note(tr.open_new(), &sent))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        with_chat(s, |c| c.stream.expanded.insert(msg));
                        tx.scroll_into_view(format!("msg-{}", msg.0));
                    }),
            );
    }
    if !card.lines.is_empty() || card.undone {
        line = line.child(
            link(t, &k("open"), tr.open_result().into(), false)
                .label(tr.with_note(tr.open_result(), &sent))
                .on_press(move |s: &mut State| {
                    with_chat(s, |c| c.stream.expanded.insert(id));
                }),
        );
    }
    line
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::MessageId;
    use ibid_core::state::Standing;
    use rune::{Key, Mods, Runtime};

    use crate::sample::{concluded, item, replaced, reply};
    use crate::state::State;
    use crate::testing::{CTRL, chat_of, click, el, key, press, settle, text_of, typ, with_model};

    fn card(rt: &Runtime<State>, id: MessageId) -> &ibid_core::card::Card {
        chat_of(rt)
            .stream
            .cards
            .iter()
            .find(|c| c.message.id == id)
            .unwrap()
    }

    #[test]
    fn a_note_whose_items_left_with_their_project_says_so_and_offers_no_restore() {
        let notes = crate::sample::Notes::new();
        notes.project("api");
        let id = notes.note(
            "no #api a água viva",
            Some(Ok(reply(
                &[item("fact", "Água viva no relatório", &["api"])],
                &[],
                None,
            ))),
        );
        let api = crate::sample::project_id(&notes, "api");
        pollster::block_on(ibid_core::usecases::delete_project(
            notes.store(),
            notes.clock(),
            api,
        ))
        .unwrap();
        let c = pollster::block_on(ibid_core::usecases::card_of(notes.store(), id))
            .unwrap()
            .unwrap();
        assert!(!c.undone, "not undone: no «Restaurar» on it");
        let tr = crate::i18n::T(crate::i18n::Lang::Pt);
        assert_eq!(super::what_saved(&c, &tr), "Itens num projeto excluído");
    }

    fn standing_of(rt: &Runtime<State>, id: MessageId) -> Standing {
        card(rt, id).lines[0].standing
    }

    /// The compose field in focus, by click.
    fn focus_field(rt: &mut Runtime<State>) {
        let (x, y) = rt.find("field").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
    }

    #[test]
    fn undo_by_button_dims_the_card_says_what_holds_again_and_redo_restores_it() {
        let (notes, old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        assert_eq!(text_of(&rt, &key("undo", new)), "Desfazer");
        assert_eq!(text_of(&rt, &format!("{}-cap", key("undo", new))), "Ctrl Z");
        click(&mut rt, &key("undo", new));
        settle(&mut rt, "desfeita", |rt| card(rt, new).undone);
        settle(&mut rt, "a antiga vale de novo", |rt| {
            standing_of(rt, old) == Standing::Current
        });
        assert!(
            rt.find(&key("result", new)).is_some(),
            "the card stays open"
        );
        assert_eq!(
            text_of(&rt, &key("undone-at", new)),
            "Itens excluídos às 14h06"
        );
        assert_eq!(
            text_of(&rt, &key("back", new)),
            "«Banco: Postgres» voltou a ficar ativo"
        );
        assert!(el(&rt, &format!("{}-0", key("claim", new))).opacity >= 0.99);
        let diff = el(&rt, &format!("{}-0", key("diff", new)));
        assert!((diff.opacity - 0.5).abs() < 0.01, "what was undone, dimmed");
        assert!(rt.find(&key("undo", new)).is_none());
        click(&mut rt, &key("redo", new));
        settle(&mut rt, "refeita", |rt| !card(rt, new).undone);
        settle(&mut rt, "a antiga substituída de novo", |rt| {
            matches!(standing_of(rt, old), Standing::SupersededBy(_))
        });
        assert!(rt.find(&key("undo", new)).is_some());
        assert!(rt.find(&key("undone-at", new)).is_none());
    }

    #[test]
    fn a_blocked_undo_shows_the_tag_and_the_note_and_changes_nothing() {
        let (notes, task, done) = concluded();
        let mut chat = notes.chat();
        chat.stream.expanded.insert(task);
        let (mut rt, _model) = {
            let (model, replies, _) = crate::testing::Scripted::new();
            let clock = ibid_core::testing::FixedClock::at("2026-12-18T17:06:00Z");
            let backend = crate::testing::TestBackend::new(notes.shared(), clock, Some(model));
            (crate::testing::worker_rt(chat, backend), replies)
        };
        assert!(
            rt.find(&key("undo", task)).is_none(),
            "«Desfazer» is only on the note Ctrl Z undoes"
        );
        click(&mut rt, &key("more", task));
        click(&mut rt, &key("menu-delete", task));
        settle(&mut rt, "o erro", |rt| {
            chat_of(rt).stream.card_errors.contains_key(&task)
        });
        assert_eq!(text_of(&rt, &key("blocked", task)), "Não excluída");
        assert_eq!(
            text_of(&rt, &key("blocked-why", task)),
            "outra nota já concluiu esta tarefa"
        );
        assert!(!card(&rt, task).undone, "nothing changed");
        assert!(matches!(standing_of(&rt, task), Standing::ConcludedBy(_)));
        click(&mut rt, &key("see-note", task));
        assert!(
            chat_of(&rt).stream.expanded.contains(&done),
            "the note that concluded, open"
        );
    }

    #[test]
    fn a_blocked_redo_names_the_newer_note_and_changes_nothing() {
        let (notes, _old, new) = replaced(false);
        notes.undo(new);
        let duck = notes.note(
            "não é só sqlite: vamos de duckdb #notas",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item("decision", "Banco: DuckDB", &["notas"])],
                &[("supersedes", 0, "k1")],
                None,
            ))),
        );
        let mut chat = notes.chat();
        chat.stream.expanded.insert(new);
        let (mut rt, _model) = {
            let (model, replies, _) = crate::testing::Scripted::new();
            let clock = ibid_core::testing::FixedClock::at("2026-12-18T17:10:00Z");
            let backend = crate::testing::TestBackend::new(notes.shared(), clock, Some(model));
            (crate::testing::worker_rt(chat, backend), replies)
        };
        click(&mut rt, &key("redo", new));
        settle(&mut rt, "o erro", |rt| {
            chat_of(rt).stream.card_errors.contains_key(&new)
        });
        assert_eq!(text_of(&rt, &key("blocked", new)), "Não restaurada");
        assert_eq!(
            text_of(&rt, &key("blocked-why", new)),
            "outra nota já substituiu o item que esta substituía"
        );
        assert!(card(&rt, new).undone, "nothing changed");
        click(&mut rt, &key("see-note", new));
        assert!(
            chat_of(&rt).stream.expanded.contains(&duck),
            "the newest note, open"
        );
    }

    #[test]
    fn ctrl_z_never_undoes_a_card_while_an_image_is_attached_or_an_answer_draft_is_open() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        focus_field(&mut rt);
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.attached.push(crate::attach::Attached {
                    id: 1,
                    image: crate::attach::Pending {
                        mime: "image/png",
                        bytes: std::sync::Arc::new(crate::sample::print_png(8, 8)),
                        name: Some("print da migração.png".into()),
                    },
                    thumb: None,
                });
            }
        });
        rt.frame(0.016);
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "with an attached image, nothing"
        );
        rt.update(|s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.attached.clear();
                c.composer.reading = 1;
            }
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "reading an image, nothing"
        );
        rt.update(move |s, _| {
            if let (crate::state::Screen::Chat, c) = (&s.screen, &mut s.chat) {
                c.composer.reading = 0;
                c.stream.drafts.insert(
                    new,
                    crate::state::Answering {
                        field: rune::TextEdit::new("resposta pela metade"),
                        open: false,
                    },
                );
            }
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            chat_of(&rt).stream.acting.is_empty(),
            "with a draft answer, nothing"
        );
        assert!(!card(&rt, new).undone);
    }

    #[test]
    fn ctrl_z_does_nothing_to_cards_while_the_newest_note_is_organizing() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, model) = with_model(&notes);
        focus_field(&mut rt);
        typ(&mut rt, "nota nova");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "organizando", |rt| {
            !chat_of(rt).stream.started.is_empty()
        });
        assert!(
            rt.find(&format!("{}-cap", key("undo", new))).is_none(),
            "no shortcut on an old card"
        );
        press(&mut rt, Key::Command('z'), CTRL);
        std::thread::sleep(std::time::Duration::from_millis(100));
        rt.frame(0.016);
        assert!(!card(&rt, new).undone, "the previous card stayed");
        model
            .send(crate::testing::Reply::Ok(reply(&[], &[], None)))
            .unwrap();
        settle(&mut rt, "organizada", |rt| {
            chat_of(rt).stream.cards[2].state == ibid_core::model::MessageState::Structured
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            !chat_of(&rt).stream.acting.is_empty(),
            "organized, Ctrl Z undoes again"
        );
    }

    #[test]
    fn ctrl_z_with_typed_text_undoes_the_typing_and_never_the_card() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, _model) = with_model(&notes);
        focus_field(&mut rt);
        typ(&mut rt, "abc");
        for _ in 0..3 {
            press(&mut rt, Key::Command('z'), CTRL);
        }
        assert_eq!(
            chat_of(&rt).composer.field.text,
            "",
            "Ctrl Z removed what was written"
        );
        assert!(!card(&rt, new).undone);
        // The empty field still has this note's history: the next Ctrl Z is still its own.
        press(&mut rt, Key::Command('z'), CTRL);
        std::thread::sleep(std::time::Duration::from_millis(150));
        rt.frame(0.016);
        assert!(!card(&rt, new).undone, "the card stayed");
        assert!(chat_of(&rt).stream.acting.is_empty(), "no undo request");
    }

    #[test]
    fn ctrl_z_with_an_empty_untouched_field_undoes_the_newest_card_and_ctrl_shift_z_redoes_it() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, model) = with_model(&notes);
        focus_field(&mut rt);
        press(&mut rt, Key::Command('z'), CTRL);
        settle(&mut rt, "desfeita", |rt| card(rt, new).undone);
        press(
            &mut rt,
            Key::Command('z'),
            Mods {
                shift: true,
                ..CTRL
            },
        );
        settle(&mut rt, "refeita", |rt| !card(rt, new).undone);
        // Submitting clears the field and its history: the next Ctrl Z goes back to being the
        // card's.
        typ(&mut rt, "nota nova");
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "salva", |rt| chat_of(rt).stream.cards.len() == 3);
        model
            .send(crate::testing::Reply::Ok(reply(&[], &[], None)))
            .unwrap();
        settle(&mut rt, "organizada sem itens", |rt| {
            chat_of(rt).stream.cards[2].state == ibid_core::model::MessageState::Structured
        });
        press(&mut rt, Key::Command('z'), CTRL);
        settle(&mut rt, "desfeita de novo", |rt| card(rt, new).undone);
    }

    #[test]
    fn the_ctrl_z_cap_shows_only_when_ctrl_z_would_act() {
        let (notes, _old, new) = replaced(false);
        let (mut rt, model) = with_model(&notes);
        assert!(
            rt.find(&format!("{}-cap", key("undo", new))).is_some(),
            "nothing written: the shortcut acts"
        );
        focus_field(&mut rt);
        typ(&mut rt, "nota nova: revisar a migração");
        assert!(
            rt.find(&format!("{}-cap", key("undo", new))).is_none(),
            "writing, Ctrl Z belongs to the field"
        );
        press(&mut rt, Key::Enter, Mods::default());
        settle(&mut rt, "salva", |rt| chat_of(rt).stream.cards.len() == 3);
        model
            .send(crate::testing::Reply::Ok(reply(
                &[item("task", "Revisar a migração", &["notas"])],
                &[],
                None,
            )))
            .unwrap();
        settle(&mut rt, "organizada", |rt| {
            chat_of(rt).stream.cards[2].state == ibid_core::model::MessageState::Structured
        });
        let newest = chat_of(&rt).stream.cards[2].message.id;
        assert!(
            rt.find(&format!("{}-cap", key("undo", newest))).is_some(),
            "field empty again: the shortcut comes back, on the newest card"
        );
    }
}
