//! The item as a page (Configurações › Aparência › «Em página», and «Abrir em página» in the panel), in
//! headless mode.

use std::sync::mpsc::Receiver;

use ibid_core::testing::FixedClock;
use ibid_core::usecases::ItemOpening;
use rune::{Key, Mods, Runtime};

use crate::app::SIZE;
use crate::scenes::SCENES;
use crate::screens::item::{COLLAPSE, EXPAND, KEY};
use crate::screens::project::RowKey;
use crate::state::{Screen, State};
use crate::testing::{
    TestBackend, chat_state, click, el, press, rt_sized, settle, text_of, worker_rt,
};
use crate::worker::{Job, Seq, Worker};

fn scene(name: &str, size: (f32, f32)) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES.iter().find(|(n, _)| *n == name).expect("scene");
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    s.host_at = Some(1e9);
    let mut rt = rt_sized(s, size, false);
    rt.frame(0.0);
    (rt, inbox)
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// On screen: the page an item hides stays mounted, with no size.
fn shown(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements()
        .iter()
        .any(|e| e.key.as_deref() == Some(key) && e.rect[2] > 0.0 && e.rect[3] > 0.0)
}

fn as_page(rt: &Runtime<State>) -> bool {
    crate::screens::item::as_page(&rt.state)
}

/// Scene `name` with the panel closed and items set to open as a page.
fn closed_as_page(name: &str) -> (Runtime<State>, Receiver<(Seq, Job)>, String) {
    let (mut rt, inbox) = scene(name, SIZE);
    let back = rt.state.panel.as_ref().unwrap().back_to.clone();
    rt.update(|s, tx| {
        crate::screens::item::close(s, tx);
        s.chat.shell.item_opening = ItemOpening::Page;
    });
    rt.frame(0.016);
    (rt, inbox, back)
}

#[test]
fn every_way_of_opening_an_item_honours_the_page_setting() {
    // A row of the project page.
    let (mut rt, _inbox, row) = closed_as_page("item");
    let Some(RowKey::Item(id)) = (match &rt.state.screen {
        Screen::Project(p) => p.selected.clone(),
        _ => None,
    }) else {
        panic!("a chosen item row");
    };
    rt.update(move |s, tx| crate::screens::project::enter(s, tx, RowKey::Item(id), false));
    rt.frame(0.016);
    assert!(as_page(&rt), "from the project row");
    assert!(!shown(&rt, "page-head"), "in place of the page");
    assert!(
        rt.find("field").is_some(),
        "the composer stays, as on the page it came from"
    );
    assert_eq!(el(&rt, KEY).role, "region");
    assert!(!shown(&rt, &row));
    // The text of a card's row in the chat: `the_page_saves_an_edit_and_follows_the_new_item`.
    // The search.
    rt.update(crate::screens::item::close);
    rt.update(move |s, tx| crate::screens::palette::open_item(s, tx, id, "field"));
    rt.frame(0.016);
    assert!(as_page(&rt), "from the search");
    // Beside (the default): the panel.
    let (rt, _) = scene("item", SIZE);
    assert!(!as_page(&rt));
    assert!(rt.find(EXPAND).is_some());
}

#[test]
fn expand_and_collapse_keep_the_focus_and_the_scroll() {
    let (mut rt, _inbox) = scene("item", SIZE);
    let row = rt.state.panel.as_ref().unwrap().back_to.clone();
    let y = el(&rt, &row).rect[1];
    assert_eq!(text_of(&rt, EXPAND), "");
    assert_eq!(
        el(&rt, EXPAND).label.as_deref(),
        Some("Abrir em página inteira")
    );
    click(&mut rt, EXPAND);
    rt.frame(0.016);
    assert!(as_page(&rt));
    assert_eq!(
        rt.state.chat.shell.item_opening,
        ItemOpening::Beside,
        "once, the setting stays"
    );
    assert_eq!(focused(&rt).as_deref(), Some(COLLAPSE));
    assert_eq!(
        el(&rt, COLLAPSE).label.as_deref(),
        Some("Abrir no painel lateral")
    );
    assert!(
        (el(&rt, "item-bar").rect[2] - (SIZE.0 - crate::theme::size::SIDEBAR)).abs() < 0.5,
        "the whole content area, not a centred strip"
    );
    click(&mut rt, COLLAPSE);
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(!as_page(&rt) && rt.state.panel.is_some(), "the panel again");
    assert_eq!(focused(&rt).as_deref(), Some(EXPAND));
    assert!(
        (el(&rt, &row).rect[1] - y).abs() < 0.5,
        "the list where it was"
    );
}

