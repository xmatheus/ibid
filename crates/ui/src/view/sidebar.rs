//! The sidebar: brand, Chat, Notas sem projeto and the projects with the open count, each row a
//! destination, and at the top «Buscar ou ir para» (`Ctrl K`). «Novo projeto» closes the project
//! list.

use rune::{El, TextCase, Tx, col, el, icon, row, text};

use super::parts::{
    command_copies, icon_button, link, nav_link, scrim, spinner, strong, with_commands,
};
use crate::health::{HostHealth, retry_helps};
use crate::i18n::T;
use crate::icons;
use crate::nav::{Dest, go};
use crate::screens::color;
use crate::screens::settings::Section;
use crate::state::{Chat, Screen, State};
use crate::theme::{Theme, shadow, size, space, type_};

/// `.nav-item`: a 32 row that leads to `to`; the selected one (the open screen) is just a
/// background, with no bar and no weight change. In the sidebar opened on top, the selected one
/// gets focus on opening.
fn nav_item(
    t: &Theme,
    key: &str,
    ic: Option<NavIcon>,
    label: String,
    count: Option<usize>,
    (to, selected, drawer): (Dest, bool, bool),
    tr: &T,
) -> El {
    let ink = if selected { t.text } else { t.text_muted };
    let mut item = row()
        .key(key)
        .label(label.clone())
        .h(size::ROW)
        .px(space::S8)
        .radius(crate::theme::radius::MD)
        .items_center()
        .gap(space::S8)
        .mb(size::NAV_GAP);
    if selected {
        item = item.fill(t.tint_selected);
    }
    match ic {
        Some(NavIcon::Plain(ic)) => item = item.child(icon(ic, size::ICON).color(ink)),
        // A project's icon keeps its colour, selected or not: only the background marks the row.
        Some(NavIcon::Project(glyph)) => item = item.child(glyph.key(format!("{key}-icon"))),
        None => {}
    }
    item = item.child(
        text(label)
            .key(format!("{key}-label"))
            .font(type_::SMALL)
            .color(ink)
            .grow(1.0)
            .min_w(0.0)
            .truncate(),
    );
    // `.count` empty when there are no open ones, as on the board.
    // No column head: the count says what it counts in its tooltip and to the screen reader.
    if let Some(count) = count {
        let shown = if count > 0 {
            count.to_string()
        } else {
            String::new()
        };
        let n = text(shown)
            .key(format!("{key}-count"))
            .font(type_::KBD)
            .color(t.text_muted)
            .w(size::COUNT)
            .align(rune::Align::End);
        item = item.child(if count > 0 {
            let says = tr.open_in_project(count);
            n.label(says.clone()).help(says)
        } else {
            n
        });
    }
    let item =
        nav_link(t, item, selected).on_press(move |s: &mut State, tx: &mut Tx| go(s, tx, to));
    if drawer && selected {
        item.autofocus()
    } else {
        item
    }
}

/// The icon of a row: one of the window's, in the row's ink, or a project's, in its own colour.
enum NavIcon {
    Plain(&'static rune::Icon),
    Project(El),
}

/// `.nav-group`: 11/16, gray; the left one in uppercase.
fn nav_group(t: &Theme, label: &'static str, upper: bool) -> El {
    let el = text(label).font(type_::GROUP).color(t.text_muted);
    if upper {
        el.text_case(TextCase::Uppercase).font(type_::GROUP_UPPER)
    } else {
        el
    }
}

/// `.btn.sm.plain` with the sidebar icon: the one that opens it, in the top strip, and the one that
/// closes it, beside the name.
pub(crate) fn panel_button(t: &Theme, key: &str, label: &'static str, open: bool) -> El {
    icon_button(t, key, &icons::PANEL, label).on_press(move |s: &mut State| set_drawer(s, open))
}

fn set_drawer(s: &mut State, open: bool) {
    if s.screen.live() {
        s.chat.shell.drawer = open;
        if !open {
            s.chat.shell.in_sidebar = false;
        }
    }
}

/// Hides the sidebar of the wide window (the strip takes its place) or shows it again, and
/// remembers the choice. `to_button`: the focus goes to the button that undoes it, with the ring
/// when `ring` (the keyboard drove); otherwise it stays where it is.
pub(crate) fn set_hidden(s: &mut State, tx: &mut Tx, hidden: bool, ring: bool, to_button: bool) {
    if !s.screen.live() || s.chat.shell.sidebar_hidden == hidden {
        return;
    }
    s.chat.shell.sidebar_hidden = hidden;
    s.chat.shell.drawer = false;
    s.chat.shell.in_sidebar = false;
    if let Some(w) = &s.worker
        && let Ok(seq) = w.send(crate::worker::Job::SaveSidebarHidden(hidden))
    {
        s.chat.shell.layout_asked = Some(seq);
    }
    if to_button {
        tx.focus_when_shown(
            if hidden {
                "sidebar-show"
            } else {
                "sidebar-hide"
            },
            ring,
        );
    }
}

/// `Ctrl B`: in the wide window, hides or shows the sidebar; below 960, opens or closes it on top;
/// before the first layout is known, nothing. The focus moves only when it was in the sidebar that
/// goes (to the strip's button) or on the strip's button that brings it back: what the person is
/// typing in keeps the caret.
pub(crate) fn toggle(s: &mut State, tx: &mut Tx) {
    match s.chat.shell.wide {
        None => {}
        Some(true) => {
            let hidden = !s.chat.shell.sidebar_hidden;
            let from_here = if hidden {
                s.chat.shell.in_sidebar
            } else {
                tx.focused() == Some("sidebar-show")
            };
            set_hidden(s, tx, hidden, true, from_here);
        }
        Some(false) => {
            let open = !s.chat.shell.drawer;
            set_drawer(s, open);
        }
    }
}

/// The `.btn.sm.plain` with the sidebar icon and a tooltip that hides (`hidden` false) or shows
/// the sidebar of the wide window.
fn hide_button(t: &Theme, key: &str, label: String, hidden: bool) -> El {
    icon_button(t, key, &icons::PANEL, &label)
        // The tooltip also teaches the key; the screen reader's name stays the plain sentence.
        .help(format!("{label} · Ctrl B"))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            let ring = tx.focus_visible();
            set_hidden(s, tx, hidden, ring, true);
        })
}

