//! The sections by kind (`.group`): the title, how many items the section lists and the links for
//! what is no longer valid; the first rows, «Mostrar mais» / «Mostrar menos» and, open, «Não valem
//! mais».

use ibid_core::project_page::{PageGroup, ProjectPage, SECTION_FIRST, SECTION_STEP, Section};
use ibid_core::state::Standing;
use rune::{El, Tx, col, row, text};

use super::row::{RowLook, item_row};
use crate::i18n::T;
use crate::screens::project::{
    ProjectScreen, RowKey, drawn, enter, group_key, listed, more_step, past, set_collapsed,
};
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space, type_};
use crate::view::parts::{disclosure, link, outside_tab, strong};

/// A control inside the page's list that is not a row: a Tab stop of its own, outside
/// the arrows.
pub(crate) fn aside(e: El) -> El {
    e.focus_group_item(false)
}

/// Changes the open page (what the person opened on it).
pub(super) fn with_page(s: &mut State, f: impl FnOnce(&mut ProjectScreen)) {
    if let Screen::Project(p) = &mut s.screen {
        f(p);
    }
}

/// Row `at` of the open page becomes the chosen one.
fn select(s: &mut State, at: RowKey) {
    if let Some((_, selected)) = crate::screens::project::list_of(&mut s.screen) {
        *selected = Some(at);
    }
}

/// A page row: an item of the list (the arrows move through them), chosen by click or
/// by focus; Enter and click do what `enter` says.
pub(crate) fn focusable(e: El, at: RowKey, label: String) -> El {
    let (on_press, on_focus) = (at.clone(), at);
    e.role("listitem")
        .label(label)
        .focusable(true)
        // The chosen background already says where the focus is.
        .no_focus_ring()
        .on_press(move |s: &mut State, tx: &mut Tx| enter(s, tx, on_press.clone(), false))
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on {
                select(s, on_focus.clone());
            }
        })
}

/// `.group-head`: a button with the chevron, the title in 13 strong and the number in mono (no
/// number, nothing) that closes and opens the group; at the end, outside it, the group's own
/// controls. The button is one of the rows the arrows walk (`RowKey::Head`); the screen reader
/// hears the title and the number from its label and open or closed from its state.
pub(super) fn head(
    t: &Theme,
    p: &ProjectScreen,
    g: PageGroup,
    said: (&str, Option<usize>, Option<String>),
    end: Vec<El>,
) -> El {
    let at = RowKey::Head(g);
    let look = (!p.collapsed.contains(&g), p.selected.as_ref() == Some(&at));
    let toggle = move |s: &mut State| crate::screens::project::toggle(s, g);
    group_head(t, at, look, said, toggle, end)
}

/// `head` for any page: `at` is its row, whose key is the head's and `-toggle`.
pub(crate) fn group_head(
    t: &Theme,
    at: RowKey,
    (open, selected): (bool, bool),
    (title, count, said): (&str, Option<usize>, Option<String>),
    on_toggle: impl Fn(&mut State) + 'static,
    end: Vec<El>,
) -> El {
    let toggle_key = at.key();
    let key = toggle_key.trim_end_matches("-toggle").to_owned();
    let label = said.map_or_else(|| title.to_owned(), |n| format!("{title}, {n}"));
    let inside = vec![
        text(title.to_owned())
            .key(format!("{key}-title"))
            .font(strong(type_::SMALL))
            .color(t.text),
    ]
    .into_iter()
    .chain(count.map(|n| {
        text(n.to_string())
            .key(format!("{key}-count"))
            .font(type_::COUNT)
            .color(t.text_muted)
    }))
    .collect();
    let mut toggle = disclosure(t, &toggle_key, label, open, inside)
        // The chosen background already says where the focus is, as on the rows.
        .no_focus_ring()
        .on_press(on_toggle)
        .on_focus_change(move |s: &mut State, on: bool, _: &mut Tx| {
            if on {
                select(s, at.clone());
            }
        });
    toggle = if selected {
        toggle.fill(t.tint_selected)
    } else {
        toggle.hover_fill(t.tint_hover)
    };
    row()
        .key(key)
        .items_center()
        .gap(space::S8)
        .mb(space::S4)
        .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider)
        .child(toggle)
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
    // The question a pending item waits on, while nobody answered it. Of the note written here, it
    // already shows over the field.
    let question = line
        .claim
        .pending_on
        .filter(|_| p.sent_here != Some(line.claim.message))
        .and_then(|id| s.chat.shell.questions.iter().find(|q| q.id == id));
    // One box per question: under the first item that waits on it.
    let open = question.filter(|q| {
        p.answering == Some(q.message) && first_waiting(p, page, q.id) == Some(line.claim.id)
    });
    let look = RowLook {
        selected: p.selected.as_ref() == Some(&at),
        past: past && line.standing != Standing::Current,
        stale: stale.filter(|_| !past),
        today: s.chat.shell.now.with_timezone(&tz).date_naive(),
        tz,
        asks: question.map(|q| (q.message, p.answering == Some(q.message))),
        busy: crate::screens::complete::busy(s, line.claim.id),
        kind: p.order == ibid_core::usecases::PageOrder::ByDate,
        shots: super::row::shots(s, t, tr, &key, line),
    };
    let label = line.claim.text.clone();
    let row = focusable(item_row(t, tr, &key, line, look), at, label);
    match open {
        // Beside the row, not in it: a press on the box does not open the item.
        Some(q) => col()
            .child(row)
            .child(crate::view::ask::on_page(&s.chat, q, t, tr).mb(space::S8)),
        None => row,
    }
}

