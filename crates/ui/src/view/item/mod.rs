//! The item panel (board `item/01`, option A): the bar with the kind and the state, the body that
//! scrolls (the text, the notice, the facts, the note it came from and the history) and the foot
//! with the actions. In the wide window, a 384 column on the right; in the narrow one, on top of
//! the screen, from the right edge.

mod actions;
mod edit;
mod history;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod tests;

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use ibid_core::item_page::{
    HistoryStep, ItemAction, ItemPage, Step, edited_away, edited_from, moved_away, moved_from,
};
use ibid_core::model::{ClaimKind, INBOX_NAME};
use ibid_core::state::Standing;
use rune::tok::TextStyle;
use rune::{El, ScrollSpec, Tx, col, el, row, text};

use super::parts::{Tag, chip, icon_button, kbd, link, strong, tag};
use crate::i18n::{Ended, T, kind_name};
use crate::icons;
use crate::screens::item::{self, ItemPanel, KEY};
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::JobError;

pub(crate) use actions::said_failed;

/// `.panel .lead`: 20/32 regular.
const LEAD: TextStyle = TextStyle {
    weight: type_::REGULAR,
    ..type_::TITLE
};

/// `.facts`: 13 on the 24 line; the names column is 80.
const FACT_LABEL: f32 = 80.0;

/// `.origin .text.is-clamped`: three lines of 24 (72 px).
const ORIGIN_LINES: usize = 3;

/// The width of the text of the note it came from: the panel minus 24 on each side and 16 on each
/// side inside the box.
const ORIGIN_W: f32 = size::PANEL - 2.0 * space::S24 - 2.0 * space::S16;

/// The note it came from goes past three lines in its column, measured as Rune lays it out:
/// «Mostrar tudo».
fn origin_long(text: &str) -> bool {
    let (_, h) = rune::text::measure(text, &[], type_::BODY, Some(ORIGIN_W));
    h > ORIGIN_LINES as f32 * type_::BODY.line_height + 0.5
}

/// What a link in the notice does.
type Press = Box<dyn Fn(&mut State, &mut Tx)>;

/// Today's date and the time zone, for the panel's dates.
pub(super) struct Days {
    pub tz: FixedOffset,
    pub today: NaiveDate,
}

impl Days {
    fn of(s: &State) -> Self {
        let tz = s.chat.shell.tz;
        Self {
            tz,
            today: s.chat.shell.now.with_timezone(&tz).date_naive(),
        }
    }

    fn day(&self, at: DateTime<Utc>) -> NaiveDate {
        at.with_timezone(&self.tz).date_naive()
    }
}

/// The newest step that `f` accepts.
fn newest(page: &ItemPage, f: impl Fn(&Step) -> bool) -> Option<&HistoryStep> {
    page.steps.iter().find(|s| f(&s.what))
}

/// The name of a project as the person sees it.
fn shown<'a>(tr: &T, name: &'a str) -> &'a str {
    if name == INBOX_NAME { tr.inbox() } else { name }
}

/// The open panel: in the wide window, the column beside the screen; in the narrow one, on top,
/// with the scrim behind and focus trapped in it.
pub(crate) fn view(s: &State, p: &ItemPanel, t: &Theme, tr: &T, narrow: bool) -> El {
    let kind = p.page.as_ref().map(|pg| pg.line.claim.kind);
    let label = tr.panel_label(kind.map_or("", |k| kind_name(tr.0, k)));
    let mut panel = col()
        .key(KEY)
        .label(label)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .w(size::PANEL)
        .h_full()
        .min_h(0.0)
        .fill(t.surface)
        .child(bar(s, p, t, tr, false));
    if let Some(page) = &p.page {
        panel = panel
            .child(body(s, p, page, t, tr))
            .children(actions::foot(s, p, page, t, tr));
    } else {
        panel = panel.child(el().grow(1.0));
    }
    if !narrow {
        return panel
            .role("complementary")
            .border_sides([0.0, 0.0, 0.0, size::STROKE], t.divider);
    }
    let panel = panel
        .role("dialog")
        .pin(None, Some(0.0), Some(0.0), Some(0.0))
        .modal_tx(true, item::close)
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong);
    el().key("item-scrim")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(t.overlay)
                .a11y_hidden(),
        )
        .child(panel)
}