/// `.topbar`: in the narrow window, the 48 strip in place of the sidebar. `by_choice`: the window
/// is wide and the person hid the sidebar, so the button brings it back in place.
pub(crate) fn topbar(t: &Theme, tr: &T, chat: &Chat, by_choice: bool) -> El {
    // The GitHub row stays in the closed bar: a failure marks the button, so the person knows
    // without opening it.
    let failed = matches!(
        chat.shell.host,
        HostHealth::Failed { .. } | HostHealth::NotRead
    );
    let key = if by_choice {
        "sidebar-show"
    } else {
        "drawer-open"
    };
    let mut open = match (by_choice, failed) {
        (true, false) => hide_button(t, key, tr.show_sidebar().into(), false),
        (true, true) => hide_button(t, key, tr.show_sidebar_unread().into(), false),
        (false, false) => panel_button(t, key, tr.open_sidebar(), true),
        (false, true) => panel_button(t, key, tr.open_sidebar_unread(), true),
    };
    if failed {
        // The notice beside the icon: the button widens for both, with 4 between them and at the
        // sides.
        open = open
            .w(size::CONTROL_SM + space::S4 + size::ICON)
            .px(space::S4)
            .gap(space::S4)
            .child(
                icon(&icons::WARN, size::ICON)
                    .color(t.danger_text)
                    .key(format!("{key}-warn")),
            );
    }
    row()
        .key("topbar")
        .h(size::TOPBAR)
        .w_full()
        .items_center()
        .gap(space::S8)
        .px(space::S16)
        .fill(t.fill_1)
        .border_sides(TOPBAR_LINE, t.divider)
        .child(open)
        .child(super::parts::find_control(t, tr, "find-control-top").grow(1.0))
}

/// The top bar's line, `[top, right, bottom, left]`: only at the bottom, separating it from the
/// chat. Rune's `ElementInfo` does not say which side the border is on, so the test checks this
/// constant.
const TOPBAR_LINE: [f32; 4] = [0.0, 0.0, size::STROKE, 0.0];

/// In the narrow window, the sidebar opened on top of the chat (board 10): the scrim and the bar,
/// with focus on Chat. Esc, a click outside, the button beside the name or choosing Chat close it,
/// and Rune returns focus to the button that opened it; widening the window closes it too.
pub(crate) fn drawer(t: &Theme, tr: &T, s: &State, h: f32) -> El {
    // The bar sits in the corner, on top of the scrim layer (outside the flow, it does not center).
    let side = view(t, tr, s, true, h)
        .absolute(0.0, 0.0)
        .role("dialog")
        .label(tr.sidebar())
        .modal_tx(true, |s: &mut State, _: &mut Tx| set_drawer(s, false))
        .on_unmount(|s: &mut State, _: &mut Tx| set_drawer(s, false))
        .shadow(shadow::STRONG_Y, shadow::STRONG_BLUR, t.shadow_strong);
    scrim(t, "drawer-scrim", None, side)
}

/// `h`: the window's height, which is the sidebar's.
pub(crate) fn view(t: &Theme, tr: &T, s: &State, drawer: bool, h: f32) -> El {
    let chat = &s.chat;
    let (on_chat, open_project, on_inbox) = match &s.screen {
        Screen::Chat => (true, None, false),
        Screen::Project(p) if p.inbox() => (false, None, true),
        Screen::Project(p) => (false, p.id, false),
        _ => (false, None, false),
    };
    let on_settings = matches!(s.screen, Screen::Settings(_));
    let logo = el()
        .size(size::BRAND, size::BRAND)
        .child(icon(&icons::BRAND, size::BRAND).color(t.text))
        .child(
            icon(&icons::BRAND_DOT, size::BRAND)
                .color(t.primary)
                .absolute(0.0, 0.0),
        );
    let brand = row()
        .key("brand")
        .items_center()
        .gap(space::S8)
        .px(space::S8)
        .pb(space::S16)
        .child(logo)
        .child(
            text(tr.brand())
                .font(strong(type_::BODY))
                .color(t.text)
                .grow(1.0),
        )
        .child(if drawer {
            panel_button(t, "drawer-close", tr.close_sidebar(), false)
        } else {
            hide_button(t, "sidebar-hide", tr.hide_sidebar().into(), true)
        });
    let head = row()
        .key("projects-head")
        .justify_between()
        .items_baseline()
        .pt(space::S16)
        .px(space::S8)
        .pb(space::S4)
        .child(nav_group(t, tr.projects(), true).key("projects-head-title"));
    let projects = col()
        .key("projects")
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .children(chat.shell.projects.iter().map(|p| {
            let selected = open_project == Some(p.id);
            let id = p.id;
            // Shift F10 or the Menu key (and a right click) open the project's menu.
            nav_item(
                t,
                &color::row_key(id),
                Some(NavIcon::Project(super::color::glyph(
                    s,
                    t,
                    tr,
                    id,
                    size::ICON,
                ))),
                p.name.clone(),
                Some(p.open),
                (Dest::Project(id), selected, drawer),
                tr,
            )
            .expanded(crate::screens::project_head::row_menu(s) == Some(id))
            .on_secondary_press(move |s: &mut State, _, tx: &mut Tx| {
                crate::screens::project_head::open_row_menu(s, tx, id);
            })
        }))
        // «Novo projeto» at the end of the list: opens the dialog on top of the screen.
        .child(nav_item(
            t,
            "nav-new-project",
            Some(NavIcon::Plain(&icons::PLUS)),
            tr.new_project().into(),
            None,
            (Dest::NewProject, false, drawer),
            tr,
        ));
    let nav_chat = nav_item(
        t,
        "nav-chat",
        Some(NavIcon::Plain(&icons::CHAT)),
        tr.chat().into(),
        None,
        (Dest::Chat, on_chat, drawer),
        tr,
    );
    let side = col()
        .key("sidebar")
        .on_focus_within_change(|s: &mut State, inside: bool, _: &mut Tx| {
            s.chat.shell.in_sidebar = inside;
        })
        .w(size::SIDEBAR)
        .h_full()
        .fill(t.fill_1)
        .px(space::S8)
        .py(space::S16);
    // The one opened on top has a shadow in place of the rule (`.sidebar.is-drawer`).
    let side = if drawer {
        side
    } else {
        side.border_sides([0.0, size::STROKE, 0.0, 0.0], t.divider)
    };
    side.child(brand)
        .child(super::parts::find_control(t, tr, "find-control").mb(space::S16))
        .child(nav_chat)
        .child(nav_item(
            t,
            "nav-inbox",
            Some(NavIcon::Plain(&icons::INBOX)),
            tr.inbox().into(),
            Some(chat.shell.inbox_open),
            (Dest::Inbox, on_inbox, drawer),
            tr,
        ))
        .child(head)
        .child(projects)
        .child(deleted_row(t, tr, s, drawer))
        // The GitHub note, then «Configurações» as the last row: it never moves with the note's length.
        .child(status(t, tr, chat, s.copied.as_ref(), h))
        .child(nav_item(
            t,
            "nav-settings",
            Some(NavIcon::Plain(&icons::GEAR)),
            tr.settings().into(),
            None,
            (Dest::Settings, on_settings, drawer),
            tr,
        ))
}

