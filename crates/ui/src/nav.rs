//! Where the window goes: the only code that changes `State::screen` after opening, and the
//! `Esc` of the whole window.

use ibid_core::ids::{EntityId, MessageId};
use rune::{Key, KeyEvent, Tx};

use crate::screens::project::{self, ProjectScreen};
use crate::state::{Screen, State};

/// A sidebar destination (or of a link that leads to a screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest {
    Chat,
    /// The chat, with the focus on this message.
    ChatAt(MessageId),
    /// The "Notas sem projeto" page.
    Inbox,
    Project(EntityId),
    /// The settings.
    Settings,
    /// «Excluídos».
    Deleted,
    /// «Pendências».
    Todo,
    /// «Novo projeto», opened on top of the current screen (the screen does not change).
    NewProject,
}

/// Goes to `to`: closes the sidebar opened on top, the menu, the dialog and the `#` list,
/// asks the worker for the page and puts the focus on the composer field (which is on every
/// screen), not back on the sidebar button. From the database error screen, nothing.
pub fn go(s: &mut State, tx: &mut Tx, to: Dest) {
    if !s.screen.live() {
        return;
    }
    s.picker = None;
    s.panel = None;
    crate::screens::color::close(s);
    crate::screens::project_head::close_row_menu(s);
    // The menu of the button next to «Enviar» does not stay open without the button (the
    // settings do not have it).
    s.settings
        .model_menu
        .take_if(|m| *m == crate::screens::settings::MenuFrom::Field);
    // The earlier «Ver no chat» stops searching: the person went somewhere else.
    s.chat.stream.seeking = None;
    let c = &mut s.chat;
    c.shell.drawer = false;
    c.stream.menu = None;
    c.stream.purge = None;
    c.composer.popup = None;
    if to == Dest::NewProject {
        crate::screens::new_project::open(s, tx, crate::screens::new_project::Purpose::Create);
        return;
    }
    // The page that is already open stays as it is (what was read, the note written in it): it only
    // asks again.
    let same = match (&s.screen, to) {
        (Screen::Project(p), Dest::Project(id)) => p.id == Some(id),
        (Screen::Project(p), Dest::Inbox) => p.id.is_none(),
        (Screen::Settings(_), Dest::Settings) => true,
        (Screen::Deleted(_), Dest::Deleted) => true,
        (Screen::Todo(_), Dest::Todo) => true,
        _ => false,
    };
    if same {
        project::refresh(s);
        if to == Dest::Deleted {
            crate::screens::deleted::ask(s);
        }
        if to == Dest::Todo {
            crate::screens::todo::ask(s);
        }
        if to == Dest::Settings {
            crate::screens::settings::refresh(s);
        }
        focus_home(s, tx);
        return;
    }
    s.completing.refused = None;
    s.screen = match to {
        Dest::Chat | Dest::ChatAt(_) => Screen::Chat,
        // A page opens with the groups the person keeps closed on every project.
        Dest::Inbox => Screen::Project(Box::new(ProjectScreen {
            collapsed: c.shell.collapsed.clone(),
            order: c.shell.page_order,
            ..ProjectScreen::new(None, String::new())
        })),
        Dest::Project(id) => {
            let name = c
                .shell
                .projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            Screen::Project(Box::new(ProjectScreen {
                collapsed: c.shell.collapsed.clone(),
                order: c.shell.page_order,
                ..ProjectScreen::new(Some(id), name)
            }))
        }
        Dest::Settings => Screen::Settings(Box::default()),
        Dest::Deleted => Screen::Deleted(Box::default()),
        Dest::Todo => Screen::Todo(Box::default()),
        Dest::NewProject => return,
    };
    project::refresh(s);
    if to == Dest::Settings {
        crate::screens::settings::open(s);
    }
    if to == Dest::Deleted {
        crate::screens::deleted::ask(s);
    }
    if to == Dest::Todo {
        crate::screens::todo::ask(s);
    }
    match to {
        Dest::ChatAt(id) => seek(s, tx, id),
        _ => focus_home(s, tx),
    }
}