/// The item as a page (Ajustes › Aparência › «Em página», or «Abrir em página»): the same bar, body
/// and foot in the content column, in place of the screen it opened from.
pub(crate) fn page(s: &State, p: &ItemPanel, t: &Theme, tr: &T) -> El {
    let kind = p.page.as_ref().map(|pg| pg.line.claim.kind);
    let label = tr.panel_label(kind.map_or("", |k| kind_name(tr.0, k)));
    let mut column = col()
        .w_full()
        .max_w(crate::screens::width::content(&s.chat.shell))
        .h_full()
        .min_h(0.0)
        .child(bar(s, p, t, tr, true));
    if let Some(pg) = &p.page {
        column = column
            .child(body(s, p, pg, t, tr))
            .children(actions::foot(s, p, pg, t, tr));
    }
    col()
        .key(KEY)
        .role("region")
        .label(label)
        .focusable(true)
        .tab_index(-1)
        .no_focus_ring()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .items_center()
        .fill(t.surface)
        .child(column)
}

/// `.panel .bar`: the kind, the state, «Abrir em página», the `Esc` key and «Fechar o painel»; as
/// a page, «Voltar» (`Esc`) first and «Mostrar ao lado» at the end.
fn bar(s: &State, p: &ItemPanel, t: &Theme, tr: &T, as_page: bool) -> El {
    let mut bar = row()
        .key("item-bar")
        .h(space::S48)
        .pl(if as_page { space::S16 } else { space::S24 })
        .pr(space::S8)
        .items_center()
        .gap(space::S8)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider);
    if as_page {
        bar = bar
            .child(
                link(t, "item-back", tr.back().into(), false)
                    .on_press(|s: &mut State, tx: &mut Tx| item::close(s, tx)),
            )
            .child(kbd(t, tr.esc()))
            .child(el().w(space::S8));
    }
    if let Some(page) = &p.page {
        let kind = page.line.claim.kind;
        bar = bar
            .child(
                text(kind_name(tr.0, kind))
                    .key("item-kind")
                    .font(strong(type_::SMALL))
                    .color(t.text),
            )
            .child(state(s, page, t, tr));
    }
    let bar = bar.child(el().grow(1.0));
    if as_page {
        return bar.child(
            icon_button(t, item::COLLAPSE, &icons::COLLAPSE, tr.show_beside())
                .help(tr.show_beside())
                .on_press(|s: &mut State, tx: &mut Tx| item::collapse(s, tx)),
        );
    }
    bar.child(
        icon_button(t, item::EXPAND, &icons::EXPAND, tr.open_as_page())
            .help(tr.open_as_page())
            .on_press(|s: &mut State, tx: &mut Tx| item::expand(s, tx)),
    )
    .child(kbd(t, tr.esc()))
    .child(
        icon_button(t, "item-close", &icons::CLOSE, tr.close_panel())
            .on_press(|s: &mut State, tx: &mut Tx| item::close(s, tx)),
    )
}

/// The state in the bar: «aberta» / «valendo» in gray, or the label of what took the item out of
/// force, with the day it stopped being valid (the same as on the project page).
fn state(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let line = &page.line;
    let kind = line.claim.kind;
    let ended = |how| tr.ended(how, kind, line.ended_at.map(|at| days.day(at)), days.today);
    let muted = |label: &str| {
        text(label.to_owned())
            .key("item-state")
            .font(type_::SMALL)
            .color(t.text_muted)
    };
    match line.standing {
        Standing::ConcludedBy(_) if item::completion_window(s) => {
            tag(t, Tag::Success, "item-state", tr.completed_now().into())
        }
        Standing::Current if kind == ClaimKind::Task => muted(tr.state_open()),
        Standing::Current => muted(tr.state_in_effect()),
        Standing::SupersededBy(_) => {
            let label = ended(Ended::of(line).unwrap_or(Ended::Replaced));
            tag(t, Tag::Neutral, "item-state", label)
        }
        Standing::ConcludedBy(_) => tag(t, Tag::Success, "item-state", ended(Ended::Completed)),
        Standing::Retracted => tag(t, Tag::Neutral, "item-state", ended(Ended::Undone)),
        Standing::Pending(_) => tag(t, Tag::Neutral, "item-state", tr.pending_tag().into()),
    }
}