/// «Excluídos», under the projects' block: always there so the place is findable; the count only
/// when something is deleted.
fn deleted_row(t: &Theme, tr: &T, s: &State, drawer: bool) -> El {
    let n = s.chat.shell.deleted;
    let on = matches!(s.screen, Screen::Deleted(_));
    // The count is its own (the rows' one counts open items): empty at 0, saying what it counts.
    let count = text(if n > 0 { n.to_string() } else { String::new() })
        .key("nav-deleted-count")
        .font(type_::KBD)
        .color(t.text_muted)
        .w(size::COUNT)
        .align(rune::Align::End);
    let count = if n > 0 {
        let says = tr.deleted_count(n);
        count.label(says.clone()).help(says)
    } else {
        count
    };
    nav_item(
        t,
        "nav-deleted",
        Some(NavIcon::Plain(&icons::BIN)),
        tr.deleted_place().into(),
        None,
        (Dest::Deleted, on, drawer),
        tr,
    )
    .child(count)
    .mt(space::S8)
}

/// `.sidebar .status`, in the foot, below a rule: the GitHub read. Empty without a linked
/// repository; without `gh` or without an account, a link to settings, where what to do is.
fn status(t: &Theme, tr: &T, chat: &Chat, copied: Option<&crate::clip::Copied>, h: f32) -> El {
    let foot = col().key("sidebar-status");
    let line = || {
        row()
            .min_h(size::STATUS)
            .px(space::S8)
            .gap(space::S8)
            .items_center()
    };
    let words = |s: String| {
        text(s)
            .key("host-status")
            .font(type_::STATUS)
            .color(t.text_muted)
            .grow(1.0)
            .min_w(0.0)
            // «Sem rede · issues e PRs lidos às 14h18» does not fit on one line beside «Tentar».
            .wrap()
    };
    let retry = |helps: bool| {
        if !helps {
            None
        } else if chat.shell.host_asked {
            Some(link(t, "host-retry", tr.host_try().into(), true))
        } else {
            Some(
                link(t, "host-retry", tr.host_try().into(), false).on_press(|s: &mut State| {
                    if let (true, Some(w)) = (s.screen.live(), &s.worker) {
                        crate::events::read_host(&mut s.chat, w);
                    }
                }),
            )
        }
    };
    // The short label always fits; below, the whole sentence of the first one that failed (what
    // happened, with which repository, and what to do), wrapping the line, never cut, and how many
    // more failed: the `#` list has all of them. At most a third of the bar; past that, it scrolls.
    let problem = |label: String, helps: bool, detail: String, more: Option<String>| {
        let mut line = line()
            .child(
                icon(&icons::WARN, size::ICON)
                    .color(t.danger_text)
                    .key("host-icon"),
            )
            .child(words(label));
        if let Some(r) = retry(helps) {
            line = line.child(r);
        }
        let hint = |e: El| e.font(type_::HINT).color(t.text_muted);
        // Up to three whole lines (or a third of the bar, if less); the rest scrolls, with the
        // edge fade saying there is more. Only then does the box enter Tab, and the arrows and
        // Page Down scroll the sentence. "E mais" stays outside it, always in view.
        let line_h = type_::HINT.line_height;
        let cap = line_h * (h / 3.0 / line_h).floor().clamp(1.0, 3.0);
        let scrolls = chat.shell.host_detail_h > cap + 0.5;
        let details = col()
            .key("host-details")
            .role("region")
            .label(tr.host_details())
            .max_h(cap)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .scroll_edge_fade(space::S16)
            .focusable(scrolls)
            .focus_ring(size::FOCUS_RING, size::FOCUS_OFFSET, t.focus)
            .px(space::S8)
            .child(hint(with_commands(&detail).key("host-detail")).on_layout(
                |s: &mut State, r: [f32; 4]| {
                    if s.screen.live() {
                        s.chat.shell.host_detail_h = r[3];
                    }
                },
            ));
        // The commands that run outside ibid (`gh --version`), each in a block to copy.
        let copies = command_copies(t, tr, copied, "host-cmd", &detail);
        col()
            .child(line)
            .child(details)
            .children(more.map(|m| hint(text(m).key("host-more").wrap()).px(space::S8)))
            // The block takes the whole width: the indent stays outside it.
            .children(
                copies
                    .into_iter()
                    .map(|c| col().w_full().px(space::S8).mt(space::S4).child(c)),
            )
    };
    // Without `gh` or without an account: the row leads to settings, with focus on what fixes it.
    let to_settings = |says: &str, to: &'static str| {
        col().child(
            line()
                .child(
                    icon(&icons::WARN, size::ICON)
                        .color(t.warn_text)
                        .key("host-icon"),
                )
                .child(link(t, "host-settings", says.to_owned(), false).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        crate::nav::settings_at(s, tx, Section::GitHub, to)
                    },
                )),
        )
    };
    let shown = match &chat.shell.host {
        HostHealth::NotYet | HostHealth::NoRepos => return foot,
        HostHealth::NoGh => to_settings(tr.host_no_gh_link(), "github-look-again"),
        h if crate::view::settings::github::no_account(h) => {
            to_settings(tr.host_no_account_link(), "gh-login-copy")
        }
        HostHealth::Reading => col().child(
            line()
                .child(spinner(t, "host-spin"))
                .child(words(tr.host_reading().into())),
        ),
        HostHealth::Read { at } => {
            let today = chat.shell.wall.with_timezone(&chat.shell.tz).date_naive();
            let on = tr.date(at.with_timezone(&chat.shell.tz).date_naive(), today);
            col().child(line().child(words(
                tr.host_read((chat.shell.wall - *at).num_minutes().max(0), &on),
            )))
        }
        HostHealth::Failed { failed, of, last } => {
            // None read, all offline: the row says the network and when the last read was.
            let offline = failed.len() >= *of
                && failed
                    .iter()
                    .all(|(_, e)| *e == ibid_core::ports::HostError::Offline);
            let label = match (offline, last) {
                (false, _) => tr.host_label(failed, *of),
                (true, Some(l)) => {
                    let today = chat.shell.wall.with_timezone(&chat.shell.tz).date_naive();
                    tr.no_network_read_at(
                        &tr.read_at(l.with_timezone(&chat.shell.tz).naive_local(), today),
                    )
                }
                (true, None) => tr.no_network_never().into(),
            };
            problem(
                label,
                failed.iter().any(|(_, e)| retry_helps(e)),
                tr.host_sentences_in(&failed[..1.min(failed.len())], &chat.composer.source.linked),
                (failed.len() > 1).then(|| tr.host_more(failed.len() - 1)),
            )
        }
        HostHealth::NotRead => problem(
            tr.host_not_read().into(),
            true,
            tr.host_broke().into(),
            None,
        ),
    };
    // `.sidebar .rule`: the rule above, with 8 on each side.
    foot.child(el().h(size::STROKE).fill(t.divider).my(space::S8))
        .child(shown)
}

