//! The project icon and its colour, in the window without a window: the kind follows the links, the
//! popover's keys, Esc order, the focus coming back, what the screen reader hears and the rows that
//! do not move.

use ibid_core::ids::EntityId;
use ibid_core::model::ProjectColor;
use ibid_core::ports::Store;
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

/// `key` (Shift F10 or the Menu key) on the focused sidebar row opens its menu; ↓ and Enter choose
/// «Trocar a cor».
fn row_colors(rt: &mut Runtime<State>, key: Key, mods: Mods) {
    press(rt, key, mods);
    assert_eq!(
        focused(rt).as_deref(),
        Some(crate::screens::project_head::ROW_MENU_FIRST)
    );
    press(rt, Key::Down, Mods::NONE);
    assert_eq!(focused(rt).as_deref(), Some("row-menu-color"));
    press(rt, Key::Enter, Mods::NONE);
}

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
        .map(|c| el(&rt, &format!("swatch-{}", c.word())).rect)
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
fn the_row_menu_s_change_color_opens_the_popover_on_the_row_icon() {
    let mut rt = scene("cores-barra", Lang::Pt, SIZE, false);
    let notas = id_of(&rt, "notas");
    for (key, mods) in [(Key::Function(10), SHIFT), (Key::ContextMenu, Mods::NONE)] {
        tab_to(&mut rt, &row_key(notas));
        row_colors(&mut rt, key, mods);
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

/// The coloured notes with a real worker over them, on the chat, its start-up reports in.
fn with_worker(n: &Notes) -> Runtime<State> {
    let backend = TestBackend::new(n.shared(), FixedClock::at("2026-12-18T14:02:00Z"), None);
    crate::testing::started(worker_rt(n.chat(), backend))
}

#[test]
fn enter_saves_at_once_closes_returns_the_focus_and_is_heard() {
    let n = colored();
    let mut rt = with_worker(&n);
    let api = id_of(&rt, "api");
    tab_to(&mut rt, &row_key(api));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    press(&mut rt, Key::Right, Mods::NONE);
    rt.take_announcements();
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors").is_none(), "closes at once");
    assert_eq!(focused(&rt), Some(row_key(api)));
    settle(&mut rt, "the colour saved", |rt| {
        color_of(rt, api) == ProjectColor::Indigo
    });
    assert_eq!(
        block_on(n.store().project_colors())
            .unwrap()
            .get(&api)
            .copied()
            .unwrap_or_default(),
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
    let mut rt = crate::testing::started(worker_rt(n.chat(), backend));
    let api = id_of(&rt, "api");
    rt.take_announcements();
    rt.update(move |s, _| {
        color::open(s, api, ColorFrom::Row);
        color::choose(s, ProjectColor::Plum);
    });
    settle(&mut rt, "the refusal", |rt| rt.state.colors.asks.is_empty());
    assert_eq!(color_of(&rt, api), ProjectColor::Teal);
    assert_eq!(chat_of(&rt).composer.send_error, Some(SendError::Store));
    assert_eq!(
        rt.take_announcements(),
        [(
            "Não feito: o banco de notas não respondeu".to_owned(),
            LiveRegion::Assertive
        )],
        "the screen reader hears it once"
    );
    assert_eq!(
        block_on(n.store().project_colors())
            .unwrap()
            .get(&api)
            .copied()
            .unwrap_or_default(),
        ProjectColor::Teal
    );
}

/// C21: on the settings screen (no writing field) a refused colour is still on screen, and the
/// next colour that is saved takes it away.
#[test]
fn a_refused_colour_is_drawn_on_the_settings_screen_until_the_next_one_is_saved() {
    let n = colored();
    let (slow, release) = SlowSearch::new(n.shared());
    drop(release);
    slow.fail_writes
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let backend = TestBackend::new(slow, FixedClock::at("2026-12-18T14:02:00Z"), None);
    let mut rt = crate::testing::started(worker_rt(n.chat(), backend));
    let api = id_of(&rt, "api");
    rt.update(|s, tx| crate::nav::go(s, tx, crate::nav::Dest::Settings));
    rt.frame(0.016);
    assert!(rt.find("composer").is_none(), "settings have no field");
    rt.update(move |s, _| {
        color::open(s, api, ColorFrom::Row);
        color::choose(s, ProjectColor::Plum);
    });
    settle(&mut rt, "the refusal", |rt| rt.state.colors.asks.is_empty());
    assert_eq!(text_of(&rt, "send-error-tag"), "Não feito");
    assert_eq!(
        text_of(&rt, "send-error-why"),
        "o banco de notas não respondeu"
    );
    // The next colour is saved (its reply arrives).
    rt.update(move |s, tx| {
        s.colors.asks.insert(88, (api, ProjectColor::Plum));
        crate::events::apply(s, tx, Event::Done(88));
    });
    rt.frame(0.016);
    assert!(
        rt.find("send-error-tag").is_none(),
        "saved: the sentence leaves"
    );
}

/// Settings draw only the colour refusal (`Store`): a failed note send stays with its field.
#[test]
fn a_failed_note_send_is_not_drawn_on_the_settings_screen() {
    let mut rt = scene("cores-barra", Lang::Pt, SIZE, false);
    rt.update(|s, tx| crate::nav::go(s, tx, crate::nav::Dest::Settings));
    rt.frame(0.016);
    rt.update(|s, _| s.chat.composer.send_error = Some(crate::state::SendError::Note));
    rt.frame(0.016);
    assert!(
        rt.find("send-error-tag").is_none(),
        "«Não salva» stays off settings"
    );
    rt.update(|s, _| s.chat.composer.send_error = Some(crate::state::SendError::Store));
    rt.frame(0.016);
    assert!(
        rt.find("send-error-tag").is_some(),
        "the colour refusal is drawn"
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

#[test]
fn the_tooltip_has_the_guide_look_and_shows_on_keyboard_focus() {
    for dark in [false, true] {
        let (mut rt, _) = api_page(dark);
        let t = crate::theme::theme(dark);
        // Rune's runtime does not expose the look in force; the look the view sets is checked
        // here, and that it is set is seen below: only that look shows the tooltip on focus.
        let look = crate::view::tip_look(&t);
        assert_eq!(
            (look.fill, look.ink, look.ring, look.radius, look.padding),
            (t.text, t.surface, None, 4.0, [8.0, 4.0]),
            "`.tip`: text-coloured fill, surface ink, radius 4, padding 8×4"
        );
        assert_eq!(look.font, crate::theme::type_::HINT, "12/16");
        assert!(look.on_focus);
        assert!(rt.help_tooltip().is_none());
        tab_to(&mut rt, HEAD_BUTTON);
        assert!(el(&rt, HEAD_BUTTON).focus_visible, "keyboard focus");
        assert_eq!(
            rt.help_tooltip().map(|(s, _)| s.to_owned()).as_deref(),
            Some("Trocar a cor"),
            "keyboard focus shows it at once"
        );
    }
}

/// Sets the kind and colour the sidebar knows for `id`, as a sidebar read would.
fn set_row(rt: &mut Runtime<State>, id: EntityId, from_host: bool, c: ProjectColor) {
    rt.update(move |s, _| {
        let row = s
            .chat
            .shell
            .projects
            .iter_mut()
            .find(|r| r.id == id)
            .unwrap();
        row.from_host = from_host;
        row.color = c;
    });
    rt.frame(0.016);
}

#[test]
fn the_head_icon_follows_the_sidebar_row_not_the_page() {
    let (mut rt, api) = api_page(false);
    let t = crate::theme::theme(false);
    // Unlinked: the sidebar knows before the page is read again.
    set_row(&mut rt, api, false, ProjectColor::Plum);
    assert!(rt.find("page-icon-book").is_none(), "no stale book");
    let icon = el(&rt, "page-icon-folder");
    assert_eq!(icon.text_color, Some(t.project(ProjectColor::Plum)));
    assert_eq!(icon.label.as_deref(), Some("projeto sem repositório"));
    // A GitHub project whose page has no repositories yet (still loading): no folder flash.
    rt.update(|s, _| {
        if let crate::state::Screen::Project(p) = &mut s.screen {
            p.page.as_mut().unwrap().repos.clear();
        }
    });
    set_row(&mut rt, api, true, ProjectColor::Moss);
    assert!(rt.find("page-icon-folder").is_none(), "no folder flash");
    assert_eq!(
        el(&rt, "page-icon-book").text_color,
        Some(t.project(ProjectColor::Moss))
    );
}

#[test]
fn the_head_button_is_32_with_the_20_icon_where_it_was_and_8_from_the_title() {
    for dark in [false, true] {
        let (rt, _) = api_page(dark);
        let t = crate::theme::theme(dark);
        let (button, icon) = (el(&rt, HEAD_BUTTON).rect, el(&rt, "page-icon-book"));
        let (title, name) = (el(&rt, "page-title").rect, el(&rt, "page-name").rect);
        assert_eq!(button[2..], [32.0, 32.0], "a 32 button");
        assert_eq!(icon.rect[2..], [20.0, 20.0], "a 20 icon");
        assert_eq!(
            [icon.rect[0] - button[0], icon.rect[1] - button[1]],
            [6.0, 6.0],
            "centred"
        );
        // The −6 margins keep the icon at the title's edge and 8 from the name.
        assert_eq!(icon.rect[0], title[0], "the icon where it was");
        assert_eq!(
            name[0] - (icon.rect[0] + icon.rect[2]),
            8.0,
            "8 to the name"
        );
        assert_eq!(
            icon.text_color,
            Some(t.project(ProjectColor::Teal)),
            "api's colour"
        );
    }
}

#[test]
fn each_swatch_disc_is_filled_with_its_colour() {
    for dark in [false, true] {
        let rt = scene("cor-projeto", Lang::Pt, SIZE, dark);
        let t = crate::theme::theme(dark);
        for c in ProjectColor::ALL {
            assert_eq!(
                el(&rt, &format!("swatch-{}-disc", c.word())).fill,
                t.project(c),
                "{c:?}"
            );
        }
    }
}

#[test]
fn the_hash_list_draws_each_project_like_the_sidebar() {
    let n = colored();
    let mut rt = chat_rt(n.chat());
    // What the worker reads for the list.
    let source = block_on(ibid_core::usecases::mention_source(n.store(), &[])).unwrap();
    rt.update(move |s, _| s.chat.composer.source = source);
    let (x, y) = rt.find("field").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.016);
    crate::testing::typ(&mut rt, "#");
    let t = crate::theme::theme(false);
    let icon = |rt: &Runtime<State>, name: &str| el(rt, &format!("popup-project-{name}-icon"));
    let api = icon(&rt, "api");
    assert_eq!(api.text_color, Some(t.project(ProjectColor::Teal)));
    assert_eq!(
        api.label.as_deref(),
        Some("projeto com repositório do GitHub")
    );
    let notas = icon(&rt, "notas");
    assert_eq!(notas.text_color, Some(t.project(ProjectColor::Violet)));
    assert_eq!(notas.label.as_deref(), Some("projeto sem repositório"));
}

#[test]
fn the_popover_of_a_project_merged_away_closes_and_the_focus_goes_to_the_field() {
    let mut rt = scene("cores-barra", Lang::Pt, SIZE, false);
    let notas = id_of(&rt, "notas");
    tab_to(&mut rt, &row_key(notas));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    assert!(rt.find("colors").is_some());
    // The sidebar read again without it (merged into another project).
    let (inbox, rows) = (
        chat_of(&rt).shell.inbox_open,
        chat_of(&rt)
            .shell
            .projects
            .iter()
            .filter(|r| r.id != notas)
            .cloned()
            .collect::<Vec<_>>(),
    );
    rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(inbox, rows)));
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.find("colors").is_none());
    assert!(rt.state.colors.open.is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some("field"),
        "the focus is not lost"
    );
}

#[test]
fn narrowing_the_window_closes_a_row_popover_and_the_focus_goes_to_the_field() {
    let mut rt = scene("cores-barra", Lang::Pt, SIZE, false);
    let notas = id_of(&rt, "notas");
    tab_to(&mut rt, &row_key(notas));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    assert!(rt.find("colors").is_some());
    rt.set_viewport((720.0, 800.0), 1.0);
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.find("colors").is_none());
    assert!(rt.state.colors.open.is_none(), "closed, not only hidden");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("field"),
        "the focus is not lost"
    );
}