/// The body that scrolls: the text, the notice, the facts, the note it came from and the history.
fn body(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let line = &page.line;
    let in_effect = matches!(line.standing, Standing::Current | Standing::Pending(_));
    let mut lead = text(line.claim.text.clone())
        .key("item-text")
        .font(LEAD)
        .color(if in_effect { t.text } else { t.text_muted })
        .wrap_anywhere();
    // An undone moved or edited copy was not struck through by the person: the move or the edit
    // is what was undone.
    if line.standing == Standing::Retracted
        && moved_from(line).is_none()
        && edited_from(line).is_none()
    {
        lead = lead.strike(0, line.claim.text.len(), Some(t.border_hover));
    }
    let (lead, under) = match &p.editing {
        // The field says itself what happened to the save.
        Some(e) => (edit::view(p, e, t, tr), None),
        // The action that did not work takes the notice's place: the item stays as it was.
        None => (
            lead,
            match &p.error {
                Some((a, e)) => Some(actions::error_line(s, p, page, *a, e, t, tr).mt(space::S16)),
                None => notice(s, page, t, tr),
            },
        ),
    };
    let content = col()
        .padding(space::S24)
        .child(lead)
        .children(under)
        .children(facts(s, page, t, tr))
        .child(heading(t, "item-origin-title", tr.where_from().to_owned()))
        .child(origin(s, p, page, t, tr))
        .child(history::view(s, page, t, tr));
    col()
        .key("item-body")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(content)
}

/// `.panel h3`: 13 strong, 24 above and 8 below.
pub(super) fn heading(t: &Theme, key: &str, label: String) -> El {
    text(label)
        .key(key)
        .role("heading")
        .font(strong(type_::SMALL))
        .color(t.text)
        .mt(space::S24)
        .mb(space::S8)
}

/// A small gray text that wraps.
fn small(t: &Theme, key: &str, s: String) -> El {
    text(s)
        .key(key)
        .font(type_::SMALL)
        .color(t.text_muted)
        .min_w(0.0)
        .wrap()
}