#[cfg(test)]
mod tests {
    /// «Configurações» is a gear, the same as the boards' (`shell.js` and `parts.js`), not the sun with
    /// rays of before.
    #[test]
    fn the_settings_icon_is_the_gear_of_the_boards() {
        let body = crate::icons::GEAR.body;
        assert!(!body.contains("M8 1.5v2"), "the sun's rays");
        let d = body
            .split("d=\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .expect("the gear's outline");
        assert!(d.ends_with('z'), "a closed outline, with the teeth");
        for board in [
            include_str!("../../../../design/telas/shell.js"),
            include_str!("../../../../design/telas/parts.js"),
        ] {
            assert!(board.contains(d), "the board has the same gear");
            assert!(!board.contains("M8 1.5v2"), "the board still has the sun");
        }
    }

    #[test]
    fn the_top_bar_line_is_at_the_bottom() {
        let [top, right, bottom, left] = super::TOPBAR_LINE;
        assert_eq!((top, right, left), (0.0, 0.0, 0.0));
        assert!(bottom > 0.0);
    }

    use ibid_core::ports::HostError;

    use crate::health::HostHealth;
    use crate::sample::{Notes, SITE, board_01};
    use crate::state::Screen;
    use crate::testing::{chat_rt, click, el, text_of};

    /// C5c: «Configurações» is the last row of the sidebar, pinned to the bottom edge, whatever the
    /// GitHub note above it says (none, one line, the capped note).
    #[test]
    fn settings_stays_at_the_bottom_with_any_footer() {
        use crate::health::HostHealth;
        let mut bottoms = Vec::new();
        // (Below 960 the sidebar is a drawer, closed here.)
        for size in [crate::app::SIZE, (960.0, 600.0)] {
            for case in 0..3 {
                let mut chat = board_01().chat();
                chat.shell.host = match case {
                    0 => HostHealth::NotYet,
                    1 => HostHealth::Reading,
                    _ => crate::sample::renamed(3).0,
                };
                let rt = crate::testing::rt_sized(crate::testing::chat_state(chat), size, false);
                let r = el(&rt, "nav-settings").rect;
                assert!(
                    el(&rt, "sidebar-status").rect[1] + 0.5 < r[1] || case == 0,
                    "the note sits above «Configurações»"
                );
                bottoms.push((size, r[1] + r[3]));
            }
            let first = bottoms.iter().find(|(s, _)| *s == size).unwrap().1;
            assert!(
                bottoms
                    .iter()
                    .filter(|(s, _)| *s == size)
                    .all(|(_, b)| *b == first)
            );
            assert!(
                first > size.1 - 24.0,
                "{size:?}: pinned to the bottom ({first})"
            );
        }
    }

    /// C19: the search control is a control, not a field's placeholder: muted text, readable.
    #[test]
    fn the_search_control_uses_the_muted_text_not_the_placeholder_color() {
        let rt = chat_rt(board_01().chat());
        let t = crate::theme::theme(false);
        let label = el(&rt, "find-control-label");
        assert_eq!(label.text_color.map(|c| c.hex()), Some(t.text_muted.hex()));
    }

    /// The count column has no head: each count says what it counts in its tooltip and its
    /// accessible label, the inbox's too.
    #[test]
    fn each_open_count_says_what_it_counts() {
        let chat = board_01().chat();
        let rows: Vec<_> = chat.shell.projects.iter().map(|p| (p.id, p.open)).collect();
        let inbox = chat.shell.inbox_open;
        let rt = chat_rt(chat);
        assert!(rt.find("projects-head-title").is_some());
        assert!(rt.find("projects-head-open").is_none(), "no column head");
        let says = |key: &str| {
            let e = el(&rt, key);
            (e.label, e.help)
        };
        let sentence = |n: usize| match n {
            1 => "1 tarefa ou dúvida aberta".to_owned(),
            n => format!("{n} tarefas ou dúvidas abertas"),
        };
        assert!(inbox > 0);
        assert_eq!(
            says("nav-inbox-count"),
            (Some(sentence(inbox)), Some(sentence(inbox)))
        );
        let mut counted = 0;
        for (id, open) in rows {
            let key = format!("project-{}-count", id.0);
            if open > 0 {
                counted += 1;
                assert_eq!(says(&key), (Some(sentence(open)), Some(sentence(open))));
            } else {
                assert_eq!(says(&key), (None, None), "an empty count says nothing");
            }
        }
        assert!(counted > 0, "the board has projects with open items");
    }

    #[test]
    fn the_sidebar_lists_projects_with_their_open_counts_and_the_inbox_count() {
        let notes = board_01();
        let chat = notes.chat();
        let rows: Vec<_> = chat
            .shell
            .projects
            .iter()
            .map(|p| (p.id, p.name.clone(), p.open))
            .collect();
        let inbox = chat.shell.inbox_open;
        let rt = chat_rt(chat);
        assert_eq!(text_of(&rt, "nav-chat"), "Chat");
        assert_eq!(text_of(&rt, "nav-inbox-label"), "Notas sem projeto");
        assert_eq!(text_of(&rt, "nav-inbox-count"), inbox.to_string());
        assert!(inbox > 0);
        let names: Vec<_> = rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(names, ["api", "infra", "notas", SITE]);
        for (id, name, open) in rows {
            let k = format!("project-{}", id.0);
            assert_eq!(text_of(&rt, &format!("{k}-label")), name);
            let count = text_of(&rt, &format!("{k}-count"));
            assert_eq!(
                count,
                if open > 0 {
                    open.to_string()
                } else {
                    String::new()
                }
            );
            let row = el(&rt, &k);
            assert!(row.focusable, "each project is a destination");
            assert_eq!(row.role, "link");
            assert_eq!(
                row.effective_fill, None,
                "no background: it is not the open screen"
            );
        }
        assert!(
            rt.find("sidebar-status").is_some(),
            "the status line's place"
        );
        assert_eq!(text_of(&rt, "nav-settings-label"), "Configurações");
        assert!(
            rt.find("find").is_none(),
            "«find» does not work yet and does not appear"
        );
    }

    #[test]
    fn a_long_project_name_is_cut_and_does_not_widen_the_sidebar() {
        let notes = Notes::new();
        notes.project(SITE);
        notes.project("notas");
        let chat = notes.chat();
        let id = chat
            .shell
            .projects
            .iter()
            .find(|p| p.name == SITE)
            .unwrap()
            .id;
        let rt = chat_rt(chat);
        assert_eq!(rt.presented("sidebar").unwrap().0[2], 240.0);
        let k = format!("project-{}", id.0);
        let row = rt.presented(&k).unwrap().0;
        assert!(row[0] + row[2] <= 240.0 - 8.0 + 0.5, "{row:?}");
        assert!(el(&rt, &format!("{k}-label")).text_cut, "ellipsis");
    }

    #[test]
    fn nothing_but_the_tint_sits_on_the_left_edge_of_the_selected_item() {
        let rt = chat_rt(board_01().chat());
        let chat = el(&rt, "nav-chat");
        let [x, y, _, h] = chat.rect;
        let on_edge: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| e.path != chat.path && !chat.path.starts_with(&format!("{}/", e.path)))
            .filter(|e| {
                let [ex, ey, ew, eh] = e.rect;
                ex < x + 4.0 && ex + ew > x && ey < y + h && ey + eh > y
            })
            .map(|e| (e.path, e.rect))
            .collect();
        assert!(on_edge.is_empty(), "{on_edge:?}");
        assert_eq!(chat.border_color, None);
    }