#[test]
fn closing_the_drawer_closes_a_row_popover_and_the_focus_goes_to_the_field() {
    let mut rt = scene("cor-projeto-estreita", Lang::Pt, (720.0, 800.0), false);
    assert!(rt.find("colors").is_some());
    rt.update(|s, _| s.chat.shell.drawer = false);
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.find("colors").is_none());
    assert!(rt.state.colors.open.is_none(), "closed, not only hidden");
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}

#[test]
fn going_elsewhere_closes_the_popover() {
    let (mut rt, api) = api_page(false);
    rt.update(move |s, _| color::open(s, api, ColorFrom::Head));
    rt.frame(0.016);
    rt.update(|s, tx| crate::nav::go(s, tx, crate::nav::Dest::Chat));
    rt.frame(0.016);
    assert!(rt.state.colors.open.is_none());
    assert!(rt.find("colors").is_none());
}

#[test]
fn up_and_down_stay_in_the_popover_and_do_not_walk_the_page() {
    let (mut rt, _) = api_page(false);
    click(&mut rt, HEAD_BUTTON);
    let selected = |rt: &Runtime<State>| match &rt.state.screen {
        crate::state::Screen::Project(p) => p.selected.clone(),
        _ => unreachable!("the api page"),
    };
    let before = selected(&rt);
    for key in [Key::Down, Key::Up, Key::Down] {
        press(&mut rt, key.clone(), Mods::NONE);
        assert_eq!(selected(&rt), before, "{key:?}: the page does not move");
        assert_eq!(focused(&rt).as_deref(), Some("swatch-teal"));
    }
    assert!(rt.find("colors").is_some());
}