#[test]
fn esc_closes_the_edit_then_the_page_and_the_focus_goes_back() {
    let (mut rt, _inbox) = scene("item", SIZE);
    let row = rt.state.panel.as_ref().unwrap().back_to.clone();
    click(&mut rt, EXPAND);
    click(&mut rt, "item-act-edit");
    assert!(
        rt.find("item-edit-field").is_some(),
        "the edit works as a page"
    );
    press(&mut rt, Key::Escape, Mods::default());
    assert!(as_page(&rt), "Esc closes the edit first");
    assert!(rt.find("item-edit-field").is_none());
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none(), "then the page");
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(shown(&rt, "page-head"), "the project page is back");
    assert_eq!(focused(&rt), Some(row));
    // «Voltar» does the same.
    let (mut rt, _inbox) = scene("item", SIZE);
    click(&mut rt, EXPAND);
    assert_eq!(text_of(&rt, "item-back"), "Voltar");
    click(&mut rt, "item-back");
    assert!(rt.state.panel.is_none());
}

#[test]
fn the_page_saves_an_edit_and_follows_the_new_item() {
    use ibid_core::ports::Clock;
    let notes = crate::sample::board_09();
    let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
    let mut rt = crate::testing::started(worker_rt(
        notes.chat(),
        TestBackend::new(notes.shared(), clock, None),
    ));
    rt.update(|s, _| s.chat.shell.item_opening = ItemOpening::Page);
    let card = rt.state.chat.stream.cards.last().unwrap().clone();
    click(&mut rt, &format!("what-{}-0", card.message.id.0));
    settle(&mut rt, "a página leu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    assert!(as_page(&rt));
    let was = rt.state.panel.as_ref().unwrap().id;
    click(&mut rt, "item-act-edit");
    crate::testing::typ(&mut rt, " já");
    press(
        &mut rt,
        Key::Enter,
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    );
    settle(&mut rt, "guardado", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id != was && p.page.as_ref().is_some_and(|pg| pg.line.claim.id == p.id)
        })
    });
    assert!(as_page(&rt), "still a page");
    assert!(text_of(&rt, "item-text").ends_with(" já"));
}

#[test]
fn the_choice_is_saved_at_once_and_read_again_on_the_next_start() {
    use ibid_core::ports::Clock;
    let notes = crate::sample::board_09();
    let start = || {
        let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
        crate::testing::started(worker_rt(
            notes.chat(),
            TestBackend::new(notes.shared(), clock, None),
        ))
    };
    let mut rt = start();
    assert_eq!(rt.state.chat.shell.item_opening, ItemOpening::Beside);
    rt.update(|s, tx| {
        crate::nav::go(s, tx, crate::nav::Dest::Settings);
        crate::screens::settings::choose_section(s, crate::screens::settings::Section::Appearance);
    });
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "settings-opening-label"), "Abrir itens");
    rt.take_announcements();
    click(&mut rt, "opening-seg-page");
    assert_eq!(
        rt.state.chat.shell.item_opening,
        ItemOpening::Page,
        "applies at once"
    );
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Os itens abrem em página inteira")
    );
    let h = el(&rt, "settings-opening-field").rect[3];
    settle(&mut rt, "guardado", |rt| {
        rt.state.settings.saving.is_empty()
    });
    assert_eq!(
        el(&rt, "settings-opening-field").rect[3],
        h,
        "never changes size"
    );
    assert_eq!(
        pollster::block_on(ibid_core::usecases::item_opening(&*notes.shared())),
        Ok(ItemOpening::Page)
    );
    drop(rt);
    let rt = start();
    assert_eq!(
        rt.state.chat.shell.item_opening,
        ItemOpening::Page,
        "after a restart"
    );
}