    fn at(s: &str) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    fn with_host(host: HostHealth) -> rune::Runtime<crate::state::State> {
        let mut chat = board_01().chat();
        chat.shell.host = host;
        chat.shell.wall = at("2026-12-18T17:20:00Z");
        chat_rt(chat)
    }

    #[test]
    fn the_status_line_reads_reading_then_read_minutes_ago_then_failed_with_try() {
        let rt = with_host(HostHealth::Reading);
        assert_eq!(text_of(&rt, "host-status"), "Lendo issues e PRs do GitHub");
        assert!(rt.find("host-spin").is_some());
        assert!(rt.find("host-retry").is_none());

        let rt = with_host(HostHealth::Read {
            at: at("2026-12-18T17:18:00Z"),
        });
        assert_eq!(text_of(&rt, "host-status"), "Issues e PRs lidos há 2 min");
        assert!(rt.find("host-spin").is_none());

        let rt = with_host(crate::sample::failed_read(
            HostError::Offline,
            Some(at("2026-12-18T17:18:00Z")),
        ));
        assert_eq!(
            text_of(&rt, "host-status"),
            "Sem rede · issues e PRs lidos às 14h18"
        );
        assert!(rt.find("host-icon").is_some());
        let retry = el(&rt, "host-retry");
        assert_eq!(text_of(&rt, "host-retry"), "Tentar de novo");
        assert_eq!(retry.role, "link");
        assert!(!retry.disabled);
        // The row and the sentence stay in the sidebar's foot, the sentence below.
        let side = el(&rt, "sidebar").rect;
        let line = el(&rt, "host-status").rect;
        let detail = el(&rt, "host-detail").rect;
        assert!(
            detail[1] >= line[1] + line[3] - 0.5,
            "{detail:?} under {line:?}"
        );
        assert!(
            detail[1] + detail[3] > side[1] + side[3] - 40.0,
            "{detail:?} in the foot of {side:?}"
        );
    }