#[test]
fn the_page_key_hint_hides_while_the_popover_is_open() {
    let (mut rt, api) = api_page(false);
    // Focus nowhere: the page's keys act and their hint shows.
    rt.update(|_, tx| tx.blur());
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(
        rt.find("page-hint").is_some(),
        "shown with the popover closed"
    );
    rt.update(move |s, _| color::open(s, api, ColorFrom::Head));
    rt.frame(0.016);
    assert!(rt.find("page-hint").is_none(), "as under the search");
    // Also as the snapshot scene opens it, with no focus moved yet.
    let rt = scene("cor-projeto", Lang::Pt, SIZE, false);
    assert!(rt.find("page-hint").is_none());
}

#[test]
fn a_sidebar_read_from_before_the_save_does_not_bring_the_old_colour_back() {
    let n = colored();
    let mut rt = with_worker(&n);
    let notas = id_of(&rt, "notas");
    // Read before the save (another thread's sidebar read), reported after it.
    let stale = block_on(sidebar(n.store())).unwrap();
    rt.update(move |s, _| {
        color::open(s, notas, ColorFrom::Row);
        color::choose(s, ProjectColor::Plum);
    });
    settle(&mut rt, "the colour saved", |rt| {
        rt.state.colors.asks.is_empty()
    });
    assert_eq!(color_of(&rt, notas), ProjectColor::Plum);
    let (inbox, rows) = stale.clone();
    rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(inbox, rows)));
    rt.frame(0.016);
    assert_eq!(
        color_of(&rt, notas),
        ProjectColor::Plum,
        "the stale read loses"
    );
    // Once a read shows the saved colour, later reads are taken as they come.
    reload(&mut rt, &n);
    assert_eq!(color_of(&rt, notas), ProjectColor::Plum);
    let clock = FixedClock::at("2026-12-18T14:03:00Z");
    block_on(ibid_core::usecases::set_project_color(
        n.store(),
        &clock,
        notas,
        ProjectColor::Moss,
    ))
    .unwrap();
    reload(&mut rt, &n);
    assert_eq!(color_of(&rt, notas), ProjectColor::Moss);
}

