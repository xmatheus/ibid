//! The head of a project's page (board `projeto/cabecalho`, option A): the «⋯» menu (Renomear,
//! Trocar a cor, Vincular repositório, Excluir projeto…), each repository's menu, the name turned
//! into a field while renaming, and the «Excluir projeto» dialog. «Notas sem projeto» has none.

use ibid_core::host::RepoRef;
use ibid_core::ids::EntityId;
use ibid_core::usecases::{NameError, project_name_problem};
use rune::{Key, KeyEvent, LiveRegion, TextEdit, Tx};

use crate::i18n::T;
use crate::screens::project::ProjectScreen;
use crate::state::{Screen, State};
use crate::worker::{Job, JobError};

/// The «⋯» button.
pub const ACTIONS: &str = "page-actions";
/// The name's field while renaming.
pub const RENAME_FIELD: &str = "page-rename-field";
/// The dialog's «Cancelar», where the focus starts.
pub const DELETE_CANCEL: &str = "delete-dialog-cancel";

#[derive(Debug, Default)]
pub struct Head {
    /// The «⋯» menu is open.
    pub menu: bool,
    /// The list of the page's repositories is open (more than one: they share a button).
    pub repo_list: bool,
    /// The repository whose menu is open (its place in the page's list).
    pub repo_menu: Option<usize>,
    pub renaming: Option<Renaming>,
    /// The «Excluir projeto» dialog is open.
    pub deleting: Option<Deleting>,
}

#[derive(Debug)]
pub struct Renaming {
    pub field: TextEdit,
    /// Why Enter does not save: said under the field, its border red.
    pub problem: Option<NameError>,
    /// Saving.
    pub asked: bool,
    /// The database did not answer.
    pub failed: bool,
}

#[derive(Debug, Default)]
pub struct Deleting {
    pub asked: bool,
    pub failed: bool,
}

fn page(s: &mut State) -> Option<&mut ProjectScreen> {
    match &mut s.screen {
        Screen::Project(p) if !p.inbox() && p.id.is_some() => Some(p),
        _ => None,
    }
}

/// Something of the head is open on top: the keys of the page do not act behind it.
pub fn covers(p: &ProjectScreen) -> bool {
    p.head.menu || p.head.repo_list || p.head.repo_menu.is_some() || p.head.deleting.is_some()
}

/// Opens «⋯» with the focus on its first entry: with the ring when the keyboard opened it.
pub fn open_menu(s: &mut State, tx: &mut Tx) {
    if let Some(p) = page(s) {
        p.head.menu = true;
        tx.focus_when_shown("page-menu-rename", tx.focus_visible());
    }
}

pub fn close_menus(s: &mut State) {
    if let Screen::Project(p) = &mut s.screen {
        p.head.menu = false;
        p.head.repo_list = false;
        p.head.repo_menu = None;
    }
}

/// «2 repositórios»: the list of them, the focus on the first.
pub fn open_repo_list(s: &mut State, tx: &mut Tx) {
    if let Some(p) = page(s) {
        p.head.repo_list = true;
        tx.focus_when_shown("repo-list-0", tx.focus_visible());
    }
}

/// Opens repository `i`'s menu with the focus on «Abrir no GitHub», as `open_menu`.
pub fn open_repo_menu(s: &mut State, tx: &mut Tx, i: usize) {
    if let Some(p) = page(s) {
        p.head.repo_list = false;
        p.head.repo_menu = Some(i);
        tx.focus_when_shown("repo-menu-open", tx.focus_visible());
    }
}

/// «Renomear» or F2: the title becomes a field with the name selected.
pub fn start_rename(s: &mut State, tx: &mut Tx) {
    let Some(p) = page(s) else {
        return;
    };
    p.head.menu = false;
    if p.head.renaming.is_none() {
        let name = p.stored_name().to_owned();
        let mut field = TextEdit::new(name);
        // The whole name selected: typing replaces it.
        field.anchor = 0;
        p.head.renaming = Some(Renaming {
            field,
            problem: None,
            asked: false,
            failed: false,
        });
    }
    tx.focus_when_shown(RENAME_FIELD, tx.focus_visible());
}