    /// The sidebar's foot with `host`, in `lang`, in a window of `size`, without messages; in the
    /// narrow one, with the bar opened on top of the chat.
    pub(crate) fn footer(
        host: HostHealth,
        lang: crate::i18n::Lang,
        size: (f32, f32),
    ) -> rune::Runtime<crate::state::State> {
        let mut chat = crate::state::Chat {
            shell: crate::state::Shell {
                host,
                wall: at("2026-12-18T17:20:00Z"),
                drawer: size.0 < crate::theme::size::NARROW,
                ..Default::default()
            },
            ..Default::default()
        };
        chat.composer.source.linked = vec![(crate::sample::REPO.parse().unwrap(), "notas".into())];
        crate::testing::rt_sized(
            crate::state::State {
                lang,
                ..crate::testing::chat_state(chat)
            },
            size,
            false,
        )
    }

    /// One sentence per error, in `lang`.
    fn every_github_failure_is_drawn_whole_with_what_to_do(lang: crate::i18n::Lang) {
        use crate::i18n::T;
        let repo: ibid_core::host::RepoRef = crate::sample::REPO.parse().unwrap();
        // Without an account (`Unavailable`), the row leads to settings: see
        // `without_gh_or_an_account_the_status_line_opens_settings`.
        let errors = [
            HostError::CannotRun,
            HostError::NotFound,
            HostError::Timeout,
            HostError::Offline,
            HostError::RateLimited,
            HostError::Renamed {
                now: "cooperativa-sul/site-institucional-novo".into(),
            },
            HostError::BadResponse,
            HostError::Failed(String::new()),
            HostError::Failed("HTTP 502: Server Error ao ler a migração".into()),
        ];
        // The sidebar is 240 in any window: one width is enough; the height is with
        // `three_renamed_repositories_keep_the_footer_to_a_third_of_the_sidebar`.
        {
            let tr = T(lang);
            for e in &errors {
                let failed = vec![(repo.clone(), e.clone())];
                let rt = footer(
                    HostHealth::Failed {
                        failed: failed.clone(),
                        of: 1,
                        last: None,
                    },
                    lang,
                    crate::app::SIZE,
                );
                let side = el(&rt, "sidebar").rect;
                for (k, want) in [
                    (
                        "host-status",
                        if *e == HostError::Offline {
                            tr.no_network_never().to_owned()
                        } else {
                            tr.host_label(&failed, 1)
                        },
                    ),
                    // The commands without the backticks: in mono, inside the sentence.
                    (
                        "host-detail",
                        tr.host_sentences_in(&failed, &rt.state.chat.composer.source.linked)
                            .replace('`', ""),
                    ),
                ] {
                    let at = el(&rt, k);
                    assert_eq!(text_of(&rt, k), want, "{lang:?} {e:?}");
                    assert!(!at.text_cut, "{k} cut: {want}");
                    assert!(
                        at.rect[0] + at.rect[2] <= side[0] + side[2] + 0.5,
                        "{k} inside the sidebar"
                    );
                }
                assert!(
                    text_of(&rt, "host-detail").contains(&repo.to_string()),
                    "says which repository"
                );
                assert!(rt.find("host-more").is_none());
                let can_retry = !matches!(e, HostError::NotFound | HostError::Renamed { .. });
                assert_eq!(rt.find("host-retry").is_some(), can_retry, "{e:?}");
            }
        }
    }

    // One test per language: they run in parallel.
    #[test]
    fn every_github_failure_is_drawn_whole_with_what_to_do_in_portuguese() {
        every_github_failure_is_drawn_whole_with_what_to_do(crate::i18n::Lang::Pt);
    }

    #[test]
    fn every_github_failure_is_drawn_whole_with_what_to_do_in_english() {
        every_github_failure_is_drawn_whole_with_what_to_do(crate::i18n::Lang::En);
    }

    #[test]
    fn a_renamed_repository_says_what_to_do_without_an_ibid_command() {
        let rt = footer(
            crate::sample::failed_read(
                HostError::Renamed {
                    now: "cooperativa-sul/site-novo".into(),
                },
                None,
            ),
            crate::i18n::Lang::Pt,
            crate::app::SIZE,
        );
        let detail = text_of(&rt, "host-detail");
        assert!(
            detail.ends_with(
                "No projeto «notas», em «Vincular outro», marque cooperativa-sul/site-novo e desmarque cooperativa-sul/site-institucional-da-cooperativa-2027."
            ),
            "{detail}"
        );
        assert!(!detail.contains("ibid "), "{detail}");
    }

