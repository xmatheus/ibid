//! The project icon and its colour, in the window without a window: the kind follows the links, the
//! popover's keys, Esc order, the focus coming back, what the screen reader hears and the rows that
//! do not move.

use ibid_core::ids::EntityId;
use ibid_core::model::ProjectColor;
use ibid_core::ports::{Repos, Store};
use ibid_core::testing::FixedClock;
use ibid_core::usecases::{link_repo, sidebar, unlink_repo};
use pollster::block_on;
use rune::{Key, LiveRegion, Mods, Runtime};

use crate::app::SIZE;
use crate::boards_test::scene;
use crate::i18n::Lang;
use crate::sample::{Notes, colored, project_id};
use crate::screens::color::{self, ColorFrom, HEAD_BUTTON, row_icon_key, row_key};
use crate::state::{SendError, State};
use crate::testing::{
    SlowSearch, TestBackend, chat_of, chat_rt, click, el, press, settle, tab_to, text_of, worker_rt,
};
use crate::worker::Event;

const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn color_of(rt: &Runtime<State>, id: EntityId) -> ProjectColor {
    color::row_of(&rt.state, id).expect("the sidebar row").color
}

fn id_of(rt: &Runtime<State>, name: &str) -> EntityId {
    chat_of(rt)
        .shell
        .projects
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no project {name}"))
        .id
}

/// The api page of `projeto/03`, the popover still closed.
fn api_page(dark: bool) -> (Runtime<State>, EntityId) {
    let mut rt = scene("cor-projeto", Lang::Pt, SIZE, dark);
    rt.update(|s, _| color::close(s));
    rt.frame(0.016);
    let api = id_of(&rt, "api");
    (rt, api)
}

/// The sidebar read again, as the worker reports it.
fn reload(rt: &mut Runtime<State>, n: &Notes) {
    let (inbox, rows) = block_on(sidebar(n.store())).unwrap();
    rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(inbox, rows)));
    rt.frame(0.016);
}

#[test]
fn the_icon_is_a_book_with_a_linked_repository_and_a_folder_without() {
    let n = Notes::new();
    n.project("migração");
    let id = project_id(&n, "migração");
    let mut rt = chat_rt(n.chat());
    let kind = |rt: &Runtime<State>| el(rt, &row_icon_key(id)).label;
    assert_eq!(kind(&rt).as_deref(), Some("projeto sem repositório"));
    let repo = "acme/migracao".parse().unwrap();
    block_on(link_repo(n.store(), n.clock(), id, &repo)).unwrap();
    reload(&mut rt, &n);
    assert_eq!(
        kind(&rt).as_deref(),
        Some("projeto com repositório do GitHub")
    );
    block_on(unlink_repo(n.store(), n.clock(), id, &repo)).unwrap();
    reload(&mut rt, &n);
    assert_eq!(kind(&rt).as_deref(), Some("projeto sem repositório"));
}

#[test]
fn notas_sem_projeto_keeps_the_inbox_icon_with_no_button() {
    let mut rt = scene("sem-projeto", Lang::Pt, SIZE, false);
    rt.frame(0.016);
    assert!(rt.find("page-icon-inbox").is_some());
    assert!(rt.find(HEAD_BUTTON).is_none());
}