/// Esc: the title comes back as it was, and the focus goes to «⋯».
pub fn cancel_rename(s: &mut State, tx: &mut Tx) {
    if let Screen::Project(p) = &mut s.screen
        && p.head.renaming.take().is_some()
    {
        tx.focus_when_shown(ACTIONS, tx.focus_visible());
    }
}

/// The name typed changed: the refusal goes until Enter checks again.
pub fn edited(p: &mut ProjectScreen) {
    if let Some(r) = &mut p.head.renaming {
        r.problem = None;
        r.failed = false;
    }
}

/// Enter: the same name closes the field; a name that cannot be says why; otherwise it is saved.
pub fn save_rename(s: &mut State, tx: &mut Tx) {
    let taken: Vec<String> = s
        .chat
        .shell
        .projects
        .iter()
        .map(|r| r.name.clone())
        .collect();
    let Some(p) = page(s) else {
        return;
    };
    let (Some(id), Some(r)) = (p.id, p.head.renaming.as_mut()) else {
        return;
    };
    if r.asked {
        return;
    }
    let name = r.field.text.trim().to_owned();
    if name == p.stored_name() {
        p.head.renaming = None;
        tx.focus_when_shown(ACTIONS, tx.focus_visible());
        return;
    }
    // Another project's name, ignoring case; this one's own in another case is a rename.
    let others: Vec<&str> = taken
        .iter()
        .map(String::as_str)
        .filter(|n| !n.eq_ignore_ascii_case(p.stored_name()))
        .collect();
    if let Some(problem) = project_name_problem(&name, &others) {
        let said = T(s.lang).rename_problem(&problem, &name);
        if let Some(r) = page(s).and_then(|p| p.head.renaming.as_mut()) {
            r.problem = Some(problem);
        }
        tx.announce(said, LiveRegion::Assertive);
        return;
    }
    if crate::screens::project_acts::rename(s, id, name)
        && let Some(r) = page(s).and_then(|p| p.head.renaming.as_mut())
    {
        r.asked = true;
    }
}

/// The rename of `project` was saved: the field closes on the new name (the page reads again with
/// the sidebar).
pub fn renamed(s: &mut State, tx: &mut Tx, project: ibid_core::ids::EntityId) {
    if let Screen::Project(p) = &mut s.screen
        && p.id == Some(project)
        && let Some(r) = p.head.renaming.take()
    {
        p.name = r.field.text.trim().to_owned();
        tx.focus_when_shown(ACTIONS, tx.focus_visible());
        tx.announce(T(s.lang).renamed_to(&p.name), LiveRegion::Polite);
    }
}

/// The rename was refused: the name's problem under the field, or that the database did not answer.
pub fn rename_failed(s: &mut State, tx: &mut Tx, project: ibid_core::ids::EntityId, e: &JobError) {
    let lang = s.lang;
    let Screen::Project(p) = &mut s.screen else {
        return;
    };
    if p.id != Some(project) {
        return;
    }
    let Some(r) = &mut p.head.renaming else {
        return;
    };
    r.asked = false;
    match e {
        JobError::Project(NameError::Store(_)) | JobError::Store(_) | JobError::Panicked => {
            r.failed = true;
        }
        JobError::Project(n) => {
            let said = T(lang).rename_problem(n, r.field.text.trim());
            r.problem = Some(n.clone());
            tx.announce(said, LiveRegion::Assertive);
        }
        _ => r.failed = true,
    }
}

/// «Excluir projeto…»: the dialog, with the focus on «Cancelar».
pub fn open_delete(s: &mut State, tx: &mut Tx) {
    if let Some(p) = page(s) {
        p.head.menu = false;
        p.head.deleting = Some(Deleting::default());
        tx.focus_when_shown(DELETE_CANCEL, tx.focus_visible());
    }
}