    /// `gh`'s own text comes as it came: its backticks do not become a command.
    #[test]
    fn the_text_from_gh_keeps_its_backticks_and_gets_no_command() {
        let said = "não deu para ler `config.yml` da migração";
        let rt = footer(
            crate::sample::failed_read(HostError::Failed(said.into()), None),
            crate::i18n::Lang::Pt,
            crate::app::SIZE,
        );
        let detail = text_of(&rt, "host-detail");
        assert!(detail.contains(said), "{detail}");
        assert!(
            detail.contains("rode gh auth status"),
            "ibid's sentence has the command: {detail}"
        );
    }

    /// A sentence that fits in three lines does not scroll: the box does not enter Tab.
    #[test]
    fn a_short_github_detail_is_no_tab_stop() {
        let rt = footer(HostHealth::NotRead, crate::i18n::Lang::Pt, crate::app::SIZE);
        let details = el(&rt, "host-details");
        assert!(
            details.rect[3] < 3.0 * crate::theme::type_::HINT.line_height - 0.5,
            "the sentence fits: {:?}",
            details.rect
        );
        assert!(!details.focusable, "nothing to scroll, nothing to focus");
    }

    #[test]
    fn three_renamed_repositories_keep_the_footer_to_a_third_of_the_sidebar() {
        let failed: Vec<_> = ["um", "dois", "tres"]
            .iter()
            .map(|n| {
                (
                    format!("cooperativa-sul/site-institucional-{n}")
                        .parse()
                        .unwrap(),
                    HostError::Renamed {
                        now: format!("cooperativa-sul/site-institucional-{n}-novo"),
                    },
                )
            })
            .collect();
        let tr = crate::i18n::T(crate::i18n::Lang::Pt);
        for size in [(900.0, 640.0), crate::theme::size::MIN_WINDOW] {
            let rt = footer(
                HostHealth::Failed {
                    failed: failed.clone(),
                    of: 3,
                    last: None,
                },
                crate::i18n::Lang::Pt,
                size,
            );
            assert!(
                el(&rt, "projects").rect[3] > 0.0,
                "{size:?}: the project list goes away"
            );
            assert_eq!(
                text_of(&rt, "host-detail"),
                tr.host_sentences_in(&failed[..1], &rt.state.chat.composer.source.linked)
                    .replace('`', ""),
                "only the first sentence, whole"
            );
            assert_eq!(text_of(&rt, "host-more"), "e mais 2 repositórios");
            let details = el(&rt, "host-details");
            let shown = details.rect;
            let line = crate::theme::type_::HINT.line_height;
            assert!(
                (shown[3] - 3.0 * line).abs() < 0.5,
                "{size:?}: three whole lines, none cut in half: {shown:?}"
            );
            assert!(
                details.focusable,
                "{size:?}: the keyboard scrolls the sentence"
            );
            assert_eq!(details.role, "region");
            assert_eq!(
                details.label.as_deref(),
                Some("Por que issues e PRs não foram lidos")
            );
            let more = el(&rt, "host-more");
            assert!(
                more.rect[1] >= shown[1] + shown[3] - 0.5,
                "{size:?}: «e mais» outside the scrolling box"
            );
            assert!(
                (more.visible[3] - more.rect[3]).abs() < 0.5 && more.rect[3] > 0.0,
                "{size:?}: «e mais» whole in view: {:?} of {:?}",
                more.visible,
                more.rect
            );
            for e in rt.elements() {
                assert!(
                    e.visible[3] <= 0.0 || e.visible[1] + e.visible[3] <= size.1 + 0.5,
                    "{size:?}: {:?} below the window",
                    e.key
                );
            }
        }
    }

    #[test]
    fn with_one_of_two_repositories_failing_the_line_says_how_many_were_read() {
        let site: ibid_core::host::RepoRef = crate::sample::REPO.parse().unwrap();
        let rt = with_host(HostHealth::Failed {
            failed: vec![(site, HostError::Offline)],
            of: 2,
            last: Some(at("2026-12-18T17:18:00Z")),
        });
        assert_eq!(text_of(&rt, "host-status"), "1 de 2 repositórios lidos");
        assert_eq!(
            text_of(&rt, "host-detail"),
            format!(
                "Não foi possível ler {}: o GitHub não respondeu. Confira a internet e tente de novo.",
                crate::sample::REPO
            )
        );
        assert!(rt.find("host-retry").is_some());
        // One that only changes by linking another and one that may work on the next: "Tentar" is
        // worth it for the second.
        let api: ibid_core::host::RepoRef = "cooperativa-sul/api".parse().unwrap();
        let site: ibid_core::host::RepoRef = crate::sample::REPO.parse().unwrap();
        let rt = with_host(HostHealth::Failed {
            failed: vec![(api, HostError::NotFound), (site, HostError::Offline)],
            of: 3,
            last: None,
        });
        assert_eq!(text_of(&rt, "host-status"), "1 de 3 repositórios lidos");
        assert!(rt.find("host-retry").is_some());
    }

    #[test]
    fn a_reading_the_ibid_could_not_finish_says_so_and_offers_try() {
        let rt = with_host(HostHealth::NotRead);
        assert_eq!(text_of(&rt, "host-status"), "Issues e PRs não lidos");
        assert_eq!(
            text_of(&rt, "host-detail"),
            "Um erro do ibid interrompeu a leitura. Tente de novo."
        );
        assert!(rt.find("host-retry").is_some());
    }

    #[test]
    fn a_reading_older_than_a_day_shows_its_date() {
        let rt = with_host(HostHealth::Read {
            at: at("2026-12-17T13:00:00Z"),
        });
        assert_eq!(text_of(&rt, "host-status"), "Issues e PRs lidos em 17/12");
    }