#[test]
fn a_held_enter_after_applying_does_not_reopen_the_popover() {
    let enter = || rune::KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    };
    let n = colored();
    let mut rt = with_worker(&n);
    let api = id_of(&rt, "api");
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(api)));
    settle(&mut rt, "the api page", |rt| rt.find(HEAD_BUTTON).is_some());
    tab_to(&mut rt, HEAD_BUTTON);
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors").is_some());
    press(&mut rt, Key::Right, Mods::NONE);
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors").is_none(), "applied and closed");
    assert_eq!(focused(&rt).as_deref(), Some(HEAD_BUTTON));
    // The same Enter, still held: the key repeats on the button.
    rt.repeat_key(enter());
    rt.frame(0.016);
    assert!(rt.find("colors").is_none(), "a repeat does not reopen it");
    // A new press is a new choice to open it.
    rt.key_up(enter());
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors").is_some(), "a new Enter opens it");
}

#[test]
fn a_held_enter_after_applying_from_a_row_stays_on_the_row() {
    let enter = || rune::KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    };
    let n = colored();
    let mut rt = with_worker(&n);
    let notas = id_of(&rt, "notas");
    tab_to(&mut rt, &row_key(notas));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    press(&mut rt, Key::Right, Mods::NONE);
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors").is_none(), "applied and closed");
    assert_eq!(focused(&rt), Some(row_key(notas)));
    rt.repeat_key(enter());
    rt.frame(0.016);
    assert!(
        matches!(rt.state.screen, crate::state::Screen::Chat),
        "a repeat neither opens the project nor the popover"
    );
    assert!(rt.find("colors").is_none());
    // A new Enter on the row does what it always does: opens the project.
    rt.key_up(enter());
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(matches!(rt.state.screen, crate::state::Screen::Project(_)));
}

