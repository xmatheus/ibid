//! The window: chooses the screen; the chat and the pages stay inside the frame of `shell`.

pub(crate) mod actions;
pub(crate) mod ask;
pub(crate) mod attach;
pub(crate) mod banner;
pub(crate) mod button;
pub(crate) mod color;
pub(crate) mod complete;
pub(crate) mod composer;
pub(crate) mod deleted;
pub(crate) mod dialog;
pub mod empty;
pub mod fatal;
pub(crate) mod first_run;
pub(crate) mod history;
pub(crate) mod item;
pub(crate) mod message;
pub(crate) mod model_menu;
pub(crate) mod new_project;
pub(crate) mod palette;
pub(crate) mod parts;
pub(crate) mod picker;
pub(crate) mod popup;
pub(crate) mod project;
pub(crate) mod result;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod sidebar;
pub mod stream;
#[cfg(test)]
mod tests_history;
#[cfg(test)]
mod tests_sidebar_hide;
#[cfg(test)]
mod tests_width;
pub(crate) mod todo;
pub(crate) mod viewer;
pub(crate) mod width;

use rune::{Cursor, Cx, El, HelpLook, col, memo};

use crate::i18n::T;
use crate::state::{Screen, State};
use crate::theme::{size, space, theme};

/// `.tip`: every `.help(..)` tooltip in the app, also shown at once on keyboard focus.
pub(crate) fn tip_look(t: &crate::theme::Theme) -> HelpLook {
    HelpLook::system(false)
        .fill(t.text)
        .ink(t.surface)
        .ring(0.0, t.text)
        .radius(crate::theme::radius::SM)
        .padding(space::S8, space::S4)
        .font(crate::theme::type_::HINT)
        .on_focus(true)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = theme(s.chat.shell.theme.dark(cx.system_dark()));
    cx.help_look(tip_look(&t));
    // Owner's call: the pointing hand over everything that can be pressed.
    cx.press_cursor(Cursor::Pointer);
    let tr = T(s.lang);
    // Below 960, the top strip in place of the sidebar, which opens on top, and the narrow content.
    // The open bar is only drawn here; on leaving (closing or widening) its `on_unmount` zeroes
    // `chat.drawer`, which is what `undo_key_acts` reads: both say the same thing. A wide window
    // with the sidebar hidden has the strip too, but keeps the wide content.
    let narrow = s.narrow(cx.window_width());
    let sidebar_out = s.sidebar_out(cx.window_width());
    let screen = match &s.screen {
        Screen::Fatal(e) => fatal::view(s, e, &t, &tr),
        Screen::Chat => {
            let main = col()
                .grow(1.0)
                .min_h(0.0)
                .child(chat(s, &t, &tr, cx))
                .children(history::view(s, &t, &tr, narrow, cx.layout("stream")));
            shell::frame(s, &t, &tr, cx, main)
        }
        Screen::Project(p) => {
            let main = project::view(s, p, &t, &tr);
            shell::frame(s, &t, &tr, cx, main)
        }
        Screen::Settings(p) => {
            let main = settings::view(s, p, &t, &tr, narrow);
            shell::frame(s, &t, &tr, cx, main)
        }
        Screen::Deleted(p) => {
            let main = deleted::view(s, p, &t, &tr);
            shell::frame(s, &t, &tr, cx, main)
        }
        Screen::Todo(p) => {
            let main = todo::view(s, p, &t, &tr);
            shell::frame(s, &t, &tr, cx, main)
        }
    };
    let mut root = col()
        .w_full()
        .h_full()
        .fill(t.surface)
        // What `Ctrl B` does depends on the width (`sidebar::toggle`).
        .on_layout(|s: &mut State, r: [f32; 4]| s.chat.shell.wide = Some(r[2] >= size::NARROW))
        .child(screen);
    if s.screen.live() {
        let chat = &s.chat;
        if chat.shell.drawer && narrow {
            root = root.child(sidebar::drawer(&t, &tr, s));
        }
        if let Some(d) = &chat.stream.purge {
            root = root.child(dialog::layers(chat, d, &t, &tr));
        }
        if let Screen::Project(p) = &s.screen
            && let Some(d) = &p.head.deleting
        {
            root = root.child(project::head::dialog(p, d, &t, &tr));
        }
        if let Screen::Project(p) = &s.screen {
            root = root.children(project::head::menus(s, p, &t, &tr));
        }
        if let Some(from) = s.settings.model_menu {
            root = root.child(model_menu::menu(s, from, &t, &tr));
        }
        // From a sidebar row: only while the sidebar is in view.
        let row_hidden = sidebar_out && !chat.shell.drawer;
        if !row_hidden {
            root = root.children(project::head::row_menu(s, &t, &tr));
        }
        if let Some(p) = s
            .colors
            .open
            .as_ref()
            .filter(|p| !(row_hidden && p.from == crate::screens::color::ColorFrom::Row))
        {
            root = root.children(color::popover(s, p, &t, &tr, cx.window_size().1));
        }
        if let Some(p) = s.panel.as_ref().filter(|p| narrow && !p.as_page) {
            root = root.child(item::view(s, p, &t, &tr, true));
        }
        if let Some(p) = &s.palette {
            root = root.child(palette::view(s, p, &t, &tr, narrow));
        }
        if let Some(p) = &s.picker {
            root = root.child(picker::view(s, p, &t, &tr));
        }
        if let Some(n) = &s.new_project {
            root = root.child(new_project::view(s, n, &t, &tr));
        }
        // Last: above everything else.
        if let Some(v) = &s.viewer {
            root = root.child(viewer::view(
                v,
                &s.chat.stream.thumbs,
                cx.window_size(),
                &t,
                &tr,
            ));
        }
    }
    root
}