    #[test]
    fn without_a_linked_repository_the_status_line_is_empty() {
        for h in [HostHealth::NotYet, HostHealth::NoRepos] {
            let rt = with_host(h);
            assert!(rt.find("host-status").is_none());
            assert!(rt.find("host-settings").is_none());
            assert!(rt.find("sidebar-status").is_some());
        }
    }

    /// Without `gh` or without an account, the status row leads to settings, with focus on what
    /// fixes it.
    #[test]
    fn without_gh_or_an_account_the_status_line_opens_settings() {
        let cases = [
            (HostHealth::NoGh, "gh não instalado", "github-look-again"),
            (
                crate::sample::failed_read(HostError::Unavailable, None),
                "gh sem login",
                "gh-login-copy",
            ),
        ];
        for (h, says, lands) in cases {
            let mut rt = with_host(h);
            assert_eq!(text_of(&rt, "host-settings"), says);
            assert!(
                rt.find("host-detail").is_none(),
                "the sentence stays in settings"
            );
            crate::testing::tab_to(&mut rt, "host-settings");
            crate::testing::press(&mut rt, rune::Key::Enter, rune::Mods::default());
            rt.frame(0.016);
            rt.frame(0.016);
            assert!(matches!(rt.state.screen, Screen::Settings(_)));
            let focused = rt
                .elements()
                .into_iter()
                .find(|e| e.focused)
                .and_then(|e| e.key);
            assert_eq!(focused.as_deref(), Some(lands), "{says}");
        }
    }

    #[test]
    fn the_status_line_says_no_network_and_when_it_was_read() {
        let rt = with_host(crate::sample::failed_read(
            HostError::Offline,
            Some(at("2026-12-18T17:18:00Z")),
        ));
        assert_eq!(
            text_of(&rt, "host-status"),
            "Sem rede · issues e PRs lidos às 14h18"
        );
        assert!(rt.find("host-retry").is_some(), "with «Tentar»");
        let rt = with_host(crate::sample::failed_read(HostError::Offline, None));
        assert_eq!(
            text_of(&rt, "host-status"),
            "Sem rede · issues e PRs ainda não lidos"
        );
    }

    /// A command that runs outside ibid (`gh --version`) comes in a block to copy, under the
    /// sentence.
    #[test]
    fn a_command_in_a_github_sentence_comes_with_a_copy_block() {
        let mut rt = with_host(crate::sample::failed_read(HostError::CannotRun, None));
        assert!(text_of(&rt, "host-detail").contains("gh --version"));
        assert_eq!(text_of(&rt, "host-cmd-0-text"), "gh --version");
        let (b, side) = (el(&rt, "host-cmd-0").rect, el(&rt, "sidebar").rect);
        assert!(
            b[0] >= side[0] + 8.0 - 0.5 && b[0] + b[2] <= side[0] + side[2] - 8.0 + 0.5,
            "the block {b:?} inside the sidebar {side:?}, with 8 on each side"
        );
        click(&mut rt, "host-cmd-0-copy");
        assert_eq!(
            crate::testing::copied().last().map(String::as_str),
            Some("gh --version")
        );
        assert_eq!(text_of(&rt, "host-cmd-0-copy"), "Copiado");
    }

    #[test]
    fn try_asks_one_reading_and_is_off_until_it_ends() {
        let (worker, inbox) = crate::worker::Worker::idle();
        let mut chat = board_01().chat();
        chat.shell.host = crate::sample::failed_read(HostError::Timeout, None);
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            // The first frame already read; the next request is 15 minutes from now.
            host_at: Some(1.0e9),
            ..crate::testing::chat_state(chat)
        });
        click(&mut rt, "host-retry");
        click(&mut rt, "host-retry");
        let asked: Vec<_> = inbox
            .try_iter()
            .filter(|(_, j)| *j == crate::worker::Job::ReadHost)
            .collect();
        assert_eq!(asked.len(), 1, "a single request");
        let off = el(&rt, "host-retry");
        assert!(off.disabled, "disabled while reading");
        // The guide's `.link.is-disabled`.
        assert_eq!(
            off.text_color.map(|c| c.hex()),
            Some(crate::theme::theme(false).text_disabled.hex())
        );
        rt.update(|s, tx| {
            crate::events::apply(s, tx, crate::worker::Event::Host(HostHealth::Reading))
        });
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "host-status"), "Lendo issues e PRs do GitHub");
        rt.update(|s, tx| {
            crate::events::apply(
                s,
                tx,
                crate::worker::Event::Host(HostHealth::Read {
                    at: at("2026-12-18T17:20:00Z"),
                }),
            )
        });
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "host-status"), "Issues e PRs lidos agora");
    }

    #[test]
    fn after_a_failed_reading_try_works_again() {
        let (worker, inbox) = crate::worker::Worker::idle();
        let mut chat = board_01().chat();
        chat.shell.host = crate::sample::failed_read(HostError::Timeout, None);
        let mut rt = crate::testing::rt(crate::state::State {
            worker: Some(worker),
            host_at: Some(1.0e9),
            ..crate::testing::chat_state(chat)
        });
        let reads =
            |inbox: &std::sync::mpsc::Receiver<(crate::worker::Seq, crate::worker::Job)>| {
                inbox
                    .try_iter()
                    .filter(|(_, j)| *j == crate::worker::Job::ReadHost)
                    .count()
            };
        click(&mut rt, "host-retry");
        assert_eq!(reads(&inbox), 1);
        rt.update(|s, tx| {
            crate::events::apply(
                s,
                tx,
                crate::worker::Event::Host(crate::sample::failed_read(HostError::Timeout, None)),
            )
        });
        rt.frame(0.016);
        assert!(!el(&rt, "host-retry").disabled, "the read finished");
        click(&mut rt, "host-retry");
        assert_eq!(reads(&inbox), 1, "asked again");
    }
}