#[test]
fn a_choice_the_database_refuses_goes_back_and_says_so_in_the_same_height() {
    let (mut rt, inbox) = scene("ajustes-aparencia", SIZE);
    let h = el(&rt, "settings-opening-field").rect[3];
    inbox.try_iter().count();
    click(&mut rt, "opening-seg-page");
    let seq = inbox
        .try_iter()
        .find(|(_, j)| matches!(j, Job::SaveItemOpening(ItemOpening::Page)))
        .map(|(s, _)| s)
        .expect("the save");
    rt.update(move |s, tx| {
        crate::events::apply(
            s,
            tx,
            crate::worker::Event::Failed(
                Some(seq),
                crate::worker::JobError::Setting(crate::worker::Setting::ItemOpening),
            ),
        )
    });
    rt.frame(0.016);
    assert_eq!(rt.state.chat.shell.item_opening, ItemOpening::Beside);
    assert_eq!(text_of(&rt, "settings-opening-error"), "Não salvo");
    assert_eq!(el(&rt, "settings-opening-field").rect[3], h);
}

#[test]
fn narrow_the_page_is_the_same_and_beside_stays_a_modal() {
    let (mut rt, _inbox) = scene("item-estreita", (720.0, 480.0));
    assert!(rt.find("item-scrim").is_some(), "beside: over the list");
    click(&mut rt, EXPAND);
    rt.frame(0.016);
    assert!(rt.find("item-scrim").is_none(), "as a page: no scrim");
    assert!(as_page(&rt));
    assert!(el(&rt, KEY).rect[2] <= 720.0);
}

#[test]
fn a_chat_read_asked_before_the_choice_does_not_undo_it() {
    let (mut rt, _inbox) = scene("ajustes-aparencia", SIZE);
    let older = rt.state.worker.as_ref().unwrap().send(Job::Reload).unwrap();
    rt.update(move |s, _| s.chat.shell.reloading = Some(older));
    click(&mut rt, "opening-seg-page");
    let stale = |rt: &mut Runtime<State>, opening| {
        let mut chat = crate::state::Chat::default();
        chat.shell.item_opening = opening;
        rt.update(move |s, tx| {
            crate::events::apply(s, tx, crate::worker::Event::Loaded(Box::new(chat)))
        });
        rt.frame(0.016);
    };
    stale(&mut rt, ItemOpening::Beside);
    assert_eq!(
        rt.state.chat.shell.item_opening,
        ItemOpening::Page,
        "the older read does not revert the choice"
    );
    // A read asked after the choice holds.
    let newer = rt.state.worker.as_ref().unwrap().send(Job::Reload).unwrap();
    rt.update(move |s, _| s.chat.shell.reloading = Some(newer));
    stale(&mut rt, ItemOpening::Beside);
    assert_eq!(rt.state.chat.shell.item_opening, ItemOpening::Beside);
}

#[test]
fn in_a_very_wide_window_the_two_columns_stay_together_in_the_middle() {
    let (rt, _inbox) = scene("item-pagina", (2000.0, 900.0));
    let (main, side, bar) = (
        el(&rt, "item-main").rect,
        el(&rt, "item-side").rect,
        el(&rt, "item-bar").rect,
    );
    assert!(
        (side[0] - (main[0] + main[2])).abs() < 2.0,
        "the side column starts where the main one ends: {main:?} {side:?}"
    );
    let area = el(&rt, KEY).rect;
    let (left, right) = (main[0] - area[0], area[0] + area[2] - (side[0] + side[2]));
    assert!(
        (left - right).abs() < 2.0 && left > 100.0,
        "the pair is centred in the content area: {left} {right}"
    );
    assert!(
        (bar[0] - main[0]).abs() < 1.0 && (bar[2] - (main[2] + side[2])).abs() < 2.0,
        "the bar spans the pair, not the window: {bar:?}"
    );
}