/// The notice under the text, when there is one: possibly overdue, what is in its place, how it was
/// concluded, that it was undone, or the question it waits on.
fn notice(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let days = Days::of(s);
    let line = &page.line;
    let kind = line.claim.kind;
    let wrap = |children: Vec<El>| {
        row()
            .key("item-notice")
            .mt(space::S16)
            .flex_wrap()
            .items_center()
            .gap(space::S8)
            .children(children)
    };
    let opener = |key: &str, label: String, f: Press| {
        link(t, key, label, false).on_press(move |s: &mut State, tx: &mut Tx| f(s, tx))
    };
    let start = |text: &str| super::project::row::start_of(text, 60);
    let parts = match line.standing {
        Standing::Current if !page.stale.is_empty() => {
            let it = &page.stale[0];
            let at = it
                .closed_at
                .unwrap_or(it.updated_at)
                .with_timezone(&days.tz);
            vec![
                tag(t, Tag::Warn, "item-notice-tag", tr.maybe_outdated().into()),
                small(
                    t,
                    "item-notice-text",
                    tr.cited_closed(it, at.naive_local(), days.today),
                ),
            ]
        }
        // Moved: says where it left and where it ended up; what is in its place is itself.
        Standing::SupersededBy(_) if moved_away(line) => {
            let (from, to) = newest(page, |w| matches!(w, Step::Moved { .. })).and_then(|st| {
                match &st.what {
                    Step::Moved { from, to } => Some((from.clone(), to.clone())),
                    _ => None,
                }
            })?;
            vec![
                small(
                    t,
                    "item-notice-text",
                    tr.step_moved(&history::names(tr, &from), &history::names(tr, &to)),
                )
                // A long project name, with no space, wraps where it must.
                .wrap_anywhere()
                .grow(1.0),
            ]
        }
        // Edited: says so, and leads to the text that holds now.
        Standing::SupersededBy(_) if edited_away(line) => {
            let mut v = vec![small(t, "item-notice-text", tr.edited_now_reads(kind))];
            if let Some(new) = &line.replaced_by {
                let id = new.id;
                v.push(opener(
                    "item-notice-link",
                    start(&new.text),
                    Box::new(move |s, _| item::follow(s, id, None)),
                ));
            }
            v
        }
        Standing::SupersededBy(_) => {
            let mut v = vec![small(t, "item-notice-text", tr.not_in_effect_instead(kind))];
            if let Some(new) = &line.replaced_by {
                let id = new.id;
                v.push(opener(
                    "item-notice-link",
                    start(&new.text),
                    Box::new(move |s, _| item::follow(s, id, None)),
                ));
            }
            v
        }
        Standing::ConcludedBy(_) if line.completed_by_hand() => {
            vec![small(
                t,
                "item-notice-text",
                tr.completed_by_you_full().into(),
            )]
        }
        Standing::ConcludedBy(_) => {
            let mut v = vec![small(
                t,
                "item-notice-text",
                tr.completed_by_the_note().into(),
            )];
            // The words of the note, not those of the item it recorded.
            let note = line
                .concluded_by
                .as_ref()
                .and_then(|by| page.notes.iter().find(|m| m.id == by.message));
            if let Some(note) = note {
                let msg = note.id;
                v.push(opener(
                    "item-notice-link",
                    start(&note.text),
                    Box::new(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(msg))),
                ));
            }
            v
        }
        // An undone edited copy: the edit is what was undone.
        Standing::Retracted if edited_from(line).is_some() => {
            vec![small(
                t,
                "item-notice-text",
                tr.step_reopened(crate::i18n::Reopened::Edit).into(),
            )]
        }
        // An undone moved copy: the move is what was undone.
        Standing::Retracted if moved_from(line).is_some() => {
            vec![small(
                t,
                "item-notice-text",
                tr.step_reopened(crate::i18n::Reopened::Move).into(),
            )]
        }
        Standing::Retracted => {
            // Only when it was the person: an item that left with the question was not
            // undone by them.
            let by_you = newest(page, |w| *w == Step::Undone)
                .is_some_and(|st| st.who == ibid_core::item_page::Who::Person);
            if !by_you {
                return None;
            }
            vec![small(t, "item-notice-text", tr.you_undid().into())]
        }
        Standing::Pending(_) => {
            let q = page.waits_on.as_ref()?;
            let msg = page.origin.id;
            vec![
                small(t, "item-notice-text", tr.waits_answer(&q.text)).w_full(),
                opener(
                    "item-notice-link",
                    tr.answer_in_chat_cap().into(),
                    Box::new(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(msg))),
                ),
            ]
        }
        // The edited copy: who rewrote it, and when.
        Standing::Current if edited_from(line).is_some() => {
            let at = line.claim.created_at.with_timezone(&days.tz).naive_local();
            vec![small(
                t,
                "item-notice-text",
                tr.edited_by_you(kind, at, days.today),
            )]
        }
        Standing::Current => return None,
    };
    Some(wrap(parts))
}