/// Where the focus goes back to (opening a screen, Esc): the composer field; in the settings,
/// which have no field, the first control of the page; in «Pendências», nowhere, and there ↑ ↓ walk
/// its rows.
pub(crate) fn focus_home(s: &State, tx: &mut Tx) {
    if matches!(s.screen, Screen::Settings(_)) {
        tx.focus(s.settings.section.key(), false);
    } else if matches!(s.screen, Screen::Todo(_)) {
        tx.blur();
    } else {
        tx.focus("field", false);
    }
}

/// The focus back to `key`, whoever had it before an overlay opened; `focus_home` when there is
/// none or it is no longer on screen (a key of the item panel, which closed meanwhile).
pub(crate) fn focus_back(s: &State, tx: &mut Tx, key: Option<&str>) {
    match key {
        Some(k) if !(k.starts_with("item-") && s.panel.is_none()) => tx.focus(k, false),
        _ => focus_home(s, tx),
    }
}

/// The focus on message `id`, in view. Older than the loaded ones: the earlier ones are asked
/// for, page by page (`seek_more`), until it arrives.
fn seek(s: &mut State, tx: &mut Tx, id: MessageId) {
    let key = format!("msg-{}", id.0);
    tx.focus_when_shown(key.clone(), true);
    tx.scroll_into_view(key);
    let stream = &mut s.chat.stream;
    if stream.cards.iter().any(|c| c.message.id == id) || !stream.more_above {
        stream.seeking = None;
        return;
    }
    stream.seeking = Some(id);
    // On a page in the past the note may be newer: from the newest page it is always above.
    if stream.more_below {
        crate::screens::history::to_latest(s);
        return;
    }
    let stream = &mut s.chat.stream;
    let first = stream.cards.first().map(|c| c.message.id);
    if let (false, Some(first), Some(w)) = (stream.loading_older, first, &s.worker)
        && w.send(crate::worker::Job::LoadOlder(first)).is_ok()
    {
        stream.loading_older = true;
    }
}

/// The earlier messages arrived: if «Ver no chat» is looking for one of them, it asks for more or
/// shows it.
pub fn seek_more(s: &mut State, tx: &mut Tx) {
    if let Some(id) = s.chat.stream.seeking {
        seek(s, tx, id);
    }
}

/// Goes to the settings on `section`, with the focus on `key`: the control that resolves what the
/// banner said.
pub fn settings_at(
    s: &mut State,
    tx: &mut Tx,
    section: crate::screens::settings::Section,
    key: &str,
) {
    crate::screens::settings::choose_section(s, section);
    go(s, tx, Dest::Settings);
    tx.focus_when_shown(key, true);
}

/// `Esc` of the whole window, after the shortcuts that already exist: the search closes first;
/// what is open on top (the "more" menu, the dialog, the sidebar) closes by itself and returns
/// the focus to whoever opened it; the `#` and `@` list closes until the query changes; the field
/// of an answer goes back to the options. With none of that, the cursor goes to the composer field.
pub fn escape(s: &mut State, tx: &mut Tx) -> bool {
    if !s.screen.live() {
        return false;
    }
    // The image viewer closes before everything else; it never opens under another overlay.
    if s.viewer.is_some() {
        crate::screens::viewer::close(s, tx);
        return true;
    }
    // The project list closes before everything else (or goes back to the first step).
    if s.picker.is_some() {
        return crate::screens::picker::escape(s, tx);
    }
    // Then «Novo projeto»: it closes (except while it is creating) and returns the focus. The
    // two are never open together: each one traps the keys and the click while it is open.
    if s.new_project.is_some() {
        crate::screens::new_project::close(s, tx);
        return true;
    }
    // Then the search: it closes and returns the focus to whoever had it.
    if s.palette.is_some() {
        crate::screens::palette::close(s, tx);
        return true;
    }
    // The colour popover: after the search, before the item panel.
    let colors = crate::screens::color::is_open(s);
    // Opened on top, with their own Esc: Rune closes them and returns the focus.
    if s.chat.stream.menu.is_some()
        || s.chat.stream.purge.is_some()
        || s.chat.shell.drawer
        || s.settings.model_menu.is_some()
        || colors
        || crate::screens::project_head::row_menu(s).is_some()
        || matches!(&s.screen, Screen::Project(p) if p.host_menu.is_some()
            || crate::screens::project_head::covers(p))
    {
        return false;
    }
    // The item panel's edit closes before anything else of the panel (the text is not saved).
    if crate::screens::item::editing(s) {
        crate::screens::item::cancel_edit(s, tx);
        return true;
    }
    let c = &mut s.chat;
    // The guidance editor goes back to its section's row.
    if matches!(s.screen, Screen::Settings(_)) && tx.focused() == Some("guidance-field") {
        focus_home(s, tx);
        return true;
    }
    // Another field (the answer to a question) has its own Esc.
    if tx.text_focused() && tx.focused() != Some("field") {
        return false;
    }
    if crate::view::popup::shown(c).is_some() {
        if let Some(p) = &mut c.composer.popup {
            p.closed_at = Some(p.at.query.clone());
        }
        return true;
    }
    // The item panel closes, and the focus goes back to whoever opened it.
    if s.panel.is_some() {
        crate::screens::item::close(s, tx);
        return true;
    }
    focus_home(s, tx);
    true
}

