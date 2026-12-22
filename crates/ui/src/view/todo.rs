//! «Pendências» (boards `pendencias/01` and `02`): the title, then one group per due date with its
//! open tasks, and the open questions. Each row says its project under the text, since the page
//! mixes all of them. No field: the strip after completing a task stands at the foot alone.

use ibid_core::card::CardLine;
use ibid_core::model::{ClaimKind, INBOX_NAME};
use ibid_core::state::Standing;
use ibid_core::usecases::{TodoGroup, TodoSection};
use rune::{El, ScrollSpec, Span, Tx, col, icon, rich, row, text};

use super::parts::{Button, Tag, error_row, link, outside_tab, skeleton_row, tag};
use super::project::row::{shots, shown_text, with_chips};
use super::project::sections::{aside, focusable, group_head};
use crate::i18n::T;
use crate::icons;
use crate::screens::project::{RowKey, more_step};
use crate::screens::todo::{self, TodoScreen, group_key, rows};
use crate::state::State;
use crate::theme::{Theme, radius, size, space, type_};

pub(crate) fn view(s: &State, p: &TodoScreen, t: &Theme, tr: &T) -> El {
    let mut column = col()
        .key("todo-col")
        .w_full()
        .max_w(crate::screens::width::content(&s.chat.shell))
        .child(
            text(tr.todo_place())
                .key("todo-title")
                .role("heading")
                .font(type_::TITLE)
                .color(t.text)
                .pt(space::S32),
        )
        .child(
            text(tr.todo_says())
                .key("todo-says")
                .font(type_::SMALL)
                .color(t.text_muted)
                .mt(space::S4)
                .pb(space::S16)
                .wrap(),
        );
    column = match &p.sections {
        _ if p.failed => column.child(
            error_row(
                t,
                "todo-error",
                tr.todo_not_read(),
                text(tr.create_no_answer())
                    .key("todo-error-why")
                    .font(type_::SMALL)
                    .color(t.text_muted)
                    .wrap(),
                Some(
                    Button::new("todo-retry", tr.try_again())
                        .on_press(todo::ask)
                        .el(t),
                ),
            )
            .key("todo-error-row"),
        ),
        None => column.children(
            [(280.0, 80.0), (200.0, 64.0), (320.0, 96.0)]
                .iter()
                .enumerate()
                .map(|(i, bars)| {
                    skeleton_row(t, &format!("todo-skeleton-{i}"), *bars).mx(-space::S8)
                }),
        ),
        Some(all) if all.is_empty() => column.child(empty(t, tr)),
        Some(all) => {
            let keys = rows(p);
            let active = p
                .selected
                .as_ref()
                .filter(|r| keys.contains(r))
                .or(keys.first());
            let mut list = col()
                .key("todo-rows")
                .role("list")
                .label(tr.todo_place())
                .focus_group();
            if let Some(a) = active {
                list = list.focus_group_active(a.key());
            }
            column.child(list.children(all.iter().map(|sec| section(s, p, sec, active, t, tr))))
        }
    };
    let page = col()
        .key("page")
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::S32)
        .child(
            col()
                .w_full()
                .px(space::S24)
                .pb(space::S24)
                .items_center()
                .child(column),
        );
    crate::view::parts::scroll_bar(t, page)
}

fn empty(t: &Theme, tr: &T) -> El {
    col()
        .key("todo-empty")
        .mt(space::S16)
        .items_start()
        .child(
            text(tr.todo_empty_title())
                .key("todo-empty-title")
                .font(type_::TITLE)
                .color(t.text)
                .mb(space::S8),
        )
        .child(
            text(tr.todo_empty_body())
                .key("todo-empty-body")
                .font(type_::BODY)
                .color(t.text_muted)
                .mb(space::S16)
                .wrap(),
        )
        .child(
            Button::new("todo-write", tr.todo_write())
                .on_press(|s: &mut State, tx: &mut Tx| {
                    crate::nav::go(s, tx, crate::nav::Dest::Chat)
                })
                .el(t),
        )
}