#[test]
fn arrows_walk_the_swatches_and_esc_closes_with_no_change() {
    let (mut rt, api) = api_page(false);
    let button = el(&rt, HEAD_BUTTON);
    assert_eq!(button.rect[2..], [32.0, 32.0], "a 32 button");
    assert_eq!(
        button.label.as_deref(),
        Some("Trocar a cor do ícone de api")
    );
    click(&mut rt, HEAD_BUTTON);
    assert_eq!(
        el(&rt, "colors").label.as_deref(),
        Some("Cor do ícone de api")
    );
    assert_eq!(focused(&rt).as_deref(), Some("swatch-teal"));
    assert_eq!(text_of(&rt, "colors-name-text"), "Turquesa");
    assert_eq!(text_of(&rt, "colors-name-chosen"), "· escolhida");
    press(&mut rt, Key::Right, Mods::NONE);
    assert_eq!(focused(&rt).as_deref(), Some("swatch-indigo"));
    assert_eq!(text_of(&rt, "colors-name-text"), "Anil");
    assert!(rt.find("colors-name-chosen").is_none());
    press(&mut rt, Key::Left, Mods::NONE);
    press(&mut rt, Key::Left, Mods::NONE);
    assert_eq!(focused(&rt).as_deref(), Some("swatch-green"));
    // Nine swatches of 24 with 8 between them; the chosen one has the ring and the check.
    let rects: Vec<_> = ProjectColor::ALL
        .iter()
        .map(|c| el(&rt, &format!("swatch-{}", c.as_str())).rect)
        .collect();
    for w in rects.windows(2) {
        assert_eq!(w[0][2..], [24.0, 24.0]);
        assert_eq!(w[1][0] - (w[0][0] + w[0][2]), 8.0);
    }
    assert!(el(&rt, "swatch-teal").border_color.is_some());
    assert!(el(&rt, "swatch-indigo").border_color.is_none());
    assert_eq!(rt.find("swatch-check").map(|_| ()), Some(()));
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("colors").is_none(), "Esc closes");
    assert_eq!(focused(&rt).as_deref(), Some(HEAD_BUTTON), "focus returns");
    assert_eq!(color_of(&rt, api), ProjectColor::Teal, "no change");
}

#[test]
fn shift_f10_and_the_menu_key_on_a_sidebar_row_open_the_popover_on_its_icon() {
    let mut rt = scene("cores-barra", Lang::Pt, SIZE, false);
    let notas = id_of(&rt, "notas");
    for (key, mods) in [(Key::Function(10), SHIFT), (Key::ContextMenu, Mods::NONE)] {
        tab_to(&mut rt, &row_key(notas));
        press(&mut rt, key, mods);
        let open = rt.state.colors.open.clone().expect("the popover opens");
        assert_eq!((open.project, open.from), (notas, ColorFrom::Row));
        assert_eq!(focused(&rt).as_deref(), Some("swatch-violet"));
        // Hangs under the row's icon.
        let (icon, pop) = (el(&rt, &row_icon_key(notas)).rect, el(&rt, "colors").rect);
        assert_eq!(pop[0], icon[0]);
        assert!(pop[1] > icon[1] + icon[3]);
        press(&mut rt, Key::Escape, Mods::NONE);
        assert!(rt.find("colors").is_none());
        assert_eq!(
            focused(&rt),
            Some(row_key(notas)),
            "focus returns to the row"
        );
    }
}

#[test]
fn esc_closes_the_popover_before_the_item_panel() {
    let (mut rt, api) = api_page(false);
    let n = colored();
    let claim = block_on(n.store().claims_of_entity(project_id(&n, "api"))).unwrap()[0].id;
    rt.update(move |s, tx| crate::screens::item::open(s, tx, claim, HEAD_BUTTON));
    rt.frame(0.016);
    rt.update(move |s, _| color::open(s, api, ColorFrom::Head));
    rt.frame(0.016);
    assert!(rt.find("colors").is_some());
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("colors").is_none(), "the popover first");
    assert!(rt.state.panel.is_some(), "the panel stays");
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.state.panel.is_none(), "then the panel");
}

/// The coloured notes with a real worker over them, on the chat.
fn with_worker(n: &Notes) -> Runtime<State> {
    let backend = TestBackend::new(n.shared(), FixedClock::at("2026-12-18T14:02:00Z"), None);
    worker_rt(n.chat(), backend)
}

#[test]
fn enter_saves_at_once_closes_returns_the_focus_and_is_heard() {
    let n = colored();
    let mut rt = with_worker(&n);
    let api = id_of(&rt, "api");
    tab_to(&mut rt, &row_key(api));
    press(&mut rt, Key::Function(10), SHIFT);
    press(&mut rt, Key::Right, Mods::NONE);
    rt.take_announcements();
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors").is_none(), "closes at once");
    assert_eq!(focused(&rt), Some(row_key(api)));
    settle(&mut rt, "the colour saved", |rt| {
        color_of(rt, api) == ProjectColor::Indigo
    });
    assert_eq!(
        block_on(n.store().project_color(api)).unwrap(),
        ProjectColor::Indigo
    );
    assert!(
        rt.take_announcements()
            .contains(&("Cor de api: anil".to_owned(), LiveRegion::Polite)),
        "the screen reader hears it"
    );
}