/// The first row of the page that waits on question `q`.
fn first_waiting(
    p: &ProjectScreen,
    page: &ProjectPage,
    q: ibid_core::ids::QuestionId,
) -> Option<ibid_core::ids::ClaimId> {
    let lines: Vec<&ibid_core::card::CardLine> =
        if p.order == ibid_core::usecases::PageOrder::ByDate {
            page.dated.iter().collect()
        } else {
            page.sections.iter().flat_map(|s| &s.listed).collect()
        };
    lines
        .into_iter()
        .find(|l| l.claim.pending_on == Some(q))
        .map(|l| l.claim.id)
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
    let pg = PageGroup::Kind(kind);
    let rows = listed(sec);
    let gone = sec.past_n();
    if !drawn(sec) {
        return None;
    }
    let k = |part: &str| format!("section-{}-{part}", group_key(pg));
    let open = p.past_open.contains(&kind);
    // Opens or closes what is no longer valid; the focus of the pressed link passes to the one
    // that stays in its place: «Esconder», or, when closing, the first link of the section.
    let first_link = [
        ("replaced", sec.replaced_n),
        ("completed", sec.concluded_n),
        ("undone", sec.undone_n),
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
            // What it shows is inside the group: a closed group opens; its rows are read.
            if opened {
                set_collapsed(s, pg, false);
                crate::screens::project::refresh(s);
            }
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
                sec.replaced_n,
                tr.replaced_n(sec.replaced_n, kind),
            ),
            (
                "completed",
                sec.concluded_n,
                tr.completed_n(sec.concluded_n),
            ),
            ("undone", sec.undone_n, tr.undone_n(sec.undone_n, kind)),
        ] {
            if n > 0 {
                end.push(aside(
                    link(t, &k(part), label, false).on_press(toggle(k(part))),
                ));
            }
        }
    }
    let mut group = col()
        .key(format!("section-{}", group_key(pg)))
        .mt(space::S24)
        .child(head(
            t,
            p,
            pg,
            (
                tr.section_title(kind),
                Some(sec.listed_n),
                Some(tr.items_n(sec.listed_n)),
            ),
            end,
        ));
    if p.collapsed.contains(&pg) {
        return Some(group);
    }
    // Counted over every item; drawn from the rows read (a «Mostrar mais» still being read shows
    // what is here).
    let shown = p.visible(kind, sec.listed_n);
    let row_of = |line: &ibid_core::card::CardLine, past: bool| {
        let off = active != Some(&RowKey::Item(line.claim.id));
        outside_tab(off, || page_row(s, p, page, line, past, t, tr))
    };
    group = group.children(
        rows[..shown.min(rows.len())]
            .iter()
            .map(|l| row_of(l, false)),
    );
    let hidden = sec.listed_n - shown;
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
                    crate::screens::project::refresh(s);
                    swap_focus(tx, &more_key, to.clone());
                },
            ),
        ))
    } else if sec.listed_n > SECTION_FIRST {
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
        let shown = p.visible_past(kind).min(gone);
        group = group
            .child(
                text(tr.past_head())
                    .key(k("past"))
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .mt(space::S16)
                    .mb(space::S4),
            )
            .children(past(sec).take(shown).map(|l| row_of(l, true)));
        if gone > shown {
            let (add, key) = (more_step(gone - shown), k("past-more"));
            group = group.child(row().min_h(size::ROW).items_center().child(aside(
                link(t, &key, tr.show_more_items(add), false).on_press(move |s: &mut State| {
                    with_page(s, |p| *p.past_shown.entry(kind).or_default() += add);
                    crate::screens::project::refresh(s);
                }),
            )));
        }
    }
    Some(group)
}