fn section(
    s: &State,
    p: &TodoScreen,
    sec: &TodoSection,
    active: Option<&RowKey>,
    t: &Theme,
    tr: &T,
) -> El {
    let g = sec.group;
    let k = |part: &str| format!("todo-{}-{part}", group_key(g));
    let open = !p.closed.contains(&g);
    let shown = p.visible(sec);
    let mut group = col()
        .key(format!("todo-{}", group_key(g)))
        .mt(space::S24)
        .child(group_head(
            t,
            RowKey::TodoHead(g),
            (open, p.selected.as_ref() == Some(&RowKey::TodoHead(g))),
            (
                tr.todo_group(g),
                Some(sec.total),
                Some(tr.items_n(sec.total)),
            ),
            move |s: &mut State| todo::toggle(s, g),
            Vec::new(),
        ))
        .children(sec.rows[..shown].iter().map(|l| {
            let off = active != Some(&RowKey::Item(l.claim.id));
            outside_tab(off, || one(s, p, sec, l, t, tr))
        }));
    let hidden = sec.total - shown;
    if open && hidden > 0 {
        let add = more_step(hidden);
        let (key, less) = (k("more"), k("less"));
        group = group.child(row().min_h(size::ROW).items_center().child(aside(
            link(t, &key.clone(), tr.show_more_items(add), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    todo::show_more(s, g, add);
                    // Showing the rest, the link gives its place to «Mostrar menos».
                    if add == hidden && tx.focused() == Some(key.as_str()) {
                        tx.focus_when_shown(less.clone(), true);
                    }
                },
            ),
        )));
    } else if open && p.more.contains_key(&g) {
        let (key, more) = (k("less"), k("more"));
        group = group.child(row().min_h(size::ROW).items_center().child(aside(
            link(t, &key.clone(), tr.show_less().into(), false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    if let crate::state::Screen::Todo(p) = &mut s.screen {
                        p.more.remove(&g);
                    }
                    if tx.focused() == Some(key.as_str()) {
                        tx.focus(more.clone(), true);
                    }
                },
            ),
        )));
    }
    group
}

/// The row: the box that completes it (or the question's icon), the text, when it is due and, under
/// the text, its project and who; one that waits for an answer says so and answers there.
fn one(s: &State, p: &TodoScreen, sec: &TodoSection, line: &CardLine, t: &Theme, tr: &T) -> El {
    let at = RowKey::Item(line.claim.id);
    let key = at.key();
    let part = |n: &str| format!("{key}-{n}");
    let c = &line.claim;
    let shell = &s.chat.shell;
    let today = shell.now.with_timezone(&shell.tz).date_naive();
    let lead = match (c.kind, line.standing) {
        (ClaimKind::Task, Standing::Current) => Some(super::complete::check(
            t,
            tr,
            &key,
            c.id,
            &c.text,
            crate::screens::complete::busy(s, c.id),
        )),
        // It cannot be completed yet: the place stays, so the texts line up.
        (ClaimKind::Task, _) => None,
        _ => Some(
            icon(&icons::KIND_QUESTION, size::ICON)
                .key(part("icon"))
                .color(t.text_muted),
        ),
    };
    // «Hoje» already says the day.
    let due = tr
        .due_of(line, today)
        .filter(|_| sec.group != TodoGroup::Today)
        .map(|d| {
            let late = sec.group == TodoGroup::Overdue;
            let ink = late.then(|| Span::new(0, d.len()).color(t.warn_text));
            rich(d, ink.into_iter().collect())
                .key(part("meta"))
                .font(type_::ITEM_META)
                .color(t.text_muted)
                .max_w_frac(size::ITEM_META)
                .truncate()
        });
    let names = line.projects.iter().map(|n| {
        if n == INBOX_NAME {
            tr.inbox().to_owned()
        } else {
            n.clone()
        }
    });
    let whose = names
        .chain(line.people.iter().cloned())
        .collect::<Vec<_>>()
        .join(tr.meta_sep());
    let mut under = row()
        .key(part("under"))
        .mt(space::S4)
        .pl(size::CONTROL_SM + space::S8)
        .flex_wrap()
        .items_center()
        .gap(space::S8)
        .child(
            text(whose)
                .key(part("whose"))
                .font(type_::SMALL)
                .color(t.text_muted)
                .min_w(0.0)
                .wrap(),
        );
    let mut open = None;
    if let Standing::Pending(q) = line.standing {
        under = under.child(tag(
            t,
            Tag::Neutral,
            &part("pending"),
            tr.pending_tag().into(),
        ));
        if let Some(q) = shell.questions.iter().find(|x| x.id == q) {
            let msg = q.message;
            // One box per question: under the first item that waits on it.
            let first = p
                .sections
                .iter()
                .flatten()
                .flat_map(|s| &s.rows[..p.visible(s)])
                .find(|l| l.claim.pending_on == Some(q.id))
                .is_some_and(|l| l.claim.id == c.id);
            let answering = p.answering == Some(msg);
            open = (answering && first).then_some(q);
            let label = if answering {
                tr.answer_later()
            } else {
                tr.answer_here()
            };
            under = under.child(
                link(t, &part("answer"), label.into(), false)
                    .expanded(answering)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        crate::screens::project::toggle_answer(s, tx, msg);
                    }),
            );
        }
    }
    let item = col()
        .key(key.clone())
        .min_h(size::ROW)
        .py(space::S4)
        .px(space::S8)
        .mx(-space::S8)
        .radius(radius::MD)
        .child(
            row()
                .items_start()
                .gap(space::S8)
                .child(
                    row()
                        .key(part("lead"))
                        .w(size::CONTROL_SM)
                        .h(type_::BODY.line_height)
                        .center()
                        .children(lead),
                )
                .child(
                    with_chips(t, shown_text(line))
                        .key(part("text"))
                        .font(type_::BODY)
                        .color(t.text)
                        .wrap_anywhere()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .children(due)
                .children(shots(s, t, tr, &key, line)),
        )
        .child(under);
    let item = if p.selected.as_ref() == Some(&at) {
        item.fill(t.tint_selected)
    } else {
        item.hover_fill(t.tint_hover)
    };
    let item = focusable(item, at, c.text.clone());
    match open {
        // Beside the row, not in it: a press on the box does not open the item.
        Some(q) => col()
            .child(item)
            .child(super::ask::on_page(&s.chat, q, t, tr).mb(space::S8)),
        None => item,
    }
}

