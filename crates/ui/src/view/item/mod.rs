//! The item panel (board `item/01`, option A): the bar with the kind and the state, the body that
//! scrolls (the text, the notice, the actions, the facts, the note it came from and the history)
//! and, for 8 s after an action, the strip with «Desfazer». In the wide window, a 384 column on the right; in the narrow one, on top of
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

use super::parts::{Button, Kind, Tag, chip, editable_text, icon_button, kbd, link, strong, tag};
use crate::i18n::{Ended, T, kind_name};
use crate::icons;
use crate::screens::item::{self, ItemPanel, KEY};
use crate::screens::picker::Took;
use crate::state::State;
use crate::theme::{Theme, radius, shadow, size, space, type_};
use crate::worker::JobError;

pub(crate) use actions::said_failed;

/// `.panel .lead`: 20/32 regular.
const LEAD: TextStyle = TextStyle {
    weight: type_::REGULAR,
    ..type_::TITLE
};

/// `.facts`: 13 on the 24 line; the names column is 96 (room for "Issues and PRs").
const FACT_LABEL: f32 = 96.0;

/// `.origin .text.is-clamped`: three lines of 24 (72 px).
const ORIGIN_LINES: usize = 3;

/// The note it came from goes past three lines in a box `w` wide inside, measured as Rune lays
/// it out: «Mostrar tudo».
fn origin_long(text: &str, w: f32) -> bool {
    let (_, h) = rune::text::measure(text, &[], type_::BODY, Some(w));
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
        .child(bar(s, p, t, tr, false, true));
    if let Some(page) = &p.page {
        panel = panel
            .child(body(s, p, page, t, tr, size::PANEL - 2.0 * space::S24))
            .children(actions::strip(s, p, page, t, tr, space::S24));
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

/// The item as a page (Configurações › Aparência › «Em página», or «Abrir em página») in the content
/// area, `width` wide: from `TWO_COLUMNS` on, the text and its actions on the left and the
/// properties and the history in a column on the right; narrower, the panel's single column.
pub(crate) fn page(s: &State, p: &ItemPanel, t: &Theme, tr: &T, width: f32) -> El {
    let kind = p.page.as_ref().map(|pg| pg.line.claim.kind);
    let label = tr.panel_label(kind.map_or("", |k| kind_name(tr.0, k)));
    let two = width >= TWO_COLUMNS;
    // In a very wide window the two columns stay together in the middle, not at the two edges.
    let width = width.min(PAGE_MAX);
    let mut column = col()
        .w_full()
        .max_w(PAGE_MAX)
        .h_full()
        .min_h(0.0)
        .child(bar(s, p, t, tr, true, !two));
    if let Some(pg) = &p.page {
        column = column
            .child(if two {
                two_columns(s, p, pg, t, tr, width)
            } else {
                body(s, p, pg, t, tr, width - 2.0 * space::S24)
            })
            .children(actions::strip(
                s,
                p,
                pg,
                t,
                tr,
                // Where the text starts: the main column's 32 in two columns, else the body's 24.
                if two { space::S32 } else { space::S24 },
            ));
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

/// The field under the item as a page, for a content area `width` wide: its widest and its margin
/// at the start, so its edges are those of the page's text (32 in) and of the side column (24 in),
/// or of the single column's 24 below `TWO_COLUMNS`.
pub(crate) fn composer_fit(width: f32) -> (f32, f32) {
    let w = width.min(PAGE_MAX);
    if width >= TWO_COLUMNS {
        // Centered with an 8 start margin: 32 from the page's left edge, 24 from its right.
        (w - space::S32 - space::S24, space::S32 - space::S24)
    } else {
        (w - 2.0 * space::S24, 0.0)
    }
}

/// The widest the page gets: the reading column, its padding, the divider and the side column.
const PAGE_MAX: f32 = READING + 2.0 * space::S32 + size::STROKE + SIDE;

/// The content area from which the item as a page has two columns.
pub(crate) const TWO_COLUMNS: f32 = 880.0;

/// The page's side column: the properties and the history.
const SIDE: f32 = 264.0;

/// The widest the page's main column reads.
const READING: f32 = 720.0;

/// `.panel .bar`: the kind, the state, «Abrir em página», the `Esc` key and «Fechar o painel»; as
/// a page, «Voltar» (`Esc`) first and «Mostrar ao lado» at the end. With two columns the state is
/// in the side column, not here.
fn bar(s: &State, p: &ItemPanel, t: &Theme, tr: &T, as_page: bool, with_state: bool) -> El {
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
                Button::new("item-back", tr.back())
                    .kind(Kind::Plain)
                    .icon(&icons::ARROW_LEFT)
                    .on_press(|s: &mut State, tx: &mut Tx| item::close(s, tx))
                    .el(t),
            )
            .child(kbd(t, tr.esc()))
            .child(el().w(space::S8));
    }
    if let Some(page) = &p.page {
        let kind = page.line.claim.kind;
        bar = bar.child(
            text(kind_name(tr.0, kind))
                .key("item-kind")
                .font(strong(type_::SMALL))
                .color(t.text),
        );
        if with_state {
            bar = bar.child(state(s, page, t, tr));
        }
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

/// The state as a tag, with a sentence that says what it means on hover: «Aberta» / «Ativa», or
/// what took the item out of force, with the day it stopped being valid (as on the project page).
fn state(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> El {
    let days = Days::of(s);
    let line = &page.line;
    let kind = line.claim.kind;
    let ended = |how| tr.ended(how, kind, line.ended_at.map(|at| days.day(at)), days.today);
    let (look, label, tip) = match line.standing {
        Standing::ConcludedBy(_) if item::completion_window(s) => (
            Tag::Success,
            tr.completed_now().to_owned(),
            tr.state_tip_done(),
        ),
        Standing::Current if kind == ClaimKind::Task => (
            Tag::Neutral,
            tr.state_tag_open().to_owned(),
            tr.state_tip_task(),
        ),
        Standing::Current if kind == ClaimKind::Question => (
            Tag::Neutral,
            tr.state_tag_open().to_owned(),
            tr.state_tip_question(),
        ),
        Standing::Current => (
            Tag::Neutral,
            tr.state_tag_in_effect(kind),
            tr.state_tip_in_effect(kind),
        ),
        Standing::SupersededBy(_) => (
            Tag::Neutral,
            ended(Ended::of(line).unwrap_or(Ended::Replaced)),
            tr.state_tip_replaced(),
        ),
        Standing::ConcludedBy(_) => (Tag::Success, ended(Ended::Completed), tr.state_tip_done()),
        Standing::Retracted => (Tag::Neutral, ended(Ended::Undone), tr.state_tip_deleted()),
        Standing::Pending(_) => (
            Tag::Neutral,
            tr.state_tag_pending().to_owned(),
            tr.state_tip_pending(),
        ),
    };
    tag(t, look, "item-state", label).help(tip)
}

/// The item's text, large. While it can be edited (the core offers «Editar»), a click on it, or
/// Enter with the focus on it, opens the field: a text cursor and a field border on hover say so,
/// the border always there (transparent) so nothing moves. Otherwise plain, selectable text.
fn lead(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> El {
    if let Some(e) = &p.editing {
        return edit::view(p, e, t, tr);
    }
    let line = &page.line;
    let in_effect = matches!(line.standing, Standing::Current | Standing::Pending(_));
    let mut words = text(line.claim.text.clone())
        .key("item-text")
        .font(LEAD)
        .color(if in_effect { t.text } else { t.text_muted })
        .wrap_anywhere();
    // A moved or edited copy undone was not struck through by the person: the move or the edit
    // is what was undone.
    if line.standing == Standing::Retracted
        && moved_from(line).is_none()
        && edited_from(line).is_none()
    {
        words = words.strike(0, line.claim.text.len(), Some(t.border_hover));
    }
    let editable = page.actions.contains(&ItemAction::Edit) && p.acting.is_none();
    if !editable || item::strip(s).is_some_and(|m| m.what == Took::Delete) {
        return words.selectable(true);
    }
    editable_text(t, item::TEXT_BOX, tr.edit_text(), words)
        .on_press(|s: &mut State, tx: &mut Tx| item::act(s, tx, ItemAction::Edit))
}

/// Under the text: the error of the action that did not work (it takes the notice's place, the
/// item stays as it was) or the notice.
fn under(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T) -> Option<El> {
    if p.editing.is_some() {
        return None;
    }
    match &p.error {
        Some((a, e)) => Some(actions::error_line(s, p, page, *a, e, t, tr).mt(space::S16)),
        None => notice(s, page, t, tr),
    }
}

/// The single column (the panel, and the page below `TWO_COLUMNS`), `w` wide inside: the text,
/// the actions, the facts, the note it came from and the history, all scrolling together.
fn body(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T, w: f32) -> El {
    let content = col()
        .padding(space::S24)
        .child(lead(s, p, page, t, tr))
        .children(under(s, p, page, t, tr))
        .children(actions::row_of(s, p, page, w, t, tr))
        .children(facts(s, page, t, tr))
        .child(heading(t, "item-origin-title", tr.where_from().to_owned()))
        .child(origin(s, p, page, t, tr, w))
        .child(history::view(s, page, t, tr));
    scroller(content)
}

/// The scroller of the body: the whole page scrolls, history included.
fn scroller(content: El) -> El {
    col()
        .key("item-body")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(content)
}

/// The page from `TWO_COLUMNS` on, `width` wide: the main column (the large text, the actions,
/// the notice and the note it came from) and, past a divider, the 264 side column with the
/// properties as label over value and the history.
fn two_columns(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T, width: f32) -> El {
    let main_w = (width - SIDE - size::STROKE - 2.0 * space::S32).min(READING);
    let main = col()
        .key("item-main")
        .grow(1.0)
        .min_w(0.0)
        .py(space::S24)
        .px(space::S32)
        .child(
            col()
                .max_w(READING)
                .w_full()
                .child(lead(s, p, page, t, tr))
                .children(under(s, p, page, t, tr))
                .children(actions::row_of(s, p, page, main_w, t, tr))
                .child(heading(t, "item-origin-title", tr.where_from().to_owned()))
                .child(origin(s, p, page, t, tr, main_w)),
        );
    let side = col()
        .key("item-side")
        .w(SIDE)
        .py(space::S24)
        .px(space::S24)
        .gap(space::S16)
        .border_sides([0.0, 0.0, 0.0, size::STROKE], t.divider)
        .children(props(s, page, t, tr))
        .child(history::view(s, page, t, tr).mt(-space::S16));
    scroller(row().items_stretch().child(main).child(side))
}

/// The side column's properties, each a label over its value: «Estado», «Projeto», «Tipo»,
/// «Criada», then the people, the deadline and what cites it.
fn props(s: &State, page: &ItemPage, t: &Theme, tr: &T) -> Vec<El> {
    let days = Days::of(s);
    let line = &page.line;
    let prop = |key: &str, label: &str, value: El| {
        col()
            .key(format!("item-prop-{key}"))
            .gap(space::S4)
            .child(
                text(label.to_owned())
                    .font(type_::SMALL)
                    .color(t.text_muted),
            )
            .child(value)
    };
    let value = |key: &str, v: String| {
        text(v)
            .key(format!("item-prop-{key}-value"))
            .font(type_::ITEM_META)
            .color(t.text)
            .wrap_anywhere()
    };
    let mut v = vec![prop(
        "state",
        tr.prop_state(),
        row().child(state(s, page, t, tr)),
    )];
    if !line.projects.is_empty() {
        let projects = col().gap(space::S4).children(
            line.projects
                .iter()
                .zip(line.project_ids.iter().copied())
                .enumerate()
                .map(|(i, (name, id))| {
                    let inbox = name == INBOX_NAME;
                    let to = if inbox {
                        crate::nav::Dest::Inbox
                    } else {
                        crate::nav::Dest::Project(id)
                    };
                    row()
                        .items_start()
                        .w_full()
                        .min_w(0.0)
                        .gap(space::S8)
                        .child(
                            rune::icon(
                                if inbox { &icons::INBOX } else { &icons::FOLDER },
                                size::ICON,
                            )
                            .color(t.text_muted),
                        )
                        .child(
                            link(
                                t,
                                &format!("item-prop-project-{i}"),
                                shown(tr, name).into(),
                                false,
                            )
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap_anywhere()
                            .on_press(move |s: &mut State, tx: &mut Tx| crate::nav::go(s, tx, to)),
                        )
                }),
        );
        let label = if line.projects.len() > 1 {
            tr.fact_projects()
        } else {
            tr.fact_project()
        };
        v.push(prop("project", label, projects));
    }
    v.push(prop(
        "kind",
        tr.prop_kind(),
        value("kind", kind_name(tr.0, line.claim.kind).to_owned()),
    ));
    let at = line.claim.created_at.with_timezone(&days.tz).naive_local();
    v.push(prop(
        "created",
        tr.prop_created(),
        value("created", tr.sent_on(at, days.today)),
    ));
    if !line.people.is_empty() {
        let label = if line.people.len() > 1 {
            tr.fact_people()
        } else {
            tr.fact_person()
        };
        v.push(prop(
            "people",
            label,
            value("people", line.people.join("\n")),
        ));
    }
    if let Some(d) = line.claim.due {
        let in_effect = matches!(line.standing, Standing::Current | Standing::Pending(_));
        let due = if in_effect {
            tr.due(d, days.today)
        } else {
            tr.was_due(d, days.today)
        };
        v.push(prop("due", tr.fact_due(), value("due", due)));
    }
    if !page.cites.is_empty() {
        v.push(prop("cites", tr.fact_cites(), cites(page, t, tr)));
    }
    v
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
        rows.push(("cites", tr.fact_cites(), cites(page, t, tr)));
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

/// The issues and PRs the item cites, each a link, with its state when closed.
fn cites(page: &ItemPage, t: &Theme, tr: &T) -> El {
    col()
        .key("item-fact-cites")
        .gap(space::S4)
        .children(page.cites.iter().enumerate().map(|(i, it)| {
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
        }))
}

/// `.origin`: the note the item came from, up to three lines with «Mostrar tudo», when it was
/// written and «Ver no chat».
fn origin(s: &State, p: &ItemPanel, page: &ItemPage, t: &Theme, tr: &T, w: f32) -> El {
    let days = Days::of(s);
    let note = &page.origin;
    let (shown, ranges) = super::message::chips(&note.text);
    // Measured as it appears: the tags become pills.
    let long = origin_long(&shown, w - 2.0 * space::S16);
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
        ItemAction::Unreplace => tr.step_reactivated(k),
        ItemAction::Undo => tr.item_deleted().into(),
        ItemAction::Redo => tr.step_redone(k),
        ItemAction::Move => tr.move_to_project().into(),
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