/// On the settings screen there is no writing field: a row popover dropped because its project went
/// away sends the focus to the settings' section list, and the screen reader hears why.
#[test]
fn a_dropped_popover_on_the_settings_focuses_the_settings_and_says_why() {
    let mut rt = scene("ajustes-modelo", Lang::Pt, SIZE, false);
    let notas = id_of(&rt, "notas");
    tab_to(&mut rt, &row_key(notas));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    assert!(rt.find("colors").is_some());
    rt.take_announcements();
    let (inbox, rows) = (
        chat_of(&rt).shell.inbox_open,
        chat_of(&rt)
            .shell
            .projects
            .iter()
            .filter(|r| r.id != notas)
            .cloned()
            .collect::<Vec<_>>(),
    );
    rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(inbox, rows)));
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(rt.find("colors").is_none());
    assert_eq!(
        focused(&rt).as_deref(),
        Some(rt.state.settings.section.key())
    );
    let heard = rt.take_announcements();
    assert!(
        heard
            .iter()
            .any(|(t, _)| t == "O projeto não está mais na lista; a cor do ícone não foi trocada."),
        "{heard:?}"
    );
}

/// → along the swatches up to «Outra cor…», the last one; it says it opens the picker.
fn to_other(rt: &mut Runtime<State>) {
    for _ in 0..12 {
        if focused(rt).as_deref() == Some("colors-other") {
            assert_eq!(text_of(rt, "colors-name-text"), "Outra cor…");
            assert_eq!(text_of(rt, "colors-name-chosen"), "· abre o seletor");
            return;
        }
        press(rt, Key::Right, Mods::NONE);
    }
    panic!("→ never reaches «Outra cor…»");
}

