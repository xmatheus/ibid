//! «Novo projeto» (board `novo-projeto/01`): create by hand, by name, or from the GitHub
//! repositories the person picks; the same list, alone, is «Vincular repositórios» on a project.
//! Nothing calls `gh` before the person asks for the list. Dialog on top of the screen: the screen
//! below does not change or receive keys while it is open.

use chrono::{DateTime, Utc};
use ibid_core::fold::fold;
use ibid_core::host::{HostAccount, RepoRef};
use ibid_core::ids::EntityId;
use ibid_core::ports::HostError;
use ibid_core::usecases::{
    ImportError, NameError, RepoRow, Taken, project_name_problem, valid_name,
};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::compose_text::note_text;
use crate::nav::{Dest, go};
use crate::state::State;
use crate::worker::{Job, JobError, ReposError, Seq, Vias};

/// The name field, the filter field and the control for the two modes.
pub const NAME: &str = "np-name";
pub const FILTER: &str = "np-filter";
pub const WAYS: &str = "np-ways";
/// The control for the account; each option is `np-account-{i}`.
pub const ACCOUNT: &str = "np-account";
/// The box for what failed: it receives focus and scrolls with the arrows.
pub const FAILS: &str = "np-fails";

/// The most rows the list draws: the filter finds the others.
pub const SHOWN: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    ByHand,
    FromRepos,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    Create,
    /// Only the list, with the title «Vincular repositórios».
    Link {
        project: EntityId,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repos {
    /// The request for the list, still unanswered.
    Asking(Seq),
    Listed(Vec<RepoRow>),
    NoGh,
    /// `gh` without an account (`HostError::Unavailable`, as the GitHub read treats it).
    NoAccount,
    /// GitHub (or `gh`) failed, and when (wall clock).
    Failed {
        why: HostError,
        at: DateTime<Utc>,
    },
    /// The notes database did not answer when marking the ones already taken.
    Store,
    /// An ibid error interrupted the read.
    Broke,
}

pub struct NewProject {
    pub purpose: Purpose,
    pub way: Way,
    pub name: TextEdit,
    pub name_error: Option<NameError>,
    /// `None`: the list has not been requested yet.
    pub repos: Option<Repos>,
    pub filter: TextEdit,
    /// The accounts signed in to `gh`, when there is more than one to choose from.
    pub accounts: Vec<HostAccount>,
    /// The one whose repositories the list shows; None: only one, or not known yet.
    pub account: Option<String>,
    /// Which account each marked repository was marked in (`Vias`).
    pub vias: Vias,
    /// In the order they were marked.
    pub marked: Vec<RepoRef>,
    /// The chosen row, among the ones `visible` returns.
    pub selected: usize,
    /// The request to create (or link) still unanswered: closing and a second press wait.
    pub creating: Option<Seq>,
    /// Those that did not become a project (or were not linked) in the last request, and why.
    pub not_made: Vec<(RepoRef, ImportError)>,
    /// The last create request broke midway (an ibid error).
    pub broke: bool,
    /// Linked in the last request, but reading them failed (the link stays).
    pub unread: Vec<(RepoRef, HostError)>,
    /// Who had focus on open: focus returns to it on close.
    pub back_to: Option<String>,
    /// In «Vincular repositórios», GitHub did not list: the list holds only the linked ones, and
    /// this says why and when.
    pub list_failed: Option<(HostError, DateTime<Utc>)>,
}

impl NewProject {
    pub(crate) fn new(purpose: Purpose, back_to: Option<String>) -> Self {
        let way = match purpose {
            Purpose::Create => Way::ByHand,
            Purpose::Link { .. } => Way::FromRepos,
        };
        Self {
            purpose,
            way,
            name: TextEdit::new(""),
            name_error: None,
            repos: None,
            filter: TextEdit::new(""),
            accounts: Vec::new(),
            account: None,
            vias: Vec::new(),
            marked: Vec::new(),
            selected: 0,
            creating: None,
            not_made: Vec::new(),
            broke: false,
            unread: Vec::new(),
            back_to,
            list_failed: None,
        }
    }

    /// The project the list links to, in «Vincular repositórios».
    pub fn linking(&self) -> Option<EntityId> {
        match &self.purpose {
            Purpose::Link { project, .. } => Some(*project),
            Purpose::Create => None,
        }
    }

    /// The row can be marked (or unmarked): free to become a project; in «Vincular repositórios», all
    /// of them (unmarking one already linked unlinks it from this project).
    pub fn markable(&self, row: &RepoRow) -> bool {
        match self.purpose {
            Purpose::Create => row.taken.is_none(),
            Purpose::Link { .. } => true,
        }
    }

    /// Marked in an account other than the one listed: it stays marked, out of sight.
    fn marked_elsewhere(&self, repo: &RepoRef) -> bool {
        self.vias
            .iter()
            .any(|(r, login)| r == repo && Some(login) != self.account.as_ref())
    }

    /// The accounts of `repos`, for the request that links them.
    fn vias_of(&self, repos: &[RepoRef]) -> Vias {
        let asked = |(r, _): &&(RepoRef, String)| repos.contains(r);
        self.vias.iter().filter(asked).cloned().collect()
    }

    /// Those linked to this project when the list came.
    fn here(&self) -> Vec<RepoRef> {
        match &self.repos {
            Some(Repos::Listed(rows)) => rows
                .iter()
                .filter(|r| r.taken == Some(Taken::Here))
                .map(|r| r.repo.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    /// In «Vincular repositórios»: the marked ones not yet linked, and the linked ones that were
    /// unmarked.
    pub fn changes(&self) -> (Vec<RepoRef>, Vec<RepoRef>) {
        let here = self.here();
        let link = self
            .marked
            .iter()
            .filter(|r| !here.contains(r))
            .cloned()
            .collect();
        let unlink = here
            .into_iter()
            .filter(|r| !self.marked.contains(r))
            .collect();
        (link, unlink)
    }

    /// The typed name, without spaces at the ends.
    pub fn typed(&self) -> &str {
        self.name.text.trim()
    }

    /// The markup the note would write for the typed name (`#"reforma da sede"`).
    pub fn tag(&self) -> Option<String> {
        let name = self.typed();
        (!name.is_empty() && valid_name(name)).then(|| {
            let label = format!("#{name}");
            note_text(&label, &[(0..label.len(), label.clone())])
        })
    }

    /// «Criar projeto» can be pressed.
    pub fn can_create_by_hand(&self) -> bool {
        !self.typed().is_empty()
            && self.creating.is_none()
            && !matches!(
                self.name_error,
                Some(NameError::Invalid | NameError::Taken | NameError::Reserved)
            )
    }
}

/// What the list shows: the rows whose `owner/name` contains the filter, ignoring case and accents.
pub fn visible(n: &NewProject) -> Vec<&RepoRow> {
    let Some(Repos::Listed(rows)) = &n.repos else {
        return Vec::new();
    };
    let q = fold(n.filter.text.trim());
    rows.iter()
        .filter(|r| q.is_empty() || fold(&r.repo.to_string()).contains(&q))
        .collect()
}

/// Opens the dialog on top of the screen. Create opens on «Criar à mão», with focus on the name,
/// and asks nothing of `gh`; link opens only the list and requests it.
pub fn open(s: &mut State, tx: &mut Tx, purpose: Purpose) {
    if !s.screen.live() || s.new_project.is_some() {
        return;
    }
    // One layer at a time: an item's project list closes (it traps keys and clicks).
    s.picker = None;
    // Opened from the search: its field goes away; focus returns to whoever opened the search.
    let back_to = tx
        .focused()
        .filter(|k| !k.starts_with("palette"))
        .map(str::to_owned);
    let link = matches!(purpose, Purpose::Link { .. });
    let mut n = NewProject::new(purpose, back_to);
    if link {
        n.filter.focused = true;
    } else {
        n.name.focused = true;
    }
    s.new_project = Some(n);
    if link {
        ask(s);
        tx.focus_when_shown(FILTER, false);
    } else {
        tx.focus_when_shown(NAME, false);
    }
}

/// «Vincular a api» on a repository row: the dialog becomes «Vincular repositórios» of that project, with
/// the repository already marked.
pub fn link_to(s: &mut State, tx: &mut Tx, project: EntityId, name: String, repo: RepoRef) {
    let Some(from) = s.new_project.take_if(|n| n.creating.is_none()) else {
        return;
    };
    open(s, tx, Purpose::Link { project, name });
    if let Some(n) = &mut s.new_project {
        n.back_to = from.back_to;
        mark(n, repo, from.account.clone());
        n.accounts = from.accounts;
        n.account = from.account;
    }
    // The list of the account the row was in, not of the active one.
    if s.new_project.as_ref().is_some_and(|n| n.account.is_some()) {
        ask(s);
    }
}

/// `Esc` or «Cancelar»: closes and returns focus. Refused while creating.
pub fn close(s: &mut State, tx: &mut Tx) {
    if s.new_project.as_ref().is_some_and(|n| n.creating.is_some()) {
        return;
    }
    if let Some(n) = s.new_project.take() {
        crate::nav::focus_back(s, tx, n.back_to.as_deref());
    }
}

/// Requests the repository list (the first time, or again through the state buttons).
pub fn ask(s: &mut State) {
    let (Some(n), Some(w)) = (&mut s.new_project, &s.worker) else {
        return;
    };
    if n.creating.is_some() {
        return;
    }
    if let Ok(seq) = w.send(Job::Repos(n.linking(), n.account.clone())) {
        n.repos = Some(Repos::Asking(seq));
        n.list_failed = None;
        s.new_project_asks.insert(seq);
    }
}

/// The accounts arrived, before the list of the same request: that list is the active one's.
pub fn accounts(s: &mut State, seq: Seq, accounts: Vec<HostAccount>) {
    let Some(n) = s.new_project.as_mut() else {
        return;
    };
    if n.repos == Some(Repos::Asking(seq)) {
        let active = accounts.iter().find(|a| a.active);
        n.account = active.map(|a| a.login.clone());
        n.accounts = accounts;
    }
}

/// Lists another account's repositories; what was marked in the others stays marked.
pub fn choose_account(s: &mut State, login: &str) {
    let Some(n) = s.new_project.as_mut() else {
        return;
    };
    if n.creating.is_some() || n.account.as_deref() == Some(login) {
        return;
    }
    n.account = Some(login.to_owned());
    ask(s);
}

/// Switches mode; the list is requested the first time the person picks the second. The list's keys
/// (↑ ↓, Space, `Ctrl ↵`) stay on the filter: with the list read, it receives focus; before that,
/// when it arrives (`listed`).
pub fn switch(s: &mut State, tx: &mut Tx, way: Way) {
    let Some(n) = &mut s.new_project else {
        return;
    };
    if n.creating.is_some() || n.linking().is_some() || n.way == way {
        return;
    }
    n.way = way;
    match way {
        Way::FromRepos if n.repos.is_none() => ask(s),
        Way::FromRepos => {
            if matches!(n.repos, Some(Repos::Listed(_))) {
                tx.focus_when_shown(FILTER, false);
            }
        }
        Way::ByHand => tx.focus_when_shown(NAME, false),
    }
}

/// The name changed: the error is checked again, as the core will check on create.
pub fn name_edited(s: &mut State) {
    let Some(n) = &mut s.new_project else {
        return;
    };
    n.broke = false;
    let taken: Vec<&str> = s
        .chat
        .shell
        .projects
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    // The core's rule, the same as `create_project`; empty is not yet an error to show.
    n.name_error =
        project_name_problem(n.name.text.trim(), &taken).filter(|e| *e != NameError::Empty);
}

/// The filter changed: the choice goes back to the first row that can be marked.
pub fn filter_edited(s: &mut State) {
    if let Some(n) = &mut s.new_project {
        n.selected = first_markable(n);
    }
}

fn first_markable(n: &NewProject) -> usize {
    visible(n)
        .iter()
        .take(SHOWN)
        .position(|r| n.markable(r))
        .unwrap_or(0)
}

/// Marks or unmarks the repository (Space or a click on the row).
pub fn toggle(n: &mut NewProject, repo: &RepoRef) {
    if n.creating.is_some() {
        return;
    }
    let ok = visible(n).iter().any(|r| r.repo == *repo && n.markable(r));
    if !ok {
        return;
    }
    match n.marked.iter().position(|r| r == repo) {
        Some(i) => {
            n.marked.remove(i);
            n.vias.retain(|(r, _)| r != repo);
        }
        None => mark(n, repo.clone(), n.account.clone()),
    }
}

fn mark(n: &mut NewProject, repo: RepoRef, account: Option<String>) {
    n.vias.retain(|(r, _)| *r != repo);
    n.vias.extend(account.map(|a| (repo.clone(), a)));
    n.marked.push(repo);
}

/// A click on the row: it becomes the chosen one and is marked or unmarked.
pub fn press_row(n: &mut NewProject, i: usize, repo: &RepoRef) {
    if n.creating.is_some() {
        return;
    }
    n.selected = i;
    toggle(n, repo);
}

/// ↑ ↓: the next row that can be marked; the taken ones are not stops.
fn step(n: &mut NewProject, down: bool) -> Option<usize> {
    let shown: Vec<bool> = visible(n)
        .iter()
        .take(SHOWN)
        .map(|r| n.markable(r))
        .collect();
    let from = n.selected;
    let next = if down {
        (from + 1..shown.len()).find(|&i| shown[i])
    } else {
        (0..from.min(shown.len())).rev().find(|&i| shown[i])
    }?;
    n.selected = next;
    Some(next)
}

/// The key of row `i` of the list.
pub fn row_key(i: usize) -> String {
    format!("np-row-{i}")
}

/// The main button: creates by hand, creates from the marked ones or links. A second press, with
/// the request in progress, does nothing.
pub fn create(s: &mut State) {
    let (Some(n), Some(w)) = (&mut s.new_project, &s.worker) else {
        return;
    };
    if n.creating.is_some() {
        return;
    }
    let job = match (&n.purpose, n.way) {
        (Purpose::Create, Way::ByHand) => {
            if !n.can_create_by_hand() {
                return;
            }
            Job::CreateProject(n.typed().to_owned())
        }
        (Purpose::Link { project, .. }, _) => {
            let (repos, unlink) = n.changes();
            if repos.is_empty() && unlink.is_empty() {
                return;
            }
            Job::Link {
                project: *project,
                accounts: n.vias_of(&repos),
                repos,
                unlink,
            }
        }
        _ if n.marked.is_empty() => return,
        (Purpose::Create, Way::FromRepos) => Job::Import(n.marked.clone(), n.vias_of(&n.marked)),
    };
    if let Ok(seq) = w.send(job) {
        n.creating = Some(seq);
        n.broke = false;
        n.not_made.clear();
        n.unread.clear();
        if n.way == Way::ByHand {
            n.name.focused = false;
        }
        s.new_project_asks.insert(seq);
    }
}

/// The list (or, without `gh`, the answer to create or link) arrived.
pub fn listed(s: &mut State, tx: &mut Tx, seq: Seq, r: Result<Vec<RepoRow>, ReposError>) {
    let tr = crate::i18n::T(s.lang);
    s.new_project_asks.remove(&seq);
    let wall = s.chat.shell.wall;
    let Some(n) = &mut s.new_project else {
        return;
    };
    let creating = n.creating == Some(seq);
    if !creating && n.repos != Some(Repos::Asking(seq)) {
        return;
    }
    if creating {
        n.creating = None;
    }
    n.repos = Some(match r {
        Ok(rows) => Repos::Listed(rows),
        Err(ReposError::NoGh) => Repos::NoGh,
        // The linked ones came beside the error: they can be unlinked without GitHub.
        Err(ReposError::Host(why, linked)) if !linked.is_empty() && n.linking().is_some() => {
            n.list_failed = Some((why, wall));
            Repos::Listed(linked)
        }
        Err(ReposError::Host(HostError::Unavailable, _)) => Repos::NoAccount,
        Err(ReposError::Host(why, _)) => Repos::Failed { why, at: wall },
        Err(ReposError::Store) => Repos::Store,
    });
    if let Some(Repos::Listed(rows)) = &n.repos {
        // A marked one that can no longer be marked (linked between one request and another)
        // leaves.
        let ok: Vec<RepoRef> = rows
            .iter()
            .filter(|r| n.markable(r))
            .map(|r| r.repo.clone())
            .collect();
        let elsewhere: Vec<RepoRef> = n
            .marked
            .iter()
            .filter(|r| n.marked_elsewhere(r))
            .cloned()
            .collect();
        n.marked.retain(|r| ok.contains(r) || elsewhere.contains(r));
        if n.linking().is_some() {
            let here: Vec<RepoRef> = n.here();
            for r in here.into_iter().rev() {
                if !n.marked.contains(&r) {
                    n.marked.insert(0, r);
                }
            }
        }
        let Some(Repos::Listed(rows)) = &n.repos else {
            return;
        };
        tx.announce(tr.repos_n(rows.len()), rune::LiveRegion::Polite);
        // Choosing the account by keyboard keeps the focus there: ← → go on to the next one.
        let choosing = tx.focused().is_some_and(|k| k.starts_with(ACCOUNT));
        if n.way == Way::FromRepos && !choosing {
            tx.focus_when_shown(FILTER, false);
        }
    }
    n.selected = first_markable(n);
}

/// The repositories became projects: all → closes and opens the first; otherwise the dialog stays,
/// the created ones become «já vinculado a um projeto» and each one that was not says why.
pub fn imported(
    s: &mut State,
    tx: &mut Tx,
    seq: Seq,
    made: Vec<(EntityId, String)>,
    not_made: Vec<(RepoRef, ImportError)>,
) {
    s.new_project_asks.remove(&seq);
    let tr = crate::i18n::T(s.lang);
    let Some(n) = s.new_project.as_mut().filter(|n| n.creating == Some(seq)) else {
        return;
    };
    n.creating = None;
    // Created, only not read: it is among `made` too.
    let created = |e: &ImportError| matches!(e, ImportError::CreatedNotRead(..));
    let not_created = not_made.iter().filter(|(_, e)| !created(e)).count();
    tx.announce(
        tr.made_summary(made.len(), not_created),
        rune::LiveRegion::Polite,
    );
    if not_made.is_empty() && !made.is_empty() {
        s.new_project = None;
        go(s, tx, Dest::Project(made[0].0));
        return;
    }
    // A project that already has the name: the one created now (two repositories with the same
    // name) or one from the sidebar.
    let projects: Vec<(EntityId, String)> = made
        .iter()
        .cloned()
        .chain(s.chat.shell.projects.iter().map(|p| (p.id, p.name.clone())))
        .collect();
    let Some(n) = s.new_project.as_mut() else {
        return;
    };
    let failed = |r: &RepoRef| not_made.iter().find(|(m, _)| m == r).map(|(_, e)| e);
    if let Some(Repos::Listed(rows)) = &mut n.repos {
        for row in rows.iter_mut() {
            if !n.marked.contains(&row.repo) {
                continue;
            }
            let name = row.repo.name().to_lowercase();
            let named = projects.iter().find(|(_, p)| p.to_lowercase() == name);
            match (failed(&row.repo), named) {
                // Became a project: by the whole repository, never by the name alone.
                (None | Some(ImportError::CreatedNotRead(..)), Some((id, p))) => {
                    row.taken = Some(Taken::Linked {
                        project: *id,
                        name: p.clone(),
                        also: Vec::new(),
                    })
                }
                // The name belongs to a project: trying again would never work; the link links to
                // it.
                (Some(ImportError::NameTaken), Some((id, p))) => {
                    row.taken = Some(Taken::Name {
                        project: *id,
                        name: p.clone(),
                    })
                }
                _ => {}
            }
        }
    }
    n.marked
        .retain(|r| failed(r).is_some_and(|e| *e != ImportError::NameTaken && !created(e)));
    // All through the `gh` account: the list says how to sign in, as when it does not come.
    let no_account = not_made
        .iter()
        .all(|(_, e)| *e == ImportError::Read(HostError::Unavailable));
    if no_account && made.is_empty() {
        n.repos = Some(Repos::NoAccount);
        n.not_made.clear();
        return;
    }
    n.not_made = not_made;
    n.selected = first_markable(n);
}

/// Linked: all → closes and the page is requested again; otherwise it stays, as in `imported`.
pub fn linked(
    s: &mut State,
    tx: &mut Tx,
    seq: Seq,
    not_linked: Vec<(RepoRef, ImportError)>,
    unread: Vec<(RepoRef, HostError)>,
) {
    s.new_project_asks.remove(&seq);
    let tr = crate::i18n::T(s.lang);
    let Some(n) = s.new_project.as_mut().filter(|n| n.creating == Some(seq)) else {
        return;
    };
    n.creating = None;
    let (link, unlink) = n.changes();
    // Linked and not read: the link is done, so it is not among the failed ones.
    let bad: Vec<RepoRef> = not_linked
        .iter()
        .filter(|(_, e)| !matches!(e, ImportError::LinkedNotRead(_)))
        .map(|(r, _)| r.clone())
        .collect();
    let unread_n = unread.len() + not_linked.len() - bad.len();
    let count =
        |v: &[RepoRef], failed: bool| v.iter().filter(|r| bad.contains(r) == failed).count();
    tx.announce(
        tr.link_summary(
            [
                count(&link, false),
                count(&unlink, false),
                count(&link, true),
                count(&unlink, true),
            ],
            unread_n,
        ),
        rune::LiveRegion::Polite,
    );
    if not_linked.is_empty() && unread.is_empty() {
        close(s, tx);
        crate::screens::project::refresh(s);
        return;
    }
    // Something was linked: the project page shows the link right away.
    crate::screens::project::refresh(s);
    let Some(n) = &mut s.new_project else {
        return;
    };
    if let Some(Repos::Listed(rows)) = &mut n.repos {
        for row in rows.iter_mut() {
            if link.contains(&row.repo) && !bad.contains(&row.repo) {
                row.taken = Some(Taken::Here);
            }
            if unlink.contains(&row.repo) && !bad.contains(&row.repo) {
                row.taken = None;
            }
        }
        // Unlinked and outside the GitHub list: it disappears from the list.
        rows.retain(|r| !(r.gone && r.taken.is_none()));
    }
    // Marked: the ones linked now (those that worked and those that already were), and the ones
    // that failed to link.
    let here = n.here();
    n.marked
        .retain(|r| here.contains(r) || (bad.contains(r) && !unlink.contains(r)));
    n.not_made = not_linked;
    n.unread = unread;
    n.selected = first_markable(n);
}

/// «Criar projeto» finished well: the dialog closes and the project opens (the sidebar already has
/// it).
pub fn created(s: &mut State, tx: &mut Tx, seq: Seq) {
    s.new_project_asks.remove(&seq);
    let Some(n) = s.new_project.as_ref().filter(|n| n.creating == Some(seq)) else {
        return;
    };
    // As the database compares: ignoring case, with accents («acao» is not «ação»).
    let name = n.typed().to_lowercase();
    let id = s
        .chat
        .shell
        .projects
        .iter()
        .find(|p| p.name.to_lowercase() == name)
        .map(|p| p.id);
    s.new_project = None;
    match id {
        Some(id) => go(s, tx, Dest::Project(id)),
        None => tx.focus("field", false),
    }
}

/// A dialog request failed: the name says why (or the database did not answer), and the main button
/// becomes «Tentar de novo». Never in the typing field.
pub fn failed(s: &mut State, seq: Seq, e: JobError) {
    s.new_project_asks.remove(&seq);
    let Some(n) = &mut s.new_project else {
        return;
    };
    if n.repos == Some(Repos::Asking(seq)) {
        n.repos = Some(Repos::Broke);
        return;
    }
    if n.creating != Some(seq) {
        return;
    }
    n.creating = None;
    match e {
        JobError::Project(why) => n.name_error = Some(why),
        _ => n.broke = true,
    }
}

/// The keys with the dialog open (`nav::keys`, before everything): `Esc` closes, Enter on the name
/// and `Ctrl ↵` create, ← → switch mode, ↑ ↓ walk the list and Space marks. No key reaches the
/// screen below; the others go to the field with focus.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(n) = &mut s.new_project else {
        return false;
    };
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    let plain = !ctrl && !ev.mods.alt && !ev.mods.shift;
    let focused = tx.focused().map(str::to_owned);
    let on = |k: &str| focused.as_deref() == Some(k);
    match ev.key {
        Key::Escape if plain => {
            close(s, tx);
            true
        }
        Key::Enter if ctrl && !ev.mods.alt && !ev.mods.shift => {
            create(s);
            true
        }
        Key::Enter if plain && on(NAME) => {
            create(s);
            true
        }
        Key::Left | Key::Right if plain && on(WAYS) => {
            let way = if ev.key == Key::Left {
                Way::ByHand
            } else {
                Way::FromRepos
            };
            switch(s, tx, way);
            true
        }
        Key::Up | Key::Down if plain && on(FILTER) => {
            if let Some(i) = step(n, ev.key == Key::Down) {
                tx.scroll_into_view(row_key(i));
            }
            true
        }
        Key::Up | Key::Down | Key::PageUp | Key::PageDown if plain && on(FAILS) => {
            let down = matches!(ev.key, Key::Down | Key::PageDown);
            tx.scroll_page(FAILS, if down { 1 } else { -1 });
            true
        }
        Key::Text(ref t) if t == " " && plain && on(FILTER) => {
            let row = visible(n)
                .get(n.selected)
                .map(|r| r.repo.clone())
                .filter(|_| n.selected < SHOWN);
            if let Some(repo) = row {
                toggle(n, &repo);
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