/// `.facts`: projects, people, deadline and what cites it; a single line when there is something to
/// say.
fn facts(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    let days = Days::of(s);
    let line = &page.line;
    let value = |key: String, v: String| {
        text(v)
            .key(key)
            .font(type_::ITEM_META)
            .color(t.text)
            .wrap_anywhere()
    };
    let mut rows: Vec<(&str, &str, El)> = Vec::new();
    if !line.projects.is_empty() {
        let names: Vec<&str> = line.projects.iter().map(|n| shown(tr, n)).collect();
        let label = if names.len() > 1 {
            tr.fact_projects()
        } else {
            tr.fact_project()
        };
        rows.push((
            "projects",
            label,
            value("item-fact-projects".into(), names.join("\n")),
        ));
    }
    if !line.people.is_empty() {
        let label = if line.people.len() > 1 {
            tr.fact_people()
        } else {
            tr.fact_person()
        };
        rows.push((
            "people",
            label,
            value("item-fact-people".into(), line.people.join("\n")),
        ));
    }
    if let Some(d) = line.claim.due {
        let in_effect = matches!(line.standing, Standing::Current | Standing::Pending(_));
        let due = if in_effect {
            tr.due(d, days.today)
        } else {
            tr.was_due(d, days.today)
        };
        rows.push(("due", tr.fact_due(), value("item-fact-due".into(), due)));
    }
    if !page.cites.is_empty() {
        let cites = col().key("item-fact-cites").gap(space::S4).children(
            page.cites.iter().enumerate().map(|(i, it)| {
                let url = it.url.clone();
                let closed = (it.state != ibid_core::host::HostState::Open)
                    .then(|| format!("{}{}", tr.meta_sep(), tr.closed_state(it)));
                row()
                    .flex_wrap()
                    .items_baseline()
                    .child(
                        link(t, &format!("item-cite-{i}"), tr.cite(it), url.is_empty()).on_press(
                            move |s: &mut State| {
                                (s.open_url)(&url);
                            },
                        ),
                    )
                    .children(closed.map(|c| small(t, &format!("item-cite-{i}-state"), c)))
            }),
        );
        rows.push(("cites", tr.fact_cites(), cites));
    }
    if rows.is_empty() {
        return None;
    }
    Some(
        col()
            .key("item-facts")
            .mt(space::S16)
            .gap(space::S4)
            .children(rows.into_iter().map(|(k, label, v)| {
                row()
                    .key(format!("item-fact-{k}-row"))
                    .gap(space::S16)
                    .items_start()
                    .child(
                        text(label.to_owned())
                            .key(format!("item-fact-{k}-label"))
                            .font(type_::ITEM_META)
                            .color(t.text_muted)
                            .w(FACT_LABEL),
                    )
                    .child(v.grow(1.0).min_w(0.0))
            })),
    )
}

/// `.origin`: the note the item came from, up to three lines with «Mostrar tudo», when it was
/// written and «Ver no chat».
fn origin(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let note = &page.origin;
    let (shown, ranges) = super::message::chips(&note.text);
    // Measured as it appears: the tags become pills.
    let long = origin_long(&shown);
    let clamped = long && !p.origin_full;
    let pills: Vec<_> = ranges.into_iter().map(|r| (r, chip(t))).collect();
    let mut words = text(shown)
        .key("item-origin-text")
        .font(type_::BODY)
        .color(t.text)
        .wrap_anywhere()
        .selectable(true)
        .pills(pills);
    if clamped {
        words = words.max_lines(ORIGIN_LINES);
    }
    let id = note.id;
    let local = note.sent_at.with_timezone(&days.tz).naive_local();
    let by = row()
        .key("item-origin-by")
        .mt(space::S4)
        .flex_wrap()
        .items_center()
        .gap(space::S16)
        .child(small(t, "item-origin-when", tr.sent_on(local, days.today)))
        .child(
            link(t, "item-origin-see", tr.see_in_chat().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    crate::nav::go(s, tx, crate::nav::Dest::ChatAt(id))
                },
            ),
        );
    col()
        .key("item-origin")
        .fill(t.fill_1)
        .radius(radius::MD)
        .py(space::S8)
        .px(space::S16)
        .child(words)
        .children(clamped.then(|| {
            row()
                .mt(space::S4)
                .child(link(t, "item-origin-more", tr.show_all(0), false).on_press(
                    |s: &mut State| {
                        if let Some(p) = &mut s.panel {
                            p.origin_full = true;
                        }
                    },
                ))
        }))
        .child(by)
}

/// What the screen reader hears when the action succeeds.
pub(crate) fn said_done(tr: &T, a: ItemAction, k: ClaimKind) -> String {
    use crate::i18n::Reopened;
    match a {
        ItemAction::Complete => tr.completed_now().into(),
        ItemAction::Reopen => tr.step_reopened(Reopened::Completion).into(),
        ItemAction::Unreplace => tr.step_reopened(Reopened::Replacement).into(),
        ItemAction::Undo => tr.item_deleted().into(),
        ItemAction::Redo => tr.step_redone(k),
        ItemAction::Move => tr.move_item().into(),
        ItemAction::Edit => tr.item_edited().into(),
    }
}

/// A failure the window cannot explain better.
fn internal(tr: &T, e: &JobError) -> String {
    match e {
        JobError::Store(e) => super::actions::store_why(tr, e).into(),
        _ => tr.internal_error().into(),
    }
}