#[cfg(test)]
mod tests {
    use rune::{Key, Mods, Runtime};

    use crate::state::{Screen, State};
    use crate::testing::{CTRL, click, press, settle, text_of};

    /// «Pendências» opened the real way, over the notes of its board.
    fn live() -> Runtime<State> {
        use ibid_core::ports::Clock;
        let notes = crate::sample::todo_01();
        let clock = ibid_core::testing::FixedClock::at(&notes.clock().now().to_rfc3339());
        let backend = crate::testing::TestBackend::new(notes.shared(), clock, None);
        let mut rt = crate::testing::worker_rt(notes.chat(), backend);
        click(&mut rt, "nav-todo");
        settle(&mut rt, "the page", |rt| rt.find("todo-rows").is_some());
        assert_eq!(rt.state.chat.shell.todo, 3);
        rt
    }

    /// Scrolls to `k` and clicks it.
    fn reach(rt: &mut Runtime<State>, k: &str) {
        let key = k.to_owned();
        rt.update(move |_, tx| tx.scroll_into_view(key));
        for _ in 0..60 {
            rt.frame(0.016);
        }
        click(rt, k);
    }

    fn focused(rt: &Runtime<State>) -> Option<String> {
        let all = rt.elements();
        all.into_iter().find(|e| e.focused).and_then(|e| e.key)
    }

    #[test]
    fn a_task_is_completed_and_taken_back_with_the_keyboard_alone() {
        let mut rt = live();
        // Nothing has the focus: ↓ goes to the first head, then to its first task.
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        let task = focused(&rt).expect("a row");
        assert!(text_of(&rt, &format!("{task}-text")).starts_with("Cobrar da Locaweb"));
        assert_eq!(text_of(&rt, &format!("{task}-meta")), "venceu em 10/12");
        press(&mut rt, Key::Text(" ".into()), Mods::default());
        settle(&mut rt, "completed", |rt| rt.find(&task).is_none());
        assert_eq!(rt.state.chat.shell.todo, 2);
        assert_ne!(focused(&rt), None, "the focus goes to the next row");
        assert_eq!(text_of(&rt, "task-strip-what"), "Concluída agora");
        press(&mut rt, Key::Command('z'), CTRL);
        settle(&mut rt, "open again", |rt| rt.find(&task).is_some());
        assert_eq!(rt.state.chat.shell.todo, 3);
        assert!(rt.find("task-strip").is_none());
    }

    #[test]
    fn a_group_closes_shows_more_and_shows_less() {
        let mut rt = live();
        let shown = |rt: &Runtime<State>| match &rt.state.screen {
            Screen::Todo(p) => crate::screens::todo::rows(p).len(),
            _ => panic!("the page"),
        };
        let before = shown(&rt);
        reach(&mut rt, "todo-no-due-more");
        settle(&mut rt, "two more rows", |rt| shown(rt) == before + 2);
        reach(&mut rt, "todo-no-due-less");
        assert_eq!(shown(&rt), before);
        reach(&mut rt, "todo-overdue-head-toggle");
        assert_eq!(shown(&rt), before - 2);
        assert!(rt.find("todo-overdue-head").is_some());
        reach(&mut rt, "todo-overdue-head-toggle");
        settle(&mut rt, "open again", |rt| shown(rt) == before);
    }

    #[test]
    fn an_item_opens_beside_the_page_and_a_question_is_answered_in_place() {
        let mut rt = live();
        let q = rt.state.chat.shell.questions[0].clone();
        let row = match &rt.state.screen {
            Screen::Todo(p) => p
                .sections
                .iter()
                .flatten()
                .flat_map(|s| &s.rows)
                .find(|l| l.claim.pending_on == Some(q.id))
                .map(|l| format!("row-{}", l.claim.id.0))
                .expect("the waiting question"),
            _ => panic!("the page"),
        };
        reach(&mut rt, &format!("{row}-answer"));
        let first = format!("option-{}-0", q.message.0);
        settle(&mut rt, "the box", |rt| rt.find(&first).is_some());
        reach(&mut rt, &first);
        settle(&mut rt, "answered", |rt| {
            rt.state.chat.shell.questions.is_empty()
        });
        rt.update(|s, tx| crate::nav::focus_home(s, tx));
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Down, Mods::default());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.state.panel.is_some());
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.state.panel.is_none());
        assert!(rt.find("todo-rows").is_some());
    }
}