#[test]
fn a_double_press_asks_once() {
    let n = colored();
    let mut rt = with_worker(&n);
    let notas = id_of(&rt, "notas");
    rt.update(move |s, _| {
        for _ in 0..2 {
            color::open(s, notas, ColorFrom::Row);
            color::choose(s, ProjectColor::Plum);
        }
        // The colour in force asks nothing either.
        color::open(s, notas, ColorFrom::Row);
        color::choose(s, ProjectColor::Violet);
    });
    // Violet is the colour in force, but Plum is on its way: Violet goes back to it.
    assert_eq!(rt.state.colors.asks.len(), 2);
    settle(&mut rt, "both answered", |rt| {
        rt.state.colors.asks.is_empty()
    });
    assert_eq!(color_of(&rt, notas), ProjectColor::Violet);
    rt.update(move |s, _| {
        color::open(s, notas, ColorFrom::Row);
        color::choose(s, ProjectColor::Violet);
    });
    assert!(
        rt.state.colors.asks.is_empty(),
        "the colour in force asks nothing"
    );
}

#[test]
fn a_refused_colour_keeps_the_old_one_and_says_so() {
    let n = colored();
    let (slow, release) = SlowSearch::new(n.shared());
    drop(release);
    slow.fail_writes
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let backend = TestBackend::new(slow, FixedClock::at("2026-12-18T14:02:00Z"), None);
    let mut rt = worker_rt(n.chat(), backend);
    let api = id_of(&rt, "api");
    rt.take_announcements();
    rt.update(move |s, _| {
        color::open(s, api, ColorFrom::Row);
        color::choose(s, ProjectColor::Plum);
    });
    settle(&mut rt, "the refusal", |rt| rt.state.colors.asks.is_empty());
    assert_eq!(color_of(&rt, api), ProjectColor::Teal);
    assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Store));
    assert!(
        rt.take_announcements().contains(&(
            "Não feito: o banco de notas não respondeu".to_owned(),
            LiveRegion::Assertive
        )),
        "the screen reader hears it"
    );
    assert_eq!(
        block_on(n.store().project_color(api)).unwrap(),
        ProjectColor::Teal
    );
}

#[test]
fn a_reply_for_a_project_no_longer_listed_is_dropped() {
    let mut rt = scene("cores-barra", Lang::Pt, SIZE, false);
    let gone = EntityId::new(chrono::Utc::now());
    let before = chat_of(&rt).shell.projects.clone();
    rt.take_announcements();
    rt.update(move |s, tx| {
        s.colors.asks.insert(77, (gone, ProjectColor::Plum));
        crate::events::apply(s, tx, Event::Done(77));
    });
    rt.frame(0.016);
    assert!(rt.state.colors.asks.is_empty());
    assert_eq!(chat_of(&rt).shell.projects, before);
    assert!(rt.take_announcements().is_empty());
}

#[test]
fn a_colour_changes_only_the_icon_stroke_and_no_row_moves() {
    for dark in [false, true] {
        let mut rt = scene("cores-barra", Lang::Pt, SIZE, dark);
        let site = id_of(&rt, crate::sample::SITE);
        let key = row_key(site);
        let parts = [
            key.clone(),
            format!("{key}-label"),
            format!("{key}-count"),
            row_icon_key(site),
        ];
        let rects = |rt: &Runtime<State>| parts.iter().map(|k| el(rt, k).rect).collect::<Vec<_>>();
        let first = rects(&rt);
        assert_eq!(first[3][2..], [16.0, 16.0]);
        let t = crate::theme::theme(dark);
        for c in ProjectColor::ALL {
            rt.update(move |s, _| {
                for r in &mut s.chat.shell.projects {
                    r.color = c;
                }
            });
            rt.frame(0.016);
            assert_eq!(rects(&rt), first, "{c:?}: nothing moves");
            assert_eq!(
                el(&rt, &row_icon_key(site)).text_color,
                Some(t.project(c)),
                "{c:?} in {}",
                if dark { "dark" } else { "light" }
            );
            assert_eq!(
                el(&rt, &format!("{key}-label")).text_color,
                Some(t.text_muted),
                "the name keeps its colour"
            );
        }
    }
}