/// The chat flow, only mounted again when what it shows changes, not on every key: the key
/// has everything it reads outside the cards; the cards change with `stream_rev`.
fn chat(s: &State, t: &crate::theme::Theme, tr: &T, cx: &mut Cx<State>) -> El {
    let chat = &s.chat;
    memo(
        "stream-pane",
        (
            chat.stream.stream_rev,
            s.lang,
            chat.shell.theme.dark(cx.system_dark()),
            chat.shell.provider.clone(),
            s.settings.first_run.clone(),
            s.settings.first_run_looking,
            chat.shell.now,
            chat.shell.tz,
            // The "Ctrl Z" of the Desfazer button disappears while the person writes.
            actions::undo_key_acts(chat),
            // The 8 s «Desfazer» after moving an item.
            s.moved.as_ref().map(|m| m.now),
            // With the column's width, which changes live while an edge is dragged (a tuple
            // hashes up to 12 fields).
            (
                s.picker.is_some(),
                crate::screens::width::content(&chat.shell).to_bits(),
            ),
            // Text answers stay in the flow: each key and their cursor redraw it.
            chat.stream
                .drafts
                .iter()
                .map(|(id, a)| {
                    (
                        *id,
                        a.field.text.clone(),
                        a.field.anchor,
                        a.field.focus,
                        a.field.focused,
                    )
                })
                .collect::<Vec<_>>(),
        ),
        || {
            // The first run: the card at the top. With notes, it stays outside what
            // scrolls and the chat scrolls below it; without notes, it scrolls along
            // with the empty chat's guidance, so as not to cover anything in a short
            // window.
            let card = s.settings.first_run.as_ref().map(|f| {
                col()
                    .w_full()
                    .max_w(crate::screens::width::content(&chat.shell))
                    .pt(space::S24)
                    .pb(space::S16)
                    .child(first_run::card(f, s.settings.first_run_looking, t, tr))
            });
            if !chat.stream.cards.is_empty() {
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .children(card.map(|c| col().w_full().px(space::S24).items_center().child(c)))
                    .child(stream::view(
                        chat,
                        crate::screens::picker::OnCards {
                            moved: s.moved.as_ref(),
                            open: s.picker.is_some(),
                        },
                        t,
                        tr,
                    ))
            } else if chat.shell.loaded {
                empty::stream(t, tr, card)
            } else {
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .items_center()
                    .px(space::S24)
                    .children(card)
                    .child(empty::not_loaded(chat, t, tr))
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods};

    use crate::compose::OpenError;
    use crate::state::Screen;
    use crate::testing::{chat_state, el, rt, state};

    use crate::testing::drawn_ring;

    #[test]
    fn a_button_draws_the_focus_ring_after_tab_and_not_after_a_pointer_press() {
        let mut keyboard = rt(state(Screen::Fatal(OpenError::Newer)));
        assert!(!drawn_ring(&keyboard, "fatal-retry"), "no ring before Tab");
        keyboard.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        keyboard.frame(0.016);
        let retry = el(&keyboard, "fatal-retry");
        assert!(retry.focused && retry.focus_visible, "focus after Tab");
        assert!(drawn_ring(&keyboard, "fatal-retry"), "ring drawn after Tab");

        let mut pointer = rt(state(Screen::Fatal(OpenError::Newer)));
        let (x, y) = pointer.find("fatal-copy").unwrap();
        pointer.pointer_down(x, y);
        pointer.pointer_up(x, y);
        pointer.frame(0.016);
        assert!(el(&pointer, "fatal-copy").focused, "the click focuses");
        assert!(
            !drawn_ring(&pointer, "fatal-copy"),
            "no ring after the click"
        );
    }

    #[test]
    fn a_button_shows_the_pointing_hand_under_the_mouse() {
        let mut rt = rt(state(Screen::Fatal(OpenError::Newer)));
        let (x, y) = rt.find("fatal-copy").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        assert_eq!(rt.cursor(), rune::Cursor::Pointer, "over a button");
    }

    #[test]
    fn the_selected_sidebar_item_differs_only_by_its_fill() {
        let rt = rt(chat_state(Default::default()));
        let all = rt.elements();
        let parts = |key: &str| {
            let item = el(&rt, key);
            // The open count is the only extra piece, and only on the rows that count.
            let inside: Vec<_> = all
                .iter()
                .filter(|e| e.path.starts_with(&format!("{}/", item.path)))
                .filter(|e| !e.key.as_deref().is_some_and(|k| k.ends_with("-count")))
                .cloned()
                .collect();
            (item, inside)
        };
        let ((chat, chat_in), (inbox, inbox_in)) = (parts("nav-chat"), parts("nav-inbox"));
        assert_ne!(
            chat.fill.hex(),
            inbox.fill.hex(),
            "the selected one has a background"
        );
        assert_eq!(
            chat_in.len(),
            inbox_in.len(),
            "no extra piece, nor a bar beside"
        );
        assert_eq!(chat.border_color, None);
        assert_eq!(inbox.border_color, None);
        assert_eq!(chat.rect[0], inbox.rect[0]);
        assert_eq!(chat.rect[2], inbox.rect[2]);
        let weight = |v: &[rune::ElementInfo]| {
            v.iter()
                .find_map(|e| e.text_style.as_ref().map(|s| s.weight))
                .unwrap()
        };
        assert_eq!(
            weight(&chat_in),
            weight(&inbox_in),
            "the weight does not change"
        );
        for e in chat_in.iter().chain(&inbox_in) {
            assert_eq!(e.border_color, None, "no border on any piece");
        }
    }

    /// The narrow window: the top strip and the sidebar on top of the chat (boards 05 and 10).
    mod narrow {
        use rune::{Key, KeyEvent, Mods};

        use crate::sample::board_01;
        use crate::state::{Chat, State};
        use crate::testing::{CTRL, chat_of, chat_state, click, el, press, rt_sized};

        fn at(chat: Chat, size: (f32, f32)) -> rune::Runtime<State> {
            rt_sized(chat_state(chat), size, false)
        }

        fn focused(rt: &rune::Runtime<State>) -> Option<String> {
            rt.elements()
                .into_iter()
                .find(|e| e.focused)
                .and_then(|e| e.key)
        }

        /// The piece `key` is inside the sidebar.
        fn in_sidebar(rt: &rune::Runtime<State>, key: &str) -> bool {
            let side = el(rt, "sidebar").path;
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{side}/")))
        }

        #[test]
        fn below_960_the_sidebar_gives_way_to_a_48_px_top_bar_with_a_button_that_opens_it() {
            let rt = at(board_01().chat(), (959.0, 700.0));
            assert!(rt.find("sidebar").is_none(), "no sidebar");
            let bar = el(&rt, "topbar").rect;
            assert_eq!(bar, [0.0, 0.0, 959.0, 48.0]);
            let open = el(&rt, "drawer-open");
            assert_eq!(open.role, "button");
            assert_eq!(open.label.as_deref(), Some("Abrir a barra lateral"));
            assert!(open.focusable);
            // The flow and the field take up the whole window below the strip.
            assert!(el(&rt, "composer").rect[1] > 48.0);

            let rt = at(board_01().chat(), (960.0, 700.0));
            assert_eq!(el(&rt, "sidebar").rect[2], 240.0);
            assert!(rt.find("topbar").is_none());
        }

        #[test]
        fn the_open_sidebar_lies_over_the_stream_with_focus_inside_and_escape_gives_focus_back() {
            let mut rt = at(board_01().chat(), (720.0, 480.0));
            click(&mut rt, "drawer-open");
            let side = el(&rt, "sidebar").rect;
            assert_eq!(side, [0.0, 0.0, 240.0, 480.0], "on top, the full height");
            assert_eq!(el(&rt, "drawer-scrim").rect, [0.0, 0.0, 720.0, 480.0]);
            assert!(
                el(&rt, "composer").inert,
                "the chat behind receives nothing"
            );
            assert_eq!(focused(&rt).as_deref(), Some("nav-chat"), "focus enters it");
            // Tab wraps around inside it.
            for _ in 0..8 {
                press(&mut rt, Key::Tab, Mods::default());
                let k = focused(&rt).expect("something in focus");
                assert!(in_sidebar(&rt, &k), "«{k}» outside the sidebar");
            }
            press(&mut rt, Key::Escape, Mods::default());
            assert!(rt.find("sidebar").is_none(), "Esc closes");
            assert!(rt.find("drawer-scrim").is_none());
            assert_eq!(
                focused(&rt).as_deref(),
                Some("drawer-open"),
                "focus goes back to the button"
            );
            assert!(
                el(&rt, "drawer-open").focus_visible,
                "by keyboard, with the ring"
            );
        }

        #[test]
        fn a_click_outside_the_close_button_or_choosing_chat_closes_it() {
            let mut rt = at(board_01().chat(), (720.0, 480.0));
            click(&mut rt, "drawer-open");
            rt.pointer_down(600.0, 240.0);
            rt.pointer_up(600.0, 240.0);
            rt.frame(0.016);
            assert!(rt.find("sidebar").is_none(), "a click outside closes");
            assert!(!chat_of(&rt).shell.drawer);

            click(&mut rt, "drawer-open");
            assert_eq!(
                el(&rt, "drawer-close").label.as_deref(),
                Some("Fechar a barra lateral")
            );
            click(&mut rt, "drawer-close");
            assert!(
                rt.find("sidebar").is_none(),
                "the button beside the name closes"
            );

            click(&mut rt, "drawer-open");
            press(&mut rt, Key::Enter, Mods::default());
            assert!(rt.find("sidebar").is_none(), "choosing Chat closes");
            // Focus goes to the chosen screen (the compose field), not back to the
            // button.
            assert_eq!(focused(&rt).as_deref(), Some("field"));
        }

        /// The `#` list open and the bar open on top: the list closes, and when the bar
        /// closes the focus returns to the button that opened it.
        #[test]
        fn opening_the_sidebar_closes_the_hash_list_and_closing_it_gives_focus_to_the_opener() {
            let mut chat = board_01().chat();
            chat.composer.source = crate::sample::mentions();
            let mut rt = at(chat, (720.0, 480.0));
            click(&mut rt, "field");
            crate::testing::typ(&mut rt, "rever a migração #");
            assert!(rt.find("popup").is_some(), "the list opened");
            click(&mut rt, "drawer-open");
            assert!(rt.find("popup").is_none(), "the list closed");
            press(&mut rt, Key::Escape, Mods::default());
            assert!(rt.find("drawer-scrim").is_none());
            assert_eq!(focused(&rt).as_deref(), Some("drawer-open"));
            assert!(rt.find("popup").is_none(), "nor comes back on its own");
        }

        /// Narrow and closed, the bar does not show the GitHub row: its button carries the
        /// notice.
        #[test]
        fn a_github_failure_marks_the_button_of_the_closed_sidebar() {
            let rt = at(board_01().chat(), (720.0, 480.0));
            assert!(
                rt.find("drawer-open-warn").is_none(),
                "no failure, no notice"
            );
            let mut chat = board_01().chat();
            chat.shell.host =
                crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
            let rt = at(chat, (720.0, 480.0));
            assert!(
                el(&rt, "drawer-open-warn").rect[2] > 0.0,
                "the warning icon"
            );
            assert_eq!(
                el(&rt, "drawer-open").label.as_deref(),
                Some("Abrir a barra lateral: issues e PRs não lidos")
            );
        }

        #[test]
        fn widening_past_960_with_the_sidebar_open_closes_it() {
            let mut rt = at(board_01().chat(), (720.0, 480.0));
            click(&mut rt, "drawer-open");
            rt.set_viewport((1280.0, 800.0), 1.0);
            rt.frame(0.016);
            assert!(rt.find("drawer-scrim").is_none());
            assert!(!chat_of(&rt).shell.drawer, "closed");
            assert!(!el(&rt, "composer").inert);
            rt.set_viewport((720.0, 480.0), 1.0);
            rt.frame(0.016);
            assert!(rt.find("sidebar").is_none(), "narrow again, stays closed");
        }

        #[test]
        fn the_github_line_and_try_stay_reachable_in_the_open_sidebar() {
            let mut chat = board_01().chat();
            chat.shell.host =
                crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
            let mut rt = at(chat, (720.0, 480.0));
            click(&mut rt, "drawer-open");
            crate::testing::tab_to(&mut rt, "host-retry");
            let side = el(&rt, "sidebar").rect;
            for k in ["host-status", "host-retry", "host-details"] {
                let r = el(&rt, k).rect;
                assert!(
                    r[1] + r[3] <= side[3] + 0.5 && r[0] + r[2] <= side[2] + 0.5,
                    "{k} {r:?}"
                );
            }
        }

        #[test]
        fn ctrl_z_leaves_the_cards_alone_while_the_sidebar_is_open() {
            let (notes, _old, new) = crate::sample::replaced(false);
            let (mut rt, _model) = crate::testing::with_model(&notes);
            rt.set_viewport((720.0, 480.0), 1.0);
            rt.frame(0.016);
            click(&mut rt, "drawer-open");
            rt.key(KeyEvent {
                key: Key::Command('z'),
                mods: CTRL,
            });
            rt.frame(0.016);
            std::thread::sleep(std::time::Duration::from_millis(100));
            rt.frame(0.016);
            assert!(chat_of(&rt).stream.acting.is_empty(), "no undo request");
            let card = chat_of(&rt)
                .stream
                .cards
                .iter()
                .find(|c| c.message.id == new)
                .unwrap();
            assert!(!card.undone);
        }
    }

    /// With notes in the chat, the first-run card stays at the top, outside what scrolls:
    /// scrolling the chat to the oldest or the newest note does not move it from its place or
    /// from view.
    #[test]
    fn the_first_run_card_stays_above_a_chat_with_notes() {
        let notes = crate::sample::Notes::new();
        let ids: Vec<_> = (0..30)
            .map(|i| {
                let reply = crate::sample::reply(&[], &[], None);
                notes.note(
                    &format!("nota {i}: a migração não é só trocar o banco"),
                    Some(Ok(reply)),
                )
            })
            .collect();
        let mut s = chat_state(notes.chat());
        s.settings.first_run = Some(crate::state::FirstRun::NoneInstalled);
        let mut rt = crate::testing::rt_sized(s, crate::app::SIZE, false);
        let whole = |rt: &rune::Runtime<crate::state::State>| {
            let card = el(rt, "first-run");
            assert!(card.rect[3] > 0.0);
            assert!(
                (card.visible[3] - card.rect[3]).abs() < 0.5,
                "the whole card in view: {:?} of {:?}",
                card.visible,
                card.rect
            );
            card.rect
        };
        let at = whole(&rt);
        for id in [ids[0], ids[29]] {
            let key = format!("msg-{}", id.0);
            rt.update(move |_, tx| tx.scroll_into_view(key));
            for _ in 0..4 {
                rt.frame(0.5);
            }
            assert_eq!(whole(&rt), at, "in the same place");
        }
    }
}