pub fn close_delete(s: &mut State) {
    if let Screen::Project(p) = &mut s.screen
        && p.head.deleting.as_ref().is_some_and(|d| !d.asked)
    {
        p.head.deleting = None;
    }
}

/// The dialog's «Excluir projeto»: the request; the window goes to the chat when it is done.
pub fn confirm_delete(s: &mut State) {
    let Some(p) = page(s) else {
        return;
    };
    let Some(id) = p.id else {
        return;
    };
    // No count yet (the page is on its way): nothing to confirm.
    if p.page.is_none() || p.head.deleting.as_ref().is_some_and(|d| d.asked) {
        return;
    }
    let name = p.stored_name().to_owned();
    let sent = crate::screens::project_acts::delete(s, id, name);
    if let Some(d) = page(s).and_then(|p| p.head.deleting.as_mut()) {
        d.asked = sent;
        d.failed = !sent;
    }
}

/// The exclusion was refused: the dialog stays and says so.
pub fn delete_failed(s: &mut State, _e: &JobError) {
    if let Screen::Project(p) = &mut s.screen
        && let Some(d) = &mut p.head.deleting
    {
        d.asked = false;
        d.failed = true;
    }
}

/// The first entry of a sidebar row's menu, where the focus starts.
pub const ROW_MENU_FIRST: &str = "row-menu-rename";

/// Right click, Shift F10 or the Menu key on a project's sidebar row: the head's project actions
/// in a menu under the row, the focus on the first.
pub fn open_row_menu(s: &mut State, tx: &mut Tx, project: EntityId) {
    if !s.screen.live() {
        return;
    }
    crate::screens::color::close(s);
    s.projects.row_menu = Some(project);
    tx.focus_when_shown(ROW_MENU_FIRST, tx.focus_visible());
}

pub fn close_row_menu(s: &mut State) {
    s.projects.row_menu = None;
}

/// The project whose sidebar row has its menu open.
pub fn row_menu(s: &State) -> Option<EntityId> {
    s.projects.row_menu
}

/// The row menu acts through the project's page: it goes there first if another screen is open.
fn to_page(s: &mut State, tx: &mut Tx, project: EntityId) {
    s.projects.row_menu = None;
    if !matches!(&s.screen, Screen::Project(p) if p.id == Some(project)) {
        crate::nav::go(s, tx, crate::nav::Dest::Project(project));
    }
}

/// The row menu's «Renomear»: on the project's page, as the head's.
pub fn row_rename(s: &mut State, tx: &mut Tx, project: EntityId) {
    to_page(s, tx, project);
    start_rename(s, tx);
}

/// The row menu's «Excluir projeto…»: on the project's page, the head's dialog.
pub fn row_delete(s: &mut State, tx: &mut Tx, project: EntityId) {
    to_page(s, tx, project);
    open_delete(s, tx);
}

/// «Desvincular deste projeto»: one row in ibid's database, at once; nothing on GitHub.
pub fn unlink(s: &mut State, repo: RepoRef) {
    let Some(p) = page(s) else {
        return;
    };
    let Some(project) = p.id else {
        return;
    };
    p.head.repo_menu = None;
    if let Some(w) = &s.worker {
        let _ = w.send(Job::Link {
            project,
            repos: Vec::new(),
            unlink: vec![repo],
            accounts: Vec::new(),
        });
    }
}

/// F2 on the page renames; in the name's field, Enter saves and Esc cancels.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Screen::Project(p) = &s.screen else {
        return false;
    };
    if p.head.renaming.is_some() && tx.focused() == Some(RENAME_FIELD) {
        return match ev.key {
            Key::Enter if ev.mods.is_empty() => {
                save_rename(s, tx);
                true
            }
            Key::Escape if ev.mods.is_empty() => {
                cancel_rename(s, tx);
                true
            }
            _ => false,
        };
    }
    if ev.key == Key::Function(2) && ev.mods.is_empty() && !covers(p) {
        if p.inbox() || p.id.is_none() {
            return false;
        }
        start_rename(s, tx);
        return true;
    }
    false
}
