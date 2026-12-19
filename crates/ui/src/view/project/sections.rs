//! The sections by kind (`.group`): the title, how many items the section lists and the links for
//! what is no longer valid; the first rows, «Mostrar mais» / «Mostrar menos» and, open, «Não valem
//! mais».

use ibid_core::project_page::{ProjectPage, SECTION_FIRST, Section};
use ibid_core::state::Standing;
use rune::{El, Tx, col, el, row, text};

use super::row::{RowLook, item_row};
use crate::i18n::T;
use crate::screens::project::{ProjectScreen, RowKey, enter, listed, more_step, past};
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{link, outside_tab, strong};

/// A control inside the page's list that is not a row: a Tab stop of its own, outside
/// the arrows.
pub(super) fn aside(e: El) -> El {
    e.focus_group_item(false)
}

/// Changes the open page (what the person opened on it).
pub(super) fn with_page(s: &mut State, f: impl FnOnce(&mut ProjectScreen)) {
    if let Screen::Project(p) = &mut s.screen {
        f(p);
    }
}

/// A page row: an item of the list (the arrows move through them), chosen by click or
/// by focus; Enter and click do what `enter` says.
pub(super) fn focusable(e: El, at: RowKey, label: String) -> El {
    let (on_press, on_focus) = (at.clone(), at);
    e.role("listitem")
        .label(label)
        .focusable(true)
        // The chosen background already says where the focus is.
        .no_focus_ring()
        .on_press(move |s: &mut State, tx: &mut Tx| enter(s, tx, on_press.clone(), false))
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on {
                with_page(s, |p| p.selected = Some(on_focus.clone()));
            }
        })
}

/// `.group-head`: the title in 13 strong, the number in mono (no number, nothing) and, at the end,
/// the links.
pub(super) fn head(t: &Theme, key: &str, title: &str, count: Option<usize>, end: Vec<El>) -> El {
    row()
        .key(key)
        .items_center()
        .gap(space::S8)
        .pb(space::S4)
        .mb(space::S4)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(
            text(title.to_owned())
                .key(format!("{key}-title"))
                .font(strong(type_::SMALL))
                .color(t.text),
        )
        .children(count.map(|n| {
            text(n.to_string())
                .key(format!("{key}-count"))
                .font(type_::COUNT)
                .color(t.text_muted)
        }))
        .child(el().grow(1.0))
        .children(end)
}

/// Presses a link that disappears in place of another (`to`): if focus was on it (keyboard), it
/// passes to the one that stays in its place, and Tab continues from where it was.
fn swap_focus(tx: &mut Tx, from: &str, to: String) {
    if tx.focused() == Some(from) {
        tx.focus(to, true);
    }
}

/// The row of a page item, with the chosen background and the overdue notice.
pub(super) fn page_row(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    line: &ibid_core::card::CardLine,
    past: bool,
    t: &Theme,
    tr: &T,
) -> El {
    let at = RowKey::Item(line.claim.id);
    let key = at.key();
    let tz = s.chat.shell.tz;
    let stale = page
        .stale
        .iter()
        .find(|(id, _)| *id == line.claim.id)
        .map(|(_, item)| tr.stale_item(item, page.repos.len() > 1));
    // The answered question (the card in the chat with no open question): the pending one does
    // not say it waits.
    let asks = s
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.id == line.claim.message)
        .is_none_or(|c| c.question.is_some());
    let look = RowLook {
        selected: p.selected.as_ref() == Some(&at),
        past: past && line.standing != Standing::Current,
        stale: stale.filter(|_| !past),
        today: s.chat.shell.now.with_timezone(&tz).date_naive(),
        tz,
        asks,
    };
    let label = line.claim.text.clone();
    focusable(item_row(t, tr, &key, line, look), at, label)
}

