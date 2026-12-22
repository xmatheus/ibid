//! The groups of the project page close and open from their heads: by click, Enter, Space, ← and
//! →; a closed group keeps only its head with the count, the arrows skip its rows, and the choice
//! holds for every project and across a restart.

use std::sync::Arc;

use ibid_core::model::ClaimKind;
use ibid_core::ports::Clock;
use ibid_core::project_page::PageGroup;
use ibid_core::testing::{FixedClock, MemStore};
use ibid_core::usecases::collapsed_groups;
use pollster::block_on;
use rune::{Key, Mods, Runtime};

use crate::app::SIZE;
use crate::scenes::SCENES;
use crate::screens::project::{ProjectScreen, RowKey, listed, rows};
use crate::state::{Chat, Screen, State};
use crate::testing::{TestBackend, chat_state, click, el, press, rt_sized, settle, text_of};
use crate::worker::{Job, Seq, Worker};

const DECISION: PageGroup = PageGroup::Kind(ClaimKind::Decision);

fn scene(name: &str) -> (Runtime<State>, std::sync::mpsc::Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES.iter().find(|(n, _)| *n == name).expect("scene");
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    s.host_at = Some(1e9);
    (rt_sized(s, SIZE, false), inbox)
}

fn page(rt: &Runtime<State>) -> &ProjectScreen {
    match &rt.state.screen {
        Screen::Project(p) => p,
        _ => panic!("no project page"),
    }
}

/// Long frames: the layout's motion ends.
fn rest(rt: &mut Runtime<State>) {
    for _ in 0..4 {
        rt.frame(0.5);
    }
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// The keys of the rows of section `k` on the page as the core reads it.
fn rows_of(rt: &Runtime<State>, k: ClaimKind) -> Vec<String> {
    let p = page(rt);
    let sec = p
        .page
        .as_ref()
        .unwrap()
        .sections
        .iter()
        .find(|s| s.kind == k)
        .unwrap();
    listed(sec)
        .iter()
        .map(|l| RowKey::Item(l.claim.id).key())
        .collect()
}

#[test]
fn every_group_head_is_a_button_that_says_its_name_its_count_and_whether_it_is_open() {
    let (rt, _) = scene("projeto");
    for (key, label) in [
        ("section-decision-head-toggle", "Decisões, 9 itens"),
        ("section-task-head-toggle", "Tarefas, 14 itens"),
        ("section-question-head-toggle", "Dúvidas, 5 itens"),
        ("section-fact-head-toggle", "Fatos, 7 itens"),
        ("section-idea-head-toggle", "Ideias, 2 itens"),
        ("section-host-head-toggle", "Issues e PRs abertos, 6"),
    ] {
        let e = el(&rt, key);
        assert_eq!(e.role, "button", "{key}");
        assert_eq!(e.label.as_deref(), Some(label));
        assert_eq!(e.expanded, Some(true), "{key} starts open");
        let chevron = format!("{key}-chevron");
        assert!(rt.find(&chevron).is_some(), "{key}: the chevron");
    }
}

#[test]
fn a_click_closes_a_group_to_its_head_and_only_what_is_below_moves_up() {
    let (mut rt, jobs) = scene("projeto");
    let head = el(&rt, "section-decision-head").rect;
    let task_head = el(&rt, "section-task-head").rect;
    let decisions = rows_of(&rt, ClaimKind::Decision);
    assert!(rt.find(&decisions[0]).is_some());
    click(&mut rt, "section-decision-head-toggle");
    rest(&mut rt);
    assert_eq!(
        el(&rt, "section-decision-head-toggle").expanded,
        Some(false)
    );
    assert_eq!(
        el(&rt, "section-decision-head").rect,
        head,
        "the head stays"
    );
    assert_eq!(
        crate::testing::text_of(&rt, "section-decision-head-count"),
        "9",
        "with its count"
    );
    for k in &decisions {
        assert!(rt.find(k).is_none(), "{k} hidden");
    }
    assert!(rt.find("section-decision-more").is_none());
    // The links at the end stay, in their place, and act on their own.
    let replaced = el(&rt, "section-decision-replaced");
    assert!(replaced.rect[0] + replaced.rect[2] <= head[0] + head[2] + 0.5);
    let moved = el(&rt, "section-task-head").rect;
    assert!(moved[1] < task_head[1], "the next group moves up");
    assert_eq!(moved[3], task_head[3], "without changing size");
    assert!(rt.state.chat.shell.collapsed.contains(&DECISION));
    assert!(
        jobs.try_iter()
            .any(|(_, j)| j == Job::SaveCollapsed(DECISION, true)),
        "the choice is saved"
    );
    // The screen reader hears the closed state from the button.
    assert_eq!(
        el(&rt, "section-decision-head-toggle").label.as_deref(),
        Some("Decisões, 9 itens")
    );

    click(&mut rt, "section-decision-head-toggle");
    rest(&mut rt);
    assert_eq!(el(&rt, "section-decision-head-toggle").expanded, Some(true));
    assert!(rt.find(&decisions[0]).is_some(), "open again");
    assert_eq!(el(&rt, "section-task-head").rect, task_head);
}

#[test]
fn a_link_at_the_end_of_a_closed_head_still_acts_and_opens_its_group() {
    let (mut rt, _) = scene("projeto");
    click(&mut rt, "section-decision-head-toggle");
    click(&mut rt, "section-decision-replaced");
    assert!(page(&rt).past_open.contains(&ClaimKind::Decision));
    assert_eq!(el(&rt, "section-decision-head-toggle").expanded, Some(true));
    assert!(
        rt.find("section-decision-past").is_some(),
        "what no longer holds shows"
    );
}

#[test]
fn the_host_group_closes_and_the_refresh_stays_at_its_end() {
    let (mut rt, jobs) = scene("projeto-issues");
    rest(&mut rt);
    click(&mut rt, "section-host-head-toggle");
    rest(&mut rt);
    assert_eq!(el(&rt, "section-host-head-toggle").expanded, Some(false));
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.key.as_deref().is_some_and(|k| k.starts_with("issue-"))),
        "no issue or PR row"
    );
    assert!(rt.find("host-closed").is_none());
    let _ = jobs.try_iter().count();
    click(&mut rt, "host-read");
    assert!(
        jobs.try_iter().any(|(_, j)| j == Job::ReadHost),
        "«Atualizar» reads with the group closed"
    );
}