/// «Por data»: every item the sections list, newest first, under a head per day («Hoje»,
/// «Ontem», «18/12»), each row starting with its kind; below, «N inativos», closed, with what no
/// longer holds.
pub(super) fn by_date(
    s: &State,
    p: &ProjectScreen,
    page: &ProjectPage,
    t: &Theme,
    tr: &T,
    active: Option<&RowKey>,
) -> El {
    let tz = s.chat.shell.tz;
    let today = s.chat.shell.now.with_timezone(&tz).date_naive();
    let row_of = |line: &ibid_core::card::CardLine, past: bool| {
        let off = active != Some(&RowKey::Item(line.claim.id));
        outside_tab(off, || page_row(s, p, page, line, past, t, tr))
    };
    let mut out = col().key("page-by-date");
    let mut day = None;
    let all = crate::screens::project::dated(page);
    let total = page.listed_n();
    let shown = p.visible_dated(total);
    for &line in &all[..shown.min(all.len())] {
        let d = line.claim.created_at.with_timezone(&tz).date_naive();
        if day != Some(d) {
            day = Some(d);
            let said = match (today - d).num_days() {
                0 => tr.today().to_owned(),
                1 => tr.yesterday().to_owned(),
                _ => tr.date(d, today),
            };
            out = out.child(
                text(said)
                    .key(format!("page-day-{d}"))
                    .role("heading")
                    .font(strong(type_::SMALL))
                    .color(t.text)
                    .mt(space::S24)
                    .mb(space::S4)
                    .pb(space::S4)
                    .w_full()
                    .border_sides([0.0, 0.0, size::STROKE, 0.0], t.divider),
            );
        }
        out = out.child(row_of(line, false));
    }
    // As «Por tipo»: 50 more at a time, then «Mostrar menos»; the focus goes along.
    let hidden = total - shown;
    let (more_key, less_key) = (
        "page-by-date-more".to_owned(),
        "page-by-date-less".to_owned(),
    );
    if hidden > 0 {
        let add = more_step(hidden);
        let to = if add == hidden {
            less_key
        } else {
            more_key.clone()
        };
        out = out.child(row().min_h(size::ROW).items_center().child(aside(
            link(t, &more_key, tr.show_more_items(add), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_page(s, |p| p.dated_shown += add);
                    crate::screens::project::refresh(s);
                    swap_focus(tx, &more_key, to.clone());
                },
            ),
        )));
    } else if total > SECTION_STEP {
        out = out.child(row().min_h(size::ROW).items_center().child(aside(
            link(t, &less_key, tr.show_less().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    with_page(s, |p| p.dated_shown = 0);
                    swap_focus(tx, &less_key, more_key.clone());
                },
            ),
        )));
    }
    let gone = crate::screens::project::inactive(page);
    let gone_n = page.inactive_n();
    if gone_n == 0 {
        return out;
    }
    let open = p.inactive_open;
    let label = tr.inactive_n(gone_n);
    let toggle = disclosure(
        t,
        "page-inactive",
        label.clone(),
        open,
        vec![
            text(label)
                .key("page-inactive-title")
                .font(type_::SMALL)
                .color(t.text_muted),
        ],
    )
    .focus_ring(size::FOCUS_RING, 0.0, t.focus)
    .hover_fill(t.tint_hover)
    .on_press(|s: &mut State| {
        with_page(s, |p| p.inactive_open = !p.inactive_open);
        crate::screens::project::refresh(s);
    });
    out = out.child(row().mt(space::S24).child(aside(toggle)));
    if open {
        let shown = (SECTION_STEP + p.inactive_shown).min(gone_n);
        out = out.children(gone.into_iter().take(shown).map(|l| row_of(l, true)));
        if gone_n > shown {
            let add = more_step(gone_n - shown);
            out = out.child(row().min_h(size::ROW).items_center().child(aside(
                link(t, "page-inactive-more", tr.show_more_items(add), false).on_press(
                    move |s: &mut State| {
                        with_page(s, |p| p.inactive_shown += add);
                        crate::screens::project::refresh(s);
                    },
                ),
            )));
        }
    }
    out
}