/// Section `sec`, if it has any row in any list.
pub(super) fn section(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    sec: &Section,
    t: &Theme,
    tr: &T,
    active: Option<&RowKey>,
) -> Option<El> {
    let kind = sec.kind;
    let rows = listed(sec);
    let gone = sec.replaced.len() + sec.concluded.len() + sec.undone.len();
    if rows.is_empty() && gone == 0 {
        return None;
    }
    let k = |part: &str| format!("section-{}-{part}", kind_key(kind));
    let open = p.past_open.contains(&kind);
    // Opens or closes what is no longer valid; the focus of the pressed link passes to the one
    // that stays in its place: «Esconder», or, when closing, the first link of the section.
    let first_link = [
        ("replaced", sec.replaced.len()),
        ("completed", sec.concluded.len()),
        ("undone", sec.undone.len()),
    ]
    .into_iter()
    .find(|(_, n)| *n > 0)
    .map_or_else(|| k("hide"), |(part, _)| k(part));
    let toggle = move |from: String| {
        let (hide, first) = (k("hide"), first_link.clone());
        move |s: &mut State, tx: &mut Tx| {
            let mut opened = false;
            with_page(s, |p| {
                if !p.past_open.remove(&kind) {
                    p.past_open.insert(kind);
                    opened = true;
                }
            });
            let to = if opened { hide.clone() } else { first.clone() };
            swap_focus(tx, &from, to);
        }
    };
    let mut end = Vec::new();
    if open {
        end.push(aside(
            link(t, &k("hide"), tr.hide_past().into(), false).on_press(toggle(k("hide"))),
        ));
    } else {
        for (part, n, label) in [
            (
                "replaced",
                sec.replaced.len(),
                tr.replaced_n(sec.replaced.len(), kind),
            ),
            (
                "completed",
                sec.concluded.len(),
                tr.completed_n(sec.concluded.len()),
            ),
            (
                "undone",
                sec.undone.len(),
                tr.undone_n(sec.undone.len(), kind),
            ),
        ] {
            if n > 0 {
                end.push(aside(
                    link(t, &k(part), label, false).on_press(toggle(k(part))),
                ));
            }
        }
    }
    let mut group = col()
        .key(format!("section-{}", kind_key(kind)))
        .mt(space::S24)
        .child(head(
            t,
            &k("head"),
            tr.section_title(kind),
            Some(rows.len()),
            end,
        ));
    let shown = p.visible(kind, rows.len());
    let row_of = |line: &ibid_core::card::CardLine, past: bool| {
        let off = active != Some(&RowKey::Item(line.claim.id));
        outside_tab(off, || page_row(s, p, page, line, past, t, tr))
    };
    group = group.children(rows[..shown].iter().map(|l| row_of(l, false)));
    let hidden = rows.len() - shown;
    let (more_key, less_key) = (k("more"), k("less"));
    let more = if hidden > 0 {
        let add = more_step(hidden);
        // Showing the rest, «Mostrar mais» becomes «Mostrar menos»: the focus goes along.
        let to = if add == hidden {
            less_key
        } else {
            more_key.clone()
        };
        Some(aside(
            link(t, &more_key, tr.show_more_of(add, kind), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_page(s, |p| *p.shown.entry(kind).or_default() += add);
                    swap_focus(tx, &more_key, to.clone());
                },
            ),
        ))
    } else if rows.len() > SECTION_FIRST {
        Some(aside(
            link(t, &less_key, tr.show_less().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_page(s, |p| {
                        p.shown.remove(&kind);
                    });
                    swap_focus(tx, &less_key, more_key.clone());
                },
            ),
        ))
    } else {
        None
    };
    if let Some(m) = more {
        group = group.child(row().min_h(size::ROW).items_center().child(m));
    }
    if open && gone > 0 {
        group = group
            .child(
                text(tr.past_head())
                    .key(k("past"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .mt(space::S16)
                    .mb(space::S4),
            )
            .children(past(sec).map(|l| row_of(l, true)));
    }
    Some(group)
}

/// The kind in the key of the section's pieces.
fn kind_key(k: ibid_core::model::ClaimKind) -> &'static str {
    use ibid_core::model::ClaimKind::*;
    match k {
        Decision => "decision",
        Task => "task",
        Question => "question",
        Fact => "fact",
        Idea => "idea",
    }
}