#[test]
fn the_heads_join_the_arrows_and_a_closed_group_is_skipped() {
    let (mut rt, _) = scene("projeto");
    let decisions = rows_of(&rt, ClaimKind::Decision);
    // From the unorganized row, ↓ reaches the decisions' head, then the first decision.
    rt.update(|s, tx| {
        if let Screen::Project(p) = &mut s.screen {
            crate::screens::project::choose(&mut p.selected, tx, RowKey::Unorganized);
        }
    });
    rt.frame(0.016);
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("section-decision-head-toggle")
    );
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(focused(&rt), Some(decisions[0].clone()));
    press(&mut rt, Key::Up, Mods::default());
    // Enter closes, ↓ skips the closed rows to the next head.
    press(&mut rt, Key::Enter, Mods::default());
    assert_eq!(
        el(&rt, "section-decision-head-toggle").expanded,
        Some(false)
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("section-decision-head-toggle")
    );
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("section-task-head-toggle"));
    press(&mut rt, Key::Up, Mods::default());
    // → opens, ← closes, Space toggles.
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(el(&rt, "section-decision-head-toggle").expanded, Some(true));
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(
        el(&rt, "section-decision-head-toggle").expanded,
        Some(true),
        "stays open"
    );
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(
        el(&rt, "section-decision-head-toggle").expanded,
        Some(false)
    );
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    assert_eq!(el(&rt, "section-decision-head-toggle").expanded, Some(true));
    assert_eq!(
        focused(&rt).as_deref(),
        Some("section-decision-head-toggle")
    );
}

#[test]
fn closing_the_group_of_the_chosen_row_moves_the_choice_to_its_head() {
    let (mut rt, _) = scene("projeto");
    // The scene chooses the first task.
    assert!(matches!(page(&rt).selected, Some(RowKey::Item(_))));
    click(&mut rt, "section-task-head-toggle");
    assert_eq!(
        page(&rt).selected,
        Some(RowKey::Head(PageGroup::Kind(ClaimKind::Task)))
    );
}

