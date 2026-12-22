//! `.item`: the row of an item in a list — the text, at the end the date or deadline and who, and
//! below what else the person needs to know about it (what it replaces, the question it waits on,
//! the overdue notice; in what is no longer valid, why).

use chrono::{FixedOffset, NaiveDate};
use ibid_core::card::CardLine;
use ibid_core::ids::MessageId;
use ibid_core::image::{cited, without_trailing_markers};
use ibid_core::model::{Claim, ClaimKind};
use ibid_core::state::Standing;
use ibid_core::tags::{TagKind, tag_spans};
use rune::{El, Span, Tx, col, rich, row, text};

use crate::i18n::{Ended, T};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};
use crate::view::complete::check;
use crate::view::parts::{Tag, chip, kind_tag, link, tag, thumb_button};

/// How the row appears.
pub(crate) struct RowLook {
    /// Chosen by keyboard or click: the chosen background, nothing more.
    pub selected: bool,
    /// No longer valid: the text struck through and, below, why.
    pub past: bool,
    /// The possibly-overdue label, already written.
    pub stale: Option<String>,
    pub today: NaiveDate,
    /// The person's time zone: the day of each date.
    pub tz: FixedOffset,
    /// The open question a pending one waits on, that this row can show; `true`: it is showing.
    pub asks: Option<(MessageId, bool)>,
    /// Completing it was asked and not answered yet.
    pub busy: bool,
    /// «Por data»: the row starts with its kind as a tag (the groups by kind already say it).
    pub kind: bool,
    /// The thumbnails of the images the text cites (`shots`).
    pub shots: Option<El>,
}

impl RowLook {
    fn day(&self, c: &Claim) -> NaiveDate {
        c.created_at.with_timezone(&self.tz).date_naive()
    }
}

/// The start of a text, on a single line, with an ellipsis after `max` letters. `text` without the
/// project tags at the end (`… #site`): the note written on the page carries its own at the end,
/// and the page row already says which project it belongs to.
pub(crate) fn without_trailing_projects(text: &str) -> &str {
    let mut end = text.trim_end();
    while let Some((r, _)) = tag_spans(end)
        .into_iter()
        .rfind(|(r, k)| *k == TagKind::Project && r.end == end.len())
    {
        end = end[..r.start].trim_end();
    }
    if end.is_empty() { text } else { end }
}