/// «Outra cor…»: the popover keeps its width, Tab goes area, strip, hex; the arrows move 1 % (10 %
/// with Shift) and say where they are; a bad hex says why and turns «Aplicar» off; ↵ saves the
/// colour exactly, it is heard, and it becomes the tenth swatch.
#[test]
fn another_color_is_made_on_the_area_the_strip_or_the_hex_and_saved_exactly() {
    let n = colored();
    let mut rt = with_worker(&n);
    let api = id_of(&rt, "api");
    tab_to(&mut rt, &row_key(api));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    let narrow = el(&rt, "colors").rect;
    assert_eq!(narrow[2], 376.0);
    to_other(&mut rt);
    press(&mut rt, Key::Enter, Mods::NONE);
    rt.frame(0.016);
    assert_eq!(el(&rt, "colors").rect[2], 376.0, "the same width open");
    assert_eq!(focused(&rt).as_deref(), Some(color::AREA));
    // The blue it starts from: hsl(215, 65 %, 53 %).
    let before = el(&rt, color::AREA).label.clone().unwrap();
    assert_eq!(before, "Saturação 65 %, claridade 53 %");
    press(&mut rt, Key::Right, Mods::NONE);
    press(&mut rt, Key::Up, SHIFT);
    assert_eq!(
        el(&rt, color::AREA).label.as_deref(),
        Some("Saturação 66 %, claridade 63 %")
    );
    press(&mut rt, Key::Tab, Mods::NONE);
    assert_eq!(focused(&rt).as_deref(), Some(color::HUE));
    press(&mut rt, Key::Left, Mods::NONE);
    assert!(
        el(&rt, color::HUE)
            .label
            .as_deref()
            .is_some_and(|l| l.starts_with("Matiz ") && l.ends_with('°')),
        "{:?}",
        el(&rt, color::HUE).label
    );
    press(&mut rt, Key::Tab, Mods::NONE);
    assert_eq!(focused(&rt).as_deref(), Some(color::HEX));
    press(&mut rt, Key::Text("a".into()), crate::testing::CTRL);
    crate::testing::typ(&mut rt, "#12G");
    assert_eq!(
        text_of(&rt, "colors-hex-error"),
        "#12G não é uma cor. Use 0 a 9 e A a F."
    );
    assert!(el(&rt, "colors-apply").disabled);
    press(&mut rt, Key::Text("a".into()), crate::testing::CTRL);
    crate::testing::typ(&mut rt, "#3A7BD5");
    assert_eq!(text_of(&rt, "colors-hex-error"), "", "nothing wrong to say");
    assert!(!el(&rt, "colors-apply").disabled);
    rt.take_announcements();
    press(&mut rt, Key::Enter, Mods::NONE);
    let blue = ProjectColor::Custom(ibid_core::model::Rgb::new(0x3A, 0x7B, 0xD5));
    settle(&mut rt, "the colour saved", |rt| color_of(rt, api) == blue);
    assert_eq!(
        block_on(n.store().project_colors()).unwrap().get(&api),
        Some(&blue),
        "exactly as made"
    );
    assert!(
        rt.take_announcements()
            .contains(&("Cor de api: #3A7BD5".to_owned(), LiveRegion::Polite)),
    );
    tab_to(&mut rt, &row_key(api));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    assert!(rt.find("swatch-custom").is_some(), "the tenth swatch");
}

/// Esc in «Outra cor…» goes back to the swatches; a second Esc closes.
#[test]
fn esc_goes_back_to_the_swatches_then_closes() {
    let n = colored();
    let mut rt = with_worker(&n);
    let api = id_of(&rt, "api");
    tab_to(&mut rt, &row_key(api));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    to_other(&mut rt);
    press(&mut rt, Key::Enter, Mods::NONE);
    assert!(rt.find("colors-custom").is_some());
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("colors-custom").is_none());
    assert!(rt.find("colors").is_some(), "still open");
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("colors").is_none());
    assert_eq!(color_of(&rt, api), ProjectColor::Teal, "nothing changed");
}

/// Esc in the hex field also goes back to the swatches, not out of the popover.
#[test]
fn esc_in_the_hex_field_goes_back_to_the_swatches() {
    let n = colored();
    let mut rt = with_worker(&n);
    let api = id_of(&rt, "api");
    tab_to(&mut rt, &row_key(api));
    row_colors(&mut rt, Key::Function(10), SHIFT);
    to_other(&mut rt);
    press(&mut rt, Key::Enter, Mods::NONE);
    tab_to(&mut rt, color::HEX);
    press(&mut rt, Key::Escape, Mods::NONE);
    assert!(rt.find("colors-custom").is_none());
    assert!(rt.find("colors").is_some(), "still open");
}