#[test]
fn a_closed_group_is_closed_on_every_project_page() {
    let (notes, id) = crate::sample::project_01();
    let mut s = chat_state(notes.chat());
    s.chat.shell.collapsed.insert(PageGroup::Host);
    let mut rt = rt_sized(s, SIZE, false);
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(id)));
    rt.frame(0.016);
    assert!(page(&rt).collapsed.contains(&PageGroup::Host));
}

#[test]
fn a_closed_group_is_remembered_across_a_restart() {
    let (notes, id) = crate::sample::project_01();
    let store: Arc<MemStore> = notes.shared();
    let at = notes.clock().now().to_rfc3339();
    let start = |store: &Arc<MemStore>| {
        let backend = TestBackend::new(store.clone(), FixedClock::at(&at), None);
        let mut rt = crate::testing::worker_rt(Chat::default(), backend);
        rt.state.worker.as_ref().unwrap().send(Job::Reload).unwrap();
        settle(&mut rt, "the chat", |rt| rt.state.chat.shell.loaded);
        rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(id)));
        settle(&mut rt, "the page", |rt| page(rt).page.is_some());
        rt
    };
    let mut rt = start(&store);
    assert_eq!(el(&rt, "section-idea-head-toggle").expanded, Some(true));
    let key = "section-idea-head-toggle".to_owned();
    rt.update(move |_, tx| tx.scroll_into_view(key));
    rt.frame(0.5);
    click(&mut rt, "section-idea-head-toggle");
    settle(&mut rt, "the choice saved", |_| {
        block_on(collapsed_groups(&*store)) == Ok(vec![PageGroup::Kind(ClaimKind::Idea)])
    });
    drop(rt);
    let rt = start(&store);
    assert_eq!(
        el(&rt, "section-idea-head-toggle").expanded,
        Some(false),
        "still closed after a restart"
    );
    assert_eq!(el(&rt, "section-decision-head-toggle").expanded, Some(true));
}

/// «Por data»: the toggle at the end of the status line lists every item newest first under day
/// heads, each row with its kind; «N inativos» opens what no longer holds; the choice is saved for
/// every project.
#[test]
fn by_date_lists_newest_first_under_day_heads_and_the_choice_is_saved() {
    let (mut rt, jobs) = scene("projeto");
    assert!(rt.find("page-by-date").is_none(), "by kind at first");
    click(&mut rt, "page-order-date");
    rest(&mut rt);
    assert!(
        jobs.try_iter()
            .any(|(_, j)| j == Job::SavePageOrder(ibid_core::usecases::PageOrder::ByDate)),
        "remembered"
    );
    assert_eq!(
        rt.state.chat.shell.page_order,
        ibid_core::usecases::PageOrder::ByDate
    );
    assert!(rt.find("section-decision").is_none(), "no groups by kind");
    let heads: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with("page-day-")))
        .map(|e| e.text.unwrap_or_default())
        .collect();
    assert_eq!(heads.first().map(String::as_str), Some("Hoje"), "{heads:?}");
    let first = crate::screens::project::dated(page(&rt).page.as_ref().unwrap())[0]
        .claim
        .id;
    let key = RowKey::Item(first).key();
    assert!(
        rt.find(&format!("{key}-kind")).is_some(),
        "the kind as a tag"
    );
    assert!(
        rt.find("section-host").is_some(),
        "the issues and PRs stay below"
    );
    assert_eq!(text_of(&rt, "page-inactive-title"), "15 inativos");
    let before = rows(page(&rt)).len();
    rt.update(|_, tx| tx.scroll_into_view("page-inactive"));
    rest(&mut rt);
    click(&mut rt, "page-inactive");
    rest(&mut rt);
    assert_eq!(rows(page(&rt)).len(), before + 15);
    rt.update(|_, tx| tx.scroll_into_view("page-order"));
    rest(&mut rt);
    click(&mut rt, "page-order-kind");
    rest(&mut rt);
    assert!(rt.find("section-decision").is_some());
}