/// The keys of the whole window (`App::on_key_capture`): those of an open «Novo projeto», alone;
/// `Ctrl K` and those of the open search; `Ctrl B` (the sidebar); with the search closed, `Ctrl Z` and `Ctrl Shift Z`,
/// `Ctrl S` in the settings, ↑ ↓ and Enter on a project page; then `Esc`.
pub fn keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // With the image viewer open, only its keys.
    if s.viewer.is_some() {
        return crate::screens::viewer::on_key(s, ev, tx);
    }
    // With the project list open, no key reaches the page behind it.
    if s.picker.is_some() {
        return crate::screens::picker::on_key(s, ev, tx);
    }
    // With «Novo projeto» open, only its keys: none reaches the screen below.
    if s.new_project.is_some() {
        return crate::screens::new_project::on_key(s, ev, tx);
    }
    // Ctrl K opens or closes the search, from any screen except the error one; a field's text
    // stays.
    if ev.is_command('k') && !ev.mods.shift && !ev.mods.alt && s.screen.live() {
        if s.palette.is_some() {
            crate::screens::palette::close(s, tx);
        } else {
            crate::screens::palette::open(s, tx);
        }
        return true;
    }
    if crate::screens::palette::on_key(s, ev, tx) {
        return true;
    }
    // The project's head (F2, and Enter and Esc in the name's field) and `Ctrl Z` in the 8 s after
    // excluding a project.
    if s.palette.is_none()
        && (crate::screens::project_head::on_key(s, ev, tx)
            || crate::screens::project_acts::on_key(s, ev, tx)
            || crate::screens::complete::on_key(s, ev, tx))
    {
        return true;
    }
    // Ctrl B hides or shows the sidebar, except under the search and what opens on top of the
    // screen (the dialog, the menus, the colour popover), which keep the keys. The image viewer,
    // the project list and «Novo projeto» already returned above with their own keys.
    if ev.is_command('b')
        && !ev.mods.shift
        && !ev.mods.alt
        && s.screen.live()
        && s.palette.is_none()
        && s.chat.stream.purge.is_none()
        && s.chat.stream.menu.is_none()
        && s.settings.model_menu.is_none()
        && !crate::screens::color::is_open(s)
        && crate::screens::project_head::row_menu(s).is_none()
    {
        crate::view::sidebar::toggle(s, tx);
        return true;
    }
    // With the item panel open, ↑ ↓ walk the page's items and it follows; with the focus on it, no
    // page key acts behind it.
    if s.palette.is_none() && crate::screens::item::on_key(s, ev, tx) {
        return true;
    }
    if s.palette.is_none()
        && !crate::screens::item::has_focus(s, tx)
        && (crate::view::actions::undo_key(s, ev, tx)
            || crate::screens::settings::on_key(s, ev, tx)
            || project::on_key(s, ev, tx)
            || crate::screens::deleted::on_key(s, ev, tx)
            || crate::screens::todo::on_key(s, ev, tx))
    {
        return true;
    }
    if !ev.mods.is_empty() {
        return false;
    }
    match ev.key {
        Key::Escape => escape(s, tx),
        // Enter on the message with the focus (not on a control of it) opens or closes the card.
        Key::Enter => {
            let id = s
                .screen
                .live()
                .then_some(s.chat.stream.on_message)
                .flatten();
            id.is_some_and(|id| crate::view::stream::toggle(&mut s.chat, id))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::EntityId;
    use rune::{Key, Mods, Runtime};

    use super::{Dest, go};
    use crate::sample::{Notes, board_01, page};
    use crate::screens::project::ProjectScreen;
    use crate::state::{Screen, State};
    use crate::testing::{
        CTRL, chat_of, chat_rt, chat_state, click, el, press, rt_sized, tab_to, text_of, typ,
    };
    use crate::worker::JobError;
    use crate::worker::{Event, Job, Worker};

    fn focused(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    /// «Novo projeto» opened from the search on the settings (the opener is unknown, or was in the
    /// item panel that closed): closing it focuses the page, not a composer field that is not there.
    #[test]
    fn closing_new_project_whose_opener_is_gone_focuses_the_page() {
        use crate::screens::new_project::{self, Purpose};
        for opener in [None, Some(crate::screens::item::KEY)] {
            let mut rt = chat_rt(Notes::new().chat());
            to(&mut rt, Dest::Settings);
            rt.update(move |s, tx| {
                new_project::open(s, tx, Purpose::Create);
                s.new_project.as_mut().unwrap().back_to = opener.map(str::to_owned);
            });
            rt.frame(0.016);
            assert!(rt.state.panel.is_none());
            rt.update(new_project::close);
            rt.frame(0.016);
            let home = rt.state.settings.section.key();
            assert_eq!(focused(&rt).as_deref(), Some(home), "opener {opener:?}");
        }
    }

    /// The search closed on the settings, which have no composer field: the focus goes to the
    /// first control of the page, as `Esc` does.
    #[test]
    fn closing_the_search_on_the_settings_keeps_the_focus_on_the_page() {
        let mut rt = chat_rt(Notes::new().chat());
        to(&mut rt, Dest::Settings);
        rt.update(|_, tx| tx.blur());
        rt.frame(0.016);
        rt.update(crate::screens::palette::open);
        rt.frame(0.016);
        rt.update(crate::screens::palette::close);
        rt.frame(0.016);
        let home = rt.state.settings.section.key();
        assert_eq!(focused(&rt).as_deref(), Some(home));
    }

    fn to(rt: &mut Runtime<State>, dest: Dest) {
        rt.update(move |s, tx| go(s, tx, dest));
        rt.frame(0.016);
    }

    fn project_named(rt: &Runtime<State>, name: &str) -> EntityId {
        chat_of(rt)
            .shell
            .projects
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("no project {name}"))
            .id
    }

    fn open_project(rt: &Runtime<State>) -> Option<Option<EntityId>> {
        match &rt.state.screen {
            Screen::Project(p) => Some(p.id),
            _ => None,
        }
    }

    #[test]
    fn clicking_a_project_opens_it_and_selects_its_row() {
        let mut rt = chat_rt(board_01().chat());
        let api = project_named(&rt, "api");
        let row = format!("project-{}", api.0);
        assert!(
            el(&rt, "nav-chat").effective_fill.is_some(),
            "the chat open"
        );
        click(&mut rt, &row);
        // The background of the row that stopped being the open one goes away with the transition.
        rt.frame(0.5);
        assert_eq!(open_project(&rt), Some(Some(api)));
        assert_eq!(
            text_of(&rt, "page-name"),
            "api",
            "the name before the page arrives"
        );
        assert!(el(&rt, &row).effective_fill.is_some(), "its row selected");
        assert_eq!(
            el(&rt, "nav-chat").effective_fill,
            None,
            "only one selected"
        );
        assert_eq!(
            focused(&rt).as_deref(),
            Some("field"),
            "the focus on the page field"
        );
        assert!(rt.find("composer").is_some(), "the field on every screen");
        click(&mut rt, "nav-chat");
        rt.frame(0.5);
        assert!(matches!(rt.state.screen, Screen::Chat));
        assert_eq!(el(&rt, &row).effective_fill, None);
    }

    #[test]
    fn in_the_narrow_window_choosing_a_destination_closes_the_drawer() {
        let mut rt = rt_sized(chat_state(board_01().chat()), (720.0, 480.0), false);
        let api = format!("project-{}", project_named(&rt, "api").0);
        click(&mut rt, "drawer-open");
        click(&mut rt, &api);
        assert!(
            rt.find("drawer-scrim").is_none(),
            "the click closes the sidebar"
        );
        assert!(!chat_of(&rt).shell.drawer);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("field"),
            "the focus goes to the page"
        );
        assert!(!el(&rt, "composer").inert);

        // By keyboard: the focus starts on the row of the open screen; Enter on that of "Notas sem
        // projeto".
        click(&mut rt, "drawer-open");
        assert_eq!(focused(&rt).as_deref(), Some(api.as_str()));
        tab_to(&mut rt, "nav-inbox");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find("drawer-scrim").is_none());
        assert_eq!(open_project(&rt), Some(None));
        assert_eq!(focused(&rt).as_deref(), Some("field"));
    }

    #[test]
    fn the_inbox_row_opens_the_page_titled_notas_sem_projeto() {
        let mut rt = chat_rt(board_01().chat());
        click(&mut rt, "nav-inbox");
        rt.frame(0.5);
        assert_eq!(open_project(&rt), Some(None));
        assert_eq!(text_of(&rt, "page-name"), "Notas sem projeto");
        assert!(rt.find("page-icon-inbox").is_some());
        assert!(rt.find("page-repos").is_none(), "no repository line");
        assert!(el(&rt, "nav-inbox").effective_fill.is_some());
        assert_eq!(el(&rt, "nav-chat").effective_fill, None);
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some("Escreva uma nota"),
            "nothing is marked in it"
        );
    }

    #[test]
    fn a_reply_for_a_project_already_left_is_dropped() {
        let notes = board_01();
        let mut rt = chat_rt(notes.chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let (api, infra) = (project_named(&rt, "api"), project_named(&rt, "infra"));
        to(&mut rt, Dest::Project(api));
        to(&mut rt, Dest::Project(infra));
        let asked: Vec<_> = inbox
            .try_iter()
            .filter(|(_, j)| matches!(j, Job::Project(..)))
            .collect();
        assert_eq!(
            asked
                .iter()
                .filter_map(|(_, j)| match j {
                    Job::Project(id, _) => Some(*id),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [api, infra]
        );
        let (first, second) = (asked[0].0, asked[1].0);
        let api_page = Box::new(page(&notes, api));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Project(first, Some(api_page))));
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, "page-name"),
            "infra",
            "the api page does not enter"
        );
        assert!(rt.find("page-standing").is_none(), "nor its count");
        let infra_page = Box::new(page(&notes, infra));
        rt.update(move |s, tx| {
            crate::events::apply(s, tx, Event::Project(second, Some(infra_page)))
        });
        rt.frame(0.016);
        assert!(rt.find("page-standing").is_some(), "its own page entered");
    }

    /// A page request that failed after leaving it (or that another request for the same page
    /// already replaced) says nothing in the composer field.
    #[test]
    fn a_stale_failed_page_request_says_nothing_in_the_field() {
        let notes = board_01();
        let mut rt = chat_rt(notes.chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let api = project_named(&rt, "api");
        let asked = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| -> Vec<u64> {
            inbox
                .try_iter()
                .filter(|(_, j)| matches!(j, Job::Project(..) | Job::Inbox(_)))
                .map(|(s, _)| s)
                .collect()
        };
        let busy = || JobError::Store(ibid_core::ports::StoreError::Backend("ocupado".into()));
        let fail = |rt: &mut Runtime<State>, seq: u64| {
            let e = busy();
            rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
            rt.frame(0.016);
        };
        // Left the page.
        to(&mut rt, Dest::Project(api));
        let left = asked(&inbox)[0];
        to(&mut rt, Dest::Chat);
        fail(&mut rt, left);
        assert_eq!(
            chat_of(&rt).composer.send_error,
            None,
            "nothing in the field"
        );
        assert!(rt.find("send-error").is_none());
        // An older request for the same page, replaced by the one from the sidebar.
        to(&mut rt, Dest::Project(api));
        let older = asked(&inbox)[0];
        let (n, rows) = (
            chat_of(&rt).shell.inbox_open,
            chat_of(&rt).shell.projects.clone(),
        );
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(n, rows)));
        rt.frame(0.016);
        assert_eq!(asked(&inbox).len(), 1, "the sidebar asks again");
        fail(&mut rt, older);
        assert_eq!(chat_of(&rt).composer.send_error, None);
        assert!(
            rt.find("page-error-row").is_none(),
            "no error on the page either"
        );
    }

    #[test]
    fn a_sidebar_change_asks_the_open_page_once_and_never_on_the_chat() {
        let mut rt = chat_rt(board_01().chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let pages = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| {
            inbox
                .try_iter()
                .filter(|(_, j)| matches!(j, Job::Project(..) | Job::Inbox(_)))
                .count()
        };
        let sidebar = |rt: &mut Runtime<State>| {
            let (n, rows) = (
                chat_of(rt).shell.inbox_open,
                chat_of(rt).shell.projects.clone(),
            );
            rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(n, rows)));
            rt.frame(0.016);
        };
        sidebar(&mut rt);
        assert_eq!(pages(&inbox), 0, "in the chat, nothing");
        to(&mut rt, Dest::Inbox);
        assert_eq!(pages(&inbox), 1);
        sidebar(&mut rt);
        assert_eq!(pages(&inbox), 1, "once");
    }

    /// `Ctrl Z` on a page only acts on the note written in it (`sent_here`), kept with the request
    /// number; leaving and coming back, nothing.
    #[test]
    fn ctrl_z_on_a_page_acts_only_on_the_note_sent_there() {
        let notes = crate::sample::Notes::new();
        notes.project("api");
        notes.note(
            "rever a migração #api",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item("task", "Rever a migração", &["api"])],
                &[],
                None,
            ))),
        );
        let mut rt = chat_rt(notes.chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let api = project_named(&rt, "api");
        let undos = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| -> Vec<Job> {
            inbox
                .try_iter()
                .map(|(_, j)| j)
                .filter(|j| matches!(j, Job::Undo(_)))
                .collect()
        };
        to(&mut rt, Dest::Project(api));
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(undos(&inbox).is_empty(), "no note written here");
        // A note written on the page: kept as the newest.
        typ(&mut rt, "ação");
        press(&mut rt, Key::Enter, Mods::default());
        let seq = inbox
            .try_iter()
            .find(|(_, j)| matches!(j, Job::Send { .. }))
            .map(|(s, _)| s)
            .expect("the send");
        let newest = chat_of(&rt).stream.cards.last().expect("organised").clone();
        let id = newest.message.id;
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Captured(seq, newest)));
        rt.frame(0.016);
        press(&mut rt, Key::Command('z'), CTRL);
        assert_eq!(undos(&inbox), [Job::Undo(id)]);
        // Leaving and coming back, the page does not remember.
        to(&mut rt, Dest::Chat);
        to(&mut rt, Dest::Project(api));
        rt.update(|s, _| {
            s.chat.stream.acting.clear();
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(
            undos(&inbox).is_empty(),
            "nothing after leaving and coming back"
        );
    }

    #[test]
    fn a_card_request_works_on_a_page() {
        let mut rt = chat_rt(board_01().chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        to(&mut rt, Dest::Inbox);
        let id = chat_of(&rt).stream.cards[0].message.id;
        rt.update(move |s, _| assert!(crate::view::message::act(s, id, Job::Undo(id))));
        assert!(inbox.try_iter().any(|(_, j)| j == Job::Undo(id)));
    }

    #[test]
    fn going_to_the_open_project_keeps_its_page_and_its_note() {
        let notes = board_01();
        let mut rt = chat_rt(notes.chat());
        let api = project_named(&rt, "api");
        let page = Box::new(page(&notes, api));
        rt.update(move |s, _| {
            let mut p = ProjectScreen::new(Some(api), "api".into());
            p.page = Some(*page);
            p.sent_here = Some(ibid_core::ids::MessageId::new(chrono::Utc::now()));
            s.screen = Screen::Project(Box::new(p));
        });
        rt.frame(0.016);
        to(&mut rt, Dest::Project(api));
        match &rt.state.screen {
            Screen::Project(p) => {
                assert!(p.page.is_some(), "the page that was read stays");
                assert!(p.sent_here.is_some(), "and the note written in it");
            }
            _ => panic!("on the page"),
        }
    }

    /// The row of the open screen is the current page for the screen reader (`aria-current`).
    #[test]
    fn the_open_row_is_the_current_page_for_assistive_tech() {
        let mut rt = chat_rt(board_01().chat());
        click(&mut rt, "nav-inbox");
        let tree = rt.accessibility_tree();
        let current: Vec<String> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.aria_current().is_some())
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        assert_eq!(current, ["Notas sem projeto"]);
    }

    /// Without a worker to ask (closing), the page does not say the project does not exist nor
    /// show the empty state: only the header.
    #[test]
    fn a_page_that_could_not_be_asked_shows_only_its_header() {
        let mut rt = chat_rt(board_01().chat());
        let (worker, inbox) = Worker::idle();
        drop(inbox);
        rt.update(|s, _| s.worker = Some(worker));
        let api = project_named(&rt, "api");
        to(&mut rt, Dest::Project(api));
        assert!(
            rt.find("page-gone").is_none(),
            "does not say it does not exist"
        );
        assert!(rt.find("page-empty").is_none(), "nor the empty state");
        to(&mut rt, Dest::Inbox);
        assert!(rt.find("page-empty").is_none());
    }

    #[test]
    fn a_failed_reread_of_a_page_shows_the_error_without_the_empty_block() {
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        let id = crate::sample::project_id(&notes, "notas");
        let mut rt = chat_rt(notes.chat());
        let page = Box::new(page(&notes, id));
        rt.update(move |s, _| {
            let mut p = ProjectScreen::new(Some(id), "notas".into());
            p.page = Some(*page);
            p.failed = true;
            s.screen = Screen::Project(Box::new(p));
        });
        rt.frame(0.016);
        assert!(rt.find("page-error-row").is_some());
        assert!(rt.find("page-empty").is_none(), "one or the other");
    }

    /// A long project name does not make the composer field grow: the hint stays on one line.
    #[test]
    fn a_very_long_project_name_keeps_the_field_at_one_line() {
        let long = "relatórios trimestrais da diretoria e do conselho fiscal da cooperativa de água viva do sul, migração de 2027 incluída";
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        notes.project(long);
        let mut rt = rt_sized(chat_state(notes.chat()), (720.0, 480.0), false);
        let short = el(&rt, "field").rect[3];
        let id = project_named(&rt, long);
        to(&mut rt, Dest::Project(id));
        assert_eq!(el(&rt, "field").rect[3], short, "one line");
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some(format!("Escreva uma nota em {long}").as_str()),
            "the screen reader hears the whole name"
        );
    }

    #[test]
    fn escape_with_nothing_open_focuses_the_field() {
        let mut rt = chat_rt(board_01().chat());
        tab_to(&mut rt, "nav-inbox");
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some("field"), "in the chat");
        let api = project_named(&rt, "api");
        to(&mut rt, Dest::Project(api));
        tab_to(&mut rt, "nav-chat");
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some("field"), "on a page");
        // In the field, Esc does not take the focus off it.
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some("field"));
    }

    #[test]
    fn escape_closes_the_hash_list_first_and_the_field_keeps_the_caret() {
        let mut chat = board_01().chat();
        chat.composer.source = crate::sample::mentions();
        let mut rt = chat_rt(chat);
        click(&mut rt, "field");
        typ(&mut rt, "rever #");
        assert!(rt.find("popup").is_some());
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("popup").is_none(), "the list closes");
        assert_eq!(focused(&rt).as_deref(), Some("field"));
        assert_eq!(chat_of(&rt).composer.field.text, "rever #");
    }

    /// 56 messages: Tab enters the flow just once, on the newest, goes through its controls and
    /// then to the field; the arrows walk between the messages, Home and End go to the ends and
    /// Enter opens or closes the card.
    #[test]
    fn the_stream_is_one_tab_stop_and_arrows_walk_it() {
        let notes = Notes::new();
        notes.project("notas");
        for i in 0..56 {
            let reply = crate::sample::reply(
                &[crate::sample::item(
                    "task",
                    &format!("tarefa {i}: migração"),
                    &["notas"],
                )],
                &[],
                None,
            );
            notes.note(&format!("nota {i}: ação #notas"), Some(Ok(reply)));
        }
        let mut rt = chat_rt(notes.chat());
        let cards = &chat_of(&rt).stream.cards;
        let (first, prev, newest) = (
            cards[0].message.id,
            cards[cards.len() - 2].message.id,
            cards[cards.len() - 1].message.id,
        );
        let msg = |id: ibid_core::ids::MessageId| format!("msg-{}", id.0);
        // From the end of the sidebar to the field.
        tab_to(&mut rt, "nav-settings");
        let mut walk = Vec::new();
        for _ in 0..60 {
            press(&mut rt, Key::Tab, Mods::default());
            let k = focused(&rt).expect("something focused");
            if k == "field" {
                break;
            }
            walk.push(k);
        }
        let newest_id = newest.0.to_string();
        assert_eq!(
            walk.first(),
            Some(&msg(newest)),
            "enters on the newest: {walk:?}"
        );
        assert!(
            walk[1..].iter().all(|k| k.contains(&newest_id)),
            "then, only its controls: {walk:?}"
        );
        assert!(walk.len() > 1 && walk.len() < 8, "{walk:?}");
        // Shift+Tab from the field goes back to the newest message.
        press(
            &mut rt,
            Key::Tab,
            rune::Mods {
                shift: true,
                ..Mods::NONE
            },
        );
        assert_eq!(focused(&rt), Some(msg(newest)));
        assert!(
            crate::testing::drawn_ring(&rt, &format!("body-{newest_id}")),
            "the ring around the body"
        );
        press(&mut rt, Key::Up, Mods::default());
        assert_eq!(focused(&rt), Some(msg(prev)));
        press(&mut rt, Key::Home, Mods::default());
        assert_eq!(focused(&rt), Some(msg(first)));
        press(&mut rt, Key::End, Mods::default());
        assert_eq!(focused(&rt), Some(msg(newest)));
        // Enter closes the open card of the newest and opens it again.
        let card = format!("result-{newest_id}");
        assert!(rt.find(&card).is_some(), "open");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find(&card).is_none(), "Enter closes");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find(&card).is_some(), "Enter opens");
        // An older one opens with Enter.
        press(&mut rt, Key::Up, Mods::default());
        let older = format!("result-{}", prev.0);
        assert!(rt.find(&older).is_none());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find(&older).is_some());

        // From an older message, Tab goes through ITS controls and on to the field.
        let walk_from = |rt: &mut Runtime<State>| {
            let mut walk = Vec::new();
            for _ in 0..20 {
                press(rt, Key::Tab, Mods::default());
                let k = focused(rt).expect("something focused");
                if k == "field" {
                    return walk;
                }
                walk.push(k);
            }
            panic!("Tab does not reach the field: {walk:?}");
        };
        let walk = walk_from(&mut rt);
        assert!(
            walk.iter().all(|k| k.contains(&prev.0.to_string())),
            "only the controls of the previous one: {walk:?}"
        );
        // From the oldest, after Home.
        press(
            &mut rt,
            Key::Tab,
            rune::Mods {
                shift: true,
                ..Mods::NONE
            },
        );
        press(&mut rt, Key::Home, Mods::default());
        assert_eq!(focused(&rt), Some(msg(first)));
        let walk = walk_from(&mut rt);
        assert!(
            walk.iter()
                .all(|k| k.ends_with(&first.0.to_string()) || k == "jump"),
            "only the controls of the oldest: {walk:?}"
        );
    }

    #[test]
    fn a_selected_row_has_no_bar_on_its_side() {
        let mut rt = chat_rt(board_01().chat());
        let api = format!("project-{}", project_named(&rt, "api").0);
        let infra = format!("project-{}", project_named(&rt, "infra").0);
        click(&mut rt, &api);
        let row = el(&rt, &api);
        let [x, y, _, h] = row.rect;
        let on_edge: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| e.path != row.path && !row.path.starts_with(&format!("{}/", e.path)))
            .filter(|e| {
                let [ex, ey, ew, eh] = e.rect;
                ex < x + 4.0 && ex + ew > x && ey < y + h && ey + eh > y
            })
            .map(|e| (e.path, e.rect))
            .collect();
        assert!(on_edge.is_empty(), "{on_edge:?}");
        assert_eq!(row.border_color, None);
        let weight = |k: &str| el(&rt, &format!("{k}-label")).text_style.unwrap().weight;
        assert_eq!(weight(&api), weight(&infra), "the weight does not change");
        assert_eq!(el(&rt, &api).rect[0], el(&rt, &infra).rect[0]);
        assert_eq!(el(&rt, &api).rect[2], el(&rt, &infra).rect[2]);
    }
}