pub(crate) fn start_of(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

/// The text with the cited issues and PRs (`#44`, `dono/repo#41`) as chips.
pub(crate) fn with_chips(t: &Theme, body: &str) -> El {
    let pills: Vec<_> = tag_spans(body)
        .into_iter()
        .filter(|(_, k)| matches!(k, TagKind::Item | TagKind::BareItem))
        .map(|(r, _)| (r, chip(t)))
        .collect();
    text(body.to_owned()).pills(pills)
}

/// The images the text of `line` cites, as small thumbnails that open the viewer; `key` starts
/// their keys. None when it cites none.
pub(crate) fn shots(s: &State, t: &Theme, tr: &T, key: &str, line: &CardLine) -> Option<El> {
    let note = line.claim.message;
    let total = line.images.len();
    let at = cited(&line.claim.text, total);
    if at.is_empty() {
        return None;
    }
    let each = at.into_iter().map(|i| {
        let key = format!("{key}-shot-{i}");
        let (images, back) = (line.images.clone(), key.clone());
        let px = s.chat.stream.thumbs.get(&line.images[i]);
        thumb_button(
            t,
            &key,
            &tr.open_image(i + 1, total),
            px.and_then(Option::as_ref),
            move |s: &mut State, tx: &mut Tx| {
                crate::screens::viewer::open_from(s, tx, note, images.clone(), i, back.clone());
            },
        )
        .w(size::SHOT_W)
        .h(size::SHOT_H)
    });
    // Three a line: a note with many images does not squeeze the text.
    Some(
        row()
            .key(format!("{key}-shots"))
            .flex_wrap()
            .justify_end()
            .gap(space::S8)
            .max_w(3.0 * size::SHOT_W + 2.0 * space::S8)
            .children(each),
    )
}

/// The text of `line` as a row shows it: the images it ends with are thumbnails beside it.
pub(crate) fn shown_text(line: &CardLine) -> &str {
    without_trailing_markers(&line.claim.text, line.images.len())
}

/// The row of item `line`, with key `key`; the parts have key `{key}-<parte>`.
pub(crate) fn item_row(t: &Theme, tr: &T, key: &str, line: &CardLine, mut look: RowLook) -> El {
    let part = |p: &str| format!("{key}-{p}");
    let c = &line.claim;
    let undone = look.past && line.standing == Standing::Retracted;
    let body = shown_text(line);
    let mut words = with_chips(t, body)
        .key(part("text"))
        .font(type_::BODY)
        .color(if look.past { t.text_muted } else { t.text })
        .wrap_anywhere()
        .grow(1.0)
        .min_w(0.0);
    if undone {
        words = words.strike(0, body.len(), Some(t.border_hover));
    }
    let due = tr.due_of(line, look.today);
    // The date a task is overdue since stands out from the rest of the line.
    let overdue = due
        .as_ref()
        .filter(|_| {
            !look.past && c.kind == ClaimKind::Task && c.due.is_some_and(|d| d < look.today)
        })
        .map(|d| Span::new(0, d.len()).color(t.warn_text));
    // Task: the deadline and who, or that nobody was tagged; the others, the day.
    let meta = if c.kind == ClaimKind::Task {
        let mut parts: Vec<String> = due.iter().cloned().collect();
        parts.extend(line.people.iter().cloned());
        if parts.is_empty() {
            tr.no_one().to_owned()
        } else {
            parts.join(tr.meta_sep())
        }
    } else if look.kind && !look.past {
        // «Por data»: the heading above already says the day.
        String::new()
    } else if look.day(c) == look.today {
        tr.today_lc().to_owned()
    } else {
        tr.date(look.day(c), look.today)
    };
    // An open task starts with the box that completes it. One waiting for an answer cannot be
    // completed yet: it keeps the place, so the texts line up.
    let task = c.kind == ClaimKind::Task && !look.past;
    let check = (task && line.standing == Standing::Current)
        .then(|| check(t, tr, key, c.id, &c.text, look.busy));
    let slot = || row().key(part("kind-slot")).items_center().gap(space::S4);
    // A fixed slot, so every row's text starts at the same place whatever the kind's word. The box
    // takes the place of a task's icon, which is an empty box too.
    let lead = if look.kind {
        let name = crate::i18n::kind_name(tr.0, c.kind).to_owned();
        let shown = check.is_none().then_some(c.kind);
        Some(
            slot()
                .min_w(size::KIND_SLOT)
                .h(type_::BODY.line_height)
                .children(check)
                .child(kind_tag(t, &part("kind"), shown, name)),
        )
    } else {
        task.then(|| {
            slot()
                .min_w(size::CONTROL_SM)
                .h(type_::BODY.line_height)
                .children(check)
        })
    };
    // What comes below starts under the text, not under what is in the slot.
    let indent = match (look.kind, task) {
        (true, _) => size::KIND_SLOT + space::S8,
        (false, true) => size::CONTROL_SM + space::S8,
        (false, false) => 0.0,
    };
    let head = row()
        .items_start()
        .gap(space::S8)
        .children(lead)
        .child(words)
        .children((!meta.is_empty()).then(|| {
            rich(meta, overdue.into_iter().collect())
                .key(part("meta"))
                .font(type_::ITEM_META)
                .color(t.text_muted)
                .max_w_frac(size::ITEM_META)
                .truncate()
        }))
        .children(look.shots.take());
    let mut item = col()
        .key(key)
        .min_h(size::ROW)
        .py(space::S4)
        .px(space::S8)
        .mx(-space::S8)
        .radius(radius::MD)
        .child(head);
    item = if look.selected {
        item.fill(t.tint_selected)
    } else {
        item.hover_fill(t.tint_hover)
    };
    let sub = |p: &str| {
        row()
            .key(part(p))
            .mt(space::S4)
            .pl(indent)
            .flex_wrap()
            .items_center()
            .gap(space::S8)
    };
    let small = |p: &str, s: String| {
        text(s)
            .key(part(p))
            .font(type_::SMALL)
            .color(t.text_muted)
            .min_w(0.0)
            .wrap()
    };
    if look.past {
        // The day it stopped being valid (the recorded relation or retraction).
        // No recorded day: the tag without a date, never a guessed one.
        let day = line
            .ended_at
            .map(|at| at.with_timezone(&look.tz).date_naive());
        let ended = |how| tr.ended(how, line.claim.kind, day, look.today);
        let why = match line.standing {
            Standing::SupersededBy(_) => Some((
                Tag::Neutral,
                ended(Ended::of(line).unwrap_or(Ended::Replaced)),
                // Moved: what is in its place is itself, in another project.
                line.replaced_by
                    .as_ref()
                    .filter(|_| !ibid_core::item_page::moved_away(line))
                    .map(|by| tr.replaced_by(&by.text)),
            )),
            Standing::ConcludedBy(_) => Some((
                Tag::Success,
                ended(Ended::Completed),
                if line.completed_by_hand() {
                    Some(tr.completed_by_you().to_owned())
                } else {
                    line.concluded_by
                        .as_ref()
                        .map(|by| tr.replaced_by(&by.text))
                },
            )),
            Standing::Retracted => Some((Tag::Neutral, ended(Ended::Undone), None)),
            Standing::Current | Standing::Pending(_) => None,
        };
        if let Some((kind, label, by)) = why {
            item = item.child(
                sub("past")
                    .child(tag(t, kind, &part("tag"), label))
                    .children(by.map(|b| small("why", b))),
            );
        }
        return item;
    }
    // Pending, not yet replaced anything: the row only says it waits for the answer.
    let replaces = match line.standing {
        Standing::Pending(_) => &[][..],
        _ => line.replaces.as_slice(),
    };
    match replaces {
        [] => {}
        [old] => {
            // Relative, like the row's own day: "de hoje" beside "hoje", never "de 21/12".
            let date = if look.day(old) == look.today {
                tr.today_lc().to_owned()
            } else {
                tr.date(look.day(old), look.today)
            };
            // The old text struck out under the line, like the chat's − / +: the eye compares the
            // two texts in place instead of reading a quote.
            let was = with_chips(t, &old.text)
                .key(part("replaced-text"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .strike(0, old.text.len(), Some(t.border_hover))
                .wrap_anywhere()
                .ml(indent)
                .min_w(0.0);
            item = item
                .child(
                    sub("sub-replaces").child(small("replaces", tr.replaces_from(old.kind, &date))),
                )
                .child(was);
        }
        many => {
            let dated: Vec<_> = many.iter().map(|c| (c.kind, look.day(c))).collect();
            item = item.child(
                sub("sub-replaces").child(small("replaces", tr.replaces(&dated, look.today))),
            );
        }
    }
    if let Standing::Pending(_) = line.standing {
        let mut s = sub("sub-pending").child(tag(
            t,
            Tag::Neutral,
            &part("pending"),
            tr.pending_tag().into(),
        ));
        if let Some((msg, open)) = look.asks {
            let label = if open {
                tr.answer_later()
            } else {
                tr.answer_here()
            };
            s = s
                .child(small("pending-why", tr.pending_why().into()))
                .child(
                    link(t, &part("answer"), label.into(), false)
                        .expanded(open)
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            crate::screens::project::toggle_answer(s, tx, msg);
                        }),
                );
        }
        item = item.child(s);
    }
    if let Some(stale) = look.stale {
        item = item.child(sub("sub-stale").child(tag(t, Tag::Warn, &part("stale"), stale)));
    }
    item
}
