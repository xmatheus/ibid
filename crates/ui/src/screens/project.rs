//! The page of a project (and that of "Notas sem projeto"): what the worker read, the request in
//! progress, the note written on it, what the person opened and the row chosen by the keyboard.

use std::collections::{HashMap, HashSet};

use ibid_core::card::CardLine;
use ibid_core::fold::fold;
use ibid_core::host::ItemRef;
use ibid_core::ids::{ClaimId, EntityId, MessageId};
use ibid_core::model::ClaimKind;
use ibid_core::project_page::{
    PageGroup, PageWant, ProjectPage, SECTION_FIRST, SECTION_STEP, Section,
};
use ibid_core::usecases::{PageOrder, valid_name};
use rune::{Key, KeyEvent, Tx};

use crate::compose_text::note_text;
use crate::state::{Screen, State};
use crate::worker::{Job, Seq};

/// A row of the page that the arrows walk through.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowKey {
    /// The row of the notes tagged with the project that are still unorganised.
    Unorganized,
    Item(ClaimId),
    /// An issue or PR, open or closed this week.
    Host(ItemRef),
    /// The head of a group, which closes and opens it.
    Head(PageGroup),
    /// The head of a group of «Pendências».
    TodoHead(ibid_core::usecases::TodoGroup),
}

impl RowKey {
    /// The key of the row in the window tree.
    pub fn key(&self) -> String {
        match self {
            RowKey::Unorganized => "unorganized".into(),
            RowKey::Item(id) => format!("row-{}", id.0),
            RowKey::Host(at) => format!("issue-{at}"),
            RowKey::Head(g) => format!("section-{}-head-toggle", group_key(*g)),
            RowKey::TodoHead(g) => format!("todo-{}-head-toggle", super::todo::group_key(*g)),
        }
    }
}

/// The group in the keys of its pieces: `section-<group>-…`.
pub fn group_key(g: PageGroup) -> &'static str {
    match g {
        PageGroup::Kind(ClaimKind::Decision) => "decision",
        PageGroup::Kind(ClaimKind::Task) => "task",
        PageGroup::Kind(ClaimKind::Question) => "question",
        PageGroup::Kind(ClaimKind::Fact) => "fact",
        PageGroup::Kind(ClaimKind::Idea) => "idea",
        PageGroup::Host => "host",
    }
}

pub struct ProjectScreen {
    /// The project; `None` is "Notas sem projeto", which may not exist in the database yet.
    pub id: Option<EntityId>,
    /// The name as it is in the sidebar: the title before the page arrives.
    pub name: String,
    /// What the worker read; `None` before it arrives, or if the project no longer exists.
    pub page: Option<ProjectPage>,
    /// The page request still without an answer.
    pub asked: Option<Seq>,
    /// The page's last request failed: the database did not answer.
    pub failed: bool,
    /// Some answer arrived: without it (the request never left, the window closing), the page does
    /// not say that the project vanished nor that it is empty.
    pub answered: bool,
    /// The request of the last note written on this page, until it is stored.
    pub sending: Option<Seq>,
    /// The last note written on this page and stored: the `Ctrl Z` here only acts on it.
    pub sent_here: Option<MessageId>,
    /// The row chosen by the keyboard (or by the click): the chosen-row background.
    pub selected: Option<RowKey>,
    /// How many rows each section shows beyond the `SECTION_FIRST`.
    pub shown: HashMap<ClaimKind, usize>,
    /// «Por data»: how many rows show beyond the first `SECTION_STEP`.
    pub dated_shown: usize,
    /// The sections with what no longer holds open.
    pub past_open: HashSet<ClaimKind>,
    /// The open issue or PR with the items that cite it underneath.
    pub host_open: Option<ItemRef>,
    /// The issue or PR whose menu is open (the row's press).
    pub host_menu: Option<ItemRef>,
    /// «2 fecharam nesta semana» open.
    pub closed_open: bool,
    /// How the page lists its items: the person's choice (`Shell::page_order`) when the page
    /// opened, and what the person chose on it since.
    pub order: PageOrder,
    /// «Por data»: «N inativos» open (what no longer holds, below the dated rows).
    pub inactive_open: bool,
    /// The groups closed on this page: the person's choice for every project
    /// (`Shell::collapsed`) when the page opened, and what the person changed on it since.
    pub collapsed: HashSet<PageGroup>,
    /// The key to scroll into view on the next frame (`events::poll`): the page that opens at a
    /// place of its own.
    pub reveal: Option<String>,
    /// The page's arrows and Enter act now (the focus on a row, or nowhere): the key hint only
    /// shows that way. Checked every frame (`events::poll`).
    pub keys_act: bool,
    /// The head's menus, the name's field and the «Excluir projeto» dialog.
    pub head: crate::screens::project_head::Head,
    /// Rows of each open «não valem mais» beyond the first `SECTION_STEP`.
    pub past_shown: HashMap<ClaimKind, usize>,
    /// «Por data»: rows of «N inativos» beyond the first `SECTION_STEP`.
    pub inactive_shown: usize,
    /// Open issues and PRs beyond the first `SECTION_STEP`.
    pub host_shown: usize,
    /// Closed this week, beyond the first `SECTION_STEP`.
    pub closed_shown: usize,
    /// The item the next read shows wherever it is (`PageWant::reveal`): «ver» on a row not read.
    pub revealing: Option<ClaimId>,
    /// The note whose question shows its box on the page, to be answered here.
    pub answering: Option<MessageId>,
    /// `reveal` also takes the focus: the row a read revealed.
    pub reveal_focus: bool,
    /// Scenes and tests without a database: reads the page at once from the sample notes, for the
    /// request the worker would answer.
    #[cfg(any(test, feature = "scenes"))]
    pub source: Option<PageSource>,
}

impl ProjectScreen {
    /// The page of `id` (or of "Notas sem projeto"), still with nothing read.
    pub fn new(id: Option<EntityId>, name: String) -> Self {
        Self {
            id,
            name,
            page: None,
            asked: None,
            failed: false,
            answered: false,
            sending: None,
            sent_here: None,
            selected: None,
            shown: HashMap::new(),
            dated_shown: 0,
            past_open: HashSet::new(),
            host_open: None,
            host_menu: None,
            closed_open: false,
            inactive_open: false,
            order: PageOrder::ByKind,
            collapsed: HashSet::new(),
            reveal: None,
            keys_act: true,
            head: Default::default(),
            past_shown: HashMap::new(),
            inactive_shown: 0,
            host_shown: 0,
            closed_shown: 0,
            revealing: None,
            answering: None,
            reveal_focus: false,
            #[cfg(any(test, feature = "scenes"))]
            source: None,
        }
    }

    /// What the page shows: what the read builds rows for.
    pub fn want(&self) -> PageWant {
        PageWant {
            order: self.order,
            more: self.shown.clone(),
            past_open: self.past_open.clone(),
            past_more: self.past_shown.clone(),
            collapsed: self.collapsed.clone(),
            dated_more: self.dated_shown,
            inactive_open: self.inactive_open,
            inactive_more: self.inactive_shown,
            host_more: self.host_shown,
            closed_open: self.closed_open,
            closed_more: self.closed_shown,
            reveal: self.revealing,
        }
    }

    /// Asked, never answered: the head and the skeleton rows.
    pub fn loading(&self) -> bool {
        self.page.is_none() && !self.answered && !self.failed
    }

    /// «Por data»: how many of the `total` rows are showing.
    pub fn visible_dated(&self, total: usize) -> usize {
        (SECTION_STEP + self.dated_shown).min(total)
    }

    /// How many rows of section `kind`, out of `total`, are showing.
    pub fn visible(&self, kind: ClaimKind, total: usize) -> usize {
        (SECTION_FIRST + self.shown.get(&kind).copied().unwrap_or(0)).min(total)
    }

    /// How many rows of the open «não valem mais» of `kind` show at most.
    pub fn visible_past(&self, kind: ClaimKind) -> usize {
        SECTION_STEP + self.past_shown.get(&kind).copied().unwrap_or(0)
    }

    /// How many open issues and PRs show at most.
    pub fn visible_host(&self) -> usize {
        SECTION_STEP + self.host_shown
    }

    /// How many closed this week show at most, while open.
    pub fn visible_closed(&self) -> usize {
        SECTION_STEP + self.closed_shown
    }

    /// It is the "Notas sem projeto" page.
    pub fn inbox(&self) -> bool {
        self.id.is_none() || self.page.as_ref().is_some_and(|p| p.inbox)
    }

    /// The project no longer exists: the answer arrived without a page.
    pub fn gone(&self) -> bool {
        !self.inbox()
            && self.answered
            && self.page.is_none()
            && self.asked.is_none()
            && !self.failed
    }

    /// The name as it is stored: the page's, or the sidebar's before the page arrives.
    pub fn stored_name(&self) -> &str {
        self.page.as_ref().map_or(&self.name, |p| &p.project.name)
    }

    /// The note written on this page: with the project tag at the end, written as the core reads it
    /// (`#"água viva"`), unless it already tags the project. On "Notas sem projeto", as it came.
    pub fn tagged(&self, note: &str) -> String {
        let name = self.stored_name();
        // A tag that would not read the project (or the project that vanished) does not go in.
        if self.inbox() || self.gone() || name.is_empty() || !valid_name(name) {
            return note.to_owned();
        }
        let already = crate::view::composer::tagged_projects(note)
            .iter()
            .any(|n| fold(n) == fold(name));
        if already {
            return note.to_owned();
        }
        let label = format!("#{name}");
        let tag = note_text(&label, &[(0..label.len(), label.clone())]);
        let sep = if note.is_empty() || note.ends_with(char::is_whitespace) {
            ""
        } else {
            " "
        };
        format!("{note}{sep}{tag}")
    }
}

/// Reads a page of the sample notes for a request, as the worker would answer it.
#[cfg(any(test, feature = "scenes"))]
pub type PageSource = std::sync::Arc<dyn Fn(&PageWant) -> Option<ProjectPage>>;

/// What the section lists, in the core's order: the rows read.
pub fn listed(s: &Section) -> Vec<&CardLine> {
    s.listed.iter().collect()
}

/// The section is drawn: it has a row in some list.
pub fn drawn(s: &Section) -> bool {
    s.listed_n > 0 || s.past_n() > 0
}

/// What no longer holds in the section, as read: replaced, completed and undone, in that order.
pub fn past(s: &Section) -> impl Iterator<Item = &CardLine> {
    s.past.iter()
}

/// «Por data»: the rows read of every item the sections list, newest first.
pub fn dated(page: &ProjectPage) -> Vec<&CardLine> {
    page.dated.iter().collect()
}

/// «Por data»: the rows read of what no longer holds, newest first.
pub fn inactive(page: &ProjectPage) -> Vec<&CardLine> {
    page.inactive.iter().collect()
}

/// «Por tipo» or «Por data» on the open page, remembered for every project.
pub fn choose_order(s: &mut State, order: PageOrder) {
    let Screen::Project(p) = &mut s.screen else {
        return;
    };
    if p.order == order {
        return;
    }
    p.order = order;
    s.chat.shell.page_order = order;
    refresh(s);
    if let Some(w) = &s.worker
        && let Ok(seq) = w.send(Job::SavePageOrder(order))
    {
        s.chat.shell.layout_asked = Some(seq);
    }
}

/// How many rows «Mostrar mais» adds, with `hidden` hidden: all up to 50, otherwise 50.
pub fn more_step(hidden: usize) -> usize {
    hidden.min(SECTION_STEP)
}

/// Every row in view, top to bottom, the group heads among them: what ↑ and ↓ walk through. A
/// closed group gives only its head.
pub fn rows(p: &ProjectScreen) -> Vec<RowKey> {
    let Some(page) = &p.page else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if !page.unorganized.is_empty() {
        out.push(RowKey::Unorganized);
    }
    if p.order == PageOrder::ByDate {
        let d = dated(page);
        let n = p.visible_dated(page.listed_n()).min(d.len());
        out.extend(d[..n].iter().map(|l| RowKey::Item(l.claim.id)));
        if p.inactive_open {
            let n = (SECTION_STEP + p.inactive_shown).min(page.inactive.len());
            out.extend(page.inactive[..n].iter().map(|l| RowKey::Item(l.claim.id)));
        }
    }
    for s in page
        .sections
        .iter()
        .filter(|s| p.order == PageOrder::ByKind && drawn(s))
    {
        let g = PageGroup::Kind(s.kind);
        out.push(RowKey::Head(g));
        if p.collapsed.contains(&g) {
            continue;
        }
        let n = p.visible(s.kind, s.listed_n).min(s.listed.len());
        out.extend(s.listed[..n].iter().map(|l| RowKey::Item(l.claim.id)));
        if p.past_open.contains(&s.kind) {
            let n = p.visible_past(s.kind).min(s.past.len());
            out.extend(s.past[..n].iter().map(|l| RowKey::Item(l.claim.id)));
        }
    }
    if !page.repos.is_empty() {
        out.push(RowKey::Head(PageGroup::Host));
    }
    if !page.repos.is_empty() && !p.collapsed.contains(&PageGroup::Host) {
        let n = p.visible_host().min(page.host_items.len());
        out.extend(
            page.host_items[..n]
                .iter()
                .map(|h| RowKey::Host(h.item.at.clone())),
        );
        if p.closed_open {
            let n = p.visible_closed().min(page.recently_closed.len());
            out.extend(
                page.recently_closed[..n]
                    .iter()
                    .map(|i| RowKey::Host(i.at.clone())),
            );
        }
    }
    out
}

/// The row after (`down`) or before `from` in `rows`; without `from`, the first (or the last).
/// At the ends, it stays.
pub fn step(rows: &[RowKey], from: Option<&RowKey>, down: bool) -> Option<RowKey> {
    let last = rows.len().checked_sub(1)?;
    let at = from.and_then(|f| rows.iter().position(|r| r == f));
    let i = match (at, down) {
        (None, true) => 0,
        (None, false) => last,
        (Some(i), true) => (i + 1).min(last),
        (Some(i), false) => i.saturating_sub(1),
    };
    Some(rows[i].clone())
}

/// The rows in view and the chosen one, on a page that lists items (a project's or «Pendências»).
pub fn list_of(screen: &mut Screen) -> Option<(Vec<RowKey>, &mut Option<RowKey>)> {
    match screen {
        Screen::Project(p) => Some((rows(p), &mut p.selected)),
        Screen::Todo(p) => Some((super::todo::rows(p), &mut p.selected)),
        _ => None,
    }
}

/// Chooses row `row`: the chosen-row background, the focus on it and in view.
pub fn choose(selected: &mut Option<RowKey>, tx: &mut Tx, row: RowKey) {
    let key = row.key();
    *selected = Some(row);
    tx.focus(key.clone(), true);
    tx.scroll_into_view(key);
}

/// Closes (`closed`) or opens group `g` of the open page and remembers it for every project. The
/// chosen row of a group that closes gives way to its head.
pub fn set_collapsed(s: &mut State, g: PageGroup, closed: bool) {
    let Screen::Project(p) = &mut s.screen else {
        return;
    };
    let changed = if closed {
        p.collapsed.insert(g)
    } else {
        p.collapsed.remove(&g)
    };
    if closed && p.selected.as_ref().is_some_and(|r| !rows(p).contains(r)) {
        p.selected = Some(RowKey::Head(g));
    }
    let remembered = if closed {
        s.chat.shell.collapsed.insert(g)
    } else {
        s.chat.shell.collapsed.remove(&g)
    };
    if (changed || remembered)
        && let Some(w) = &s.worker
        && let Ok(seq) = w.send(Job::SaveCollapsed(g, closed))
    {
        s.chat.shell.layout_asked = Some(seq);
    }
    // A closed group had only its count read: opening it reads its rows.
    if changed && !closed {
        refresh(s);
    }
}

/// Opens or closes group `g` of the open page.
pub fn toggle(s: &mut State, g: PageGroup) {
    if let Screen::Project(p) = &s.screen {
        let closed = !p.collapsed.contains(&g);
        set_collapsed(s, g, closed);
    }
}

/// Chooses item `id` and shows its section up to it, if hidden: a closed group opens on this page;
/// one that no longer holds first opens the section's «Inativos». An item the page has not read
/// is asked of the worker (`PageWant::reveal`), which opens what shows it; the row is chosen when
/// that page lands.
pub fn reveal(s: &mut State, tx: &mut Tx, id: ClaimId) {
    let Screen::Project(p) = &mut s.screen else {
        return;
    };
    let Some(page) = &p.page else {
        return;
    };
    let mut found = false;
    if let Some(i) = page.dated.iter().position(|l| l.claim.id == id) {
        found = true;
        p.dated_shown = p.dated_shown.max((i + 1).saturating_sub(SECTION_STEP));
    }
    for sec in &page.sections {
        let listed = sec.listed.iter().position(|l| l.claim.id == id);
        let past = sec.past.iter().position(|l| l.claim.id == id);
        if listed.is_some() || past.is_some() {
            found = true;
            p.collapsed.remove(&PageGroup::Kind(sec.kind));
        }
        if let Some(i) = listed {
            let extra = (i + 1).saturating_sub(SECTION_FIRST);
            let shown = p.shown.entry(sec.kind).or_default();
            *shown = (*shown).max(extra);
        } else if past.is_some() {
            p.past_open.insert(sec.kind);
        }
    }
    if found {
        choose(&mut p.selected, tx, RowKey::Item(id));
    } else {
        p.revealing = Some(id);
        refresh(s);
    }
}

/// What row `row` does with Enter (`ctrl`: Ctrl Enter): the item is chosen and opens in the item
/// panel; the issue or PR shows the items that cite it, or, with Ctrl, opens in the browser; the
/// row of the unorganised notes leads to the chat, at the newest.
pub fn enter(s: &mut State, tx: &mut Tx, row: RowKey, ctrl: bool) {
    if matches!(s.screen, Screen::Todo(_)) {
        return super::todo::enter(s, tx, row);
    }
    let Screen::Project(p) = &mut s.screen else {
        return;
    };
    match row {
        RowKey::Item(id) if !ctrl => {
            let key = row.key();
            p.selected = Some(row);
            crate::screens::item::open(s, tx, id, &key);
        }
        RowKey::Host(at) if ctrl => {
            let url = p.page.as_ref().and_then(|page| {
                page.host_items
                    .iter()
                    .map(|h| &h.item)
                    .chain(&page.recently_closed)
                    .find(|i| i.at == at)
                    .map(|i| i.url.clone())
            });
            if let Some(url) = url.filter(|u| !u.is_empty()) {
                (s.open_url)(&url);
            }
        }
        RowKey::Host(at) => {
            p.host_menu = Some(at.clone());
            p.selected = Some(RowKey::Host(at));
        }
        RowKey::Unorganized if !ctrl => {
            let newest = p.page.as_ref().and_then(|page| page.unorganized.first());
            if let Some(m) = newest.map(|m| m.id) {
                crate::nav::go(s, tx, crate::nav::Dest::ChatAt(m));
            }
        }
        RowKey::Head(g) => {
            p.selected = Some(row);
            toggle(s, g);
        }
        RowKey::Item(_) | RowKey::Unorganized | RowKey::TodoHead(_) => {}
    }
}

/// «responder» on an item waiting for an answer: opens the question's box under it, or closes it.
pub fn toggle_answer(s: &mut State, tx: &mut Tx, msg: MessageId) {
    let answering = match &mut s.screen {
        Screen::Project(p) => &mut p.answering,
        Screen::Todo(p) => &mut p.answering,
        _ => return,
    };
    if *answering == Some(msg) {
        *answering = None;
        return;
    }
    *answering = Some(msg);
    let shell = &s.chat.shell;
    if let Some(q) = shell.questions.iter().find(|q| q.message == msg) {
        let to = crate::view::ask::first_control(&s.chat, q);
        tx.focus_when_shown(to, tx.focus_visible());
    }
}

/// Row `id` of the page is a task that can be completed.
pub fn open_task(p: &ProjectScreen, id: ClaimId) -> bool {
    let listed = p.page.iter().flat_map(|page| {
        page.sections
            .iter()
            .flat_map(|s| &s.listed)
            .chain(&page.dated)
    });
    listed.into_iter().any(|l| {
        l.claim.id == id
            && l.claim.kind == ibid_core::model::ClaimKind::Task
            && l.standing == ibid_core::state::Standing::Current
    })
}

/// ↑ ↓ and Enter on the page, with the focus on it and not in a field: the arrows walk `rows()`
/// (section to section) and put the row in view; Enter (and Ctrl Enter) acts on the focused row.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let c = &s.chat;
    let covered = c.shell.drawer
        || c.stream.menu.is_some()
        || c.stream.purge.is_some()
        || s.settings.model_menu.is_some()
        || s.projects.row_menu.is_some()
        || matches!(&s.screen, Screen::Project(p) if p.host_menu.is_some()
            || crate::screens::project_head::covers(p));
    let Screen::Project(p) = &mut s.screen else {
        return false;
    };
    // With the focus in a field (which is not a row), the keys go on to it: see `on_row`.
    if covered || ev.mods.alt || ev.mods.shift {
        return false;
    }
    let all = rows(p);
    let focused = tx.focused().map(str::to_owned);
    let on_row = focused
        .as_deref()
        .and_then(|k| all.iter().find(|r| r.key() == k))
        .cloned();
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    match ev.key {
        Key::Up | Key::Down if !ctrl => {
            // The focus on a control of the page (a link), not on a row: the key goes on to it.
            if focused.is_some() && on_row.is_none() {
                return false;
            }
            let from = on_row.or_else(|| p.selected.clone());
            match step(&all, from.as_ref(), ev.key == Key::Down) {
                Some(next) => {
                    choose(&mut p.selected, tx, next);
                    true
                }
                None => false,
            }
        }
        Key::Enter => match on_row {
            Some(row) => {
                enter(s, tx, row, ctrl);
                true
            }
            None => false,
        },
        // On an open task: Space completes it.
        Key::Text(ref k) if k == " " && !ctrl => match on_row {
            Some(RowKey::Item(id)) if open_task(p, id) => {
                crate::screens::complete::complete(s, id);
                true
            }
            _ => false,
        },
        // On a head: ← closes the group, → opens it.
        Key::Left | Key::Right if !ctrl => match on_row {
            Some(RowKey::Head(g)) => {
                set_collapsed(s, g, ev.key == Key::Left);
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// The page that the open project screen shows, if that is the screen.
fn open(s: &mut State) -> Option<&mut ProjectScreen> {
    match &mut s.screen {
        Screen::Project(p) => Some(p),
        _ => None,
    }
}

/// The answer to request `seq`: it only goes in if it is the last request of the open page; that
/// of another project, or of an older request, is set aside.
pub fn landed(s: &mut State, seq: Seq, page: Option<ProjectPage>) {
    if let Some(p) = open(s) {
        land(p, seq, page);
    }
}

fn land(p: &mut ProjectScreen, seq: Seq, page: Option<ProjectPage>) {
    if p.asked != Some(seq) {
        return;
    }
    // What the read opened to show an item, the page opens too, and the row is chosen.
    if let Some(w) = page.as_ref().map(|page| &page.want)
        && w.reveal.is_some()
        && w.reveal == p.revealing
        && let Some(id) = w.reveal
    {
        p.shown = w.more.clone();
        p.past_open = w.past_open.clone();
        p.past_shown = w.past_more.clone();
        p.collapsed = w.collapsed.clone();
        p.dated_shown = w.dated_more;
        let row = RowKey::Item(id);
        p.reveal = Some(row.key());
        p.reveal_focus = true;
        p.selected = Some(row);
    }
    p.revealing = None;
    p.page = page;
    // The menu of an item that is no longer in the list closes with it.
    if let (Some(at), Some(page)) = (&p.host_menu, &p.page)
        && crate::view::project::issue_menu::find(page, at).is_none()
    {
        p.host_menu = None;
    }
    p.asked = None;
    p.failed = false;
    p.answered = true;
}

/// Request `seq` failed; says whether it was the open page's.
pub fn failed(s: &mut State, seq: Seq) -> bool {
    match open(s).filter(|p| p.asked == Some(seq)) {
        Some(p) => {
            p.asked = None;
            p.failed = true;
            true
        }
        None => false,
    }
}

/// Asks for the page again (on opening, on «Tentar de novo» and when the sidebar changes);
/// without a worker (scenes), nothing.
pub fn refresh(s: &mut State) {
    let State {
        screen,
        worker,
        page_asks,
        ..
    } = s;
    let Screen::Project(p) = screen else {
        return;
    };
    let want = p.want();
    let job = match p.id {
        Some(id) => Job::Project(id, want.clone()),
        None => Job::Inbox(want.clone()),
    };
    let seq = worker.as_ref().and_then(|w| w.send(job).ok());
    // Scenes and tests over sample notes: the page is read at once, as the worker would answer.
    #[cfg(any(test, feature = "scenes"))]
    if let Some(read) = p.source.clone() {
        let seq = seq.unwrap_or_default();
        p.asked = Some(seq);
        land(p, seq, read(&want));
        return;
    }
    if let Some(seq) = seq {
        p.asked = Some(seq);
        p.failed = false;
        page_asks.insert(seq);
    }
}

/// The note of request `seq` was stored as `id`: if written on this page, it is `Ctrl Z`'s.
pub fn captured(s: &mut State, seq: Seq, id: MessageId) {
    if let Some(p) = open(s).filter(|p| p.sending == Some(seq)) {
        p.sending = None;
        p.sent_here = Some(id);
    }
}

/// Request `seq` of the note written on this page failed.
pub fn not_captured(s: &mut State, seq: Seq) {
    if let Some(p) = open(s).filter(|p| p.sending == Some(seq)) {
        p.sending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::ProjectScreen;

    fn on(name: &str) -> ProjectScreen {
        let id = ibid_core::ids::EntityId::new(chrono::Utc::now());
        ProjectScreen::new(Some(id), name.into())
    }

    #[test]
    fn a_note_written_on_a_page_gets_the_tag_once() {
        let p = on("água viva");
        assert_eq!(
            p.tagged("rever a migração"),
            r#"rever a migração #"água viva""#
        );
        assert_eq!(
            p.tagged("rever a migração\n"),
            "rever a migração\n#\"água viva\""
        );
        assert_eq!(
            p.tagged(r#"ação do #"Água Viva" amanhã"#),
            r#"ação do #"Água Viva" amanhã"#,
            "already tags the project"
        );
        assert_eq!(
            on("notas").tagged("não é só trocar"),
            "não é só trocar #notas"
        );
        assert_eq!(
            on("notas").tagged("#notas não é só trocar"),
            "#notas não é só trocar"
        );
        // Without a name that a tag reads, or the project that no longer exists: no tag.
        assert_eq!(on("").tagged("migração"), "migração");
        assert_eq!(on("#notas").tagged("migração"), "migração");
        let mut gone = on("notas");
        gone.answered = true;
        assert_eq!(gone.tagged("migração"), "migração", "no longer exists");
        let inbox = ProjectScreen::new(None, String::new());
        assert_eq!(
            inbox.tagged("migração"),
            "migração",
            "Notas sem projeto: as it came"
        );
    }

    use super::{RowKey, listed, past, rows, step};
    use ibid_core::model::ClaimKind;
    use ibid_core::project_page::{PageGroup, SECTION_STEP};

    /// The page of `projeto/01` as the worker reads it.
    fn board() -> ProjectScreen {
        let (notes, id) = crate::sample::project_01();
        let mut p = ProjectScreen::new(Some(id), crate::sample::SITE.into());
        crate::sample::attach(&mut p, &notes, id);
        p
    }

    /// The page read again for what it now shows, as a «Mostrar mais» or an opened list asks.
    fn read(p: &mut ProjectScreen) {
        let source = p.source.clone().expect("the sample notes");
        p.page = source(&p.want());
    }

    fn section(p: &ProjectScreen, k: ClaimKind) -> &ibid_core::project_page::Section {
        let page = p.page.as_ref().unwrap();
        page.sections.iter().find(|s| s.kind == k).unwrap()
    }

    /// The board numbers come from the sample notes, through the core.
    #[test]
    fn the_sample_page_has_the_numbers_of_the_board() {
        let p = board();
        let count = |k| {
            let s = section(&p, k);
            (s.listed_n, s.replaced_n, s.concluded_n, s.undone_n)
        };
        assert_eq!(count(ClaimKind::Decision), (9, 3, 0, 0));
        assert_eq!(count(ClaimKind::Task), (14, 0, 9, 1));
        assert_eq!(count(ClaimKind::Question), (5, 0, 0, 0));
        assert_eq!(count(ClaimKind::Fact), (7, 2, 0, 0));
        assert_eq!(count(ClaimKind::Idea), (2, 0, 0, 0));
        let mut p = p;
        p.shown.insert(ClaimKind::Decision, SECTION_STEP);
        read(&mut p);
        let waiting = listed(section(&p, ClaimKind::Decision))
            .iter()
            .filter(|l| matches!(l.standing, ibid_core::state::Standing::Pending(_)))
            .count();
        assert_eq!(waiting, 1);
        let page = p.page.as_ref().unwrap();
        assert_eq!(page.host_items.len(), 6);
        assert_eq!(page.closed_n, 2);
        assert_eq!(page.unorganized.len(), 1);
        assert_eq!(
            page.stale.len(),
            1,
            "PR #43 came in after the task that cites it"
        );
        assert_eq!(page.repos.len(), 2);
    }

    #[test]
    fn by_date_the_rows_are_every_item_newest_first_then_the_inactive_ones_when_open() {
        let mut p = board();
        p.order = ibid_core::usecases::PageOrder::ByDate;
        read(&mut p);
        let r = rows(&p);
        assert_eq!(r[0], RowKey::Unorganized);
        // 37 listed items (no heads, no «Mostrar mais»), then the six issues and PRs after the
        // host head.
        assert_eq!(r.len(), 1 + 37 + 1 + 6);
        let page = p.page.as_ref().unwrap();
        let at = |k: &RowKey| match k {
            RowKey::Item(id) => {
                page.dated
                    .iter()
                    .find(|l| l.claim.id == *id)
                    .unwrap()
                    .claim
                    .created_at
            }
            other => panic!("not an item: {other:?}"),
        };
        let dates: Vec<_> = r[1..38].iter().map(at).collect();
        assert!(dates.windows(2).all(|w| w[0] >= w[1]), "newest first");
        assert_eq!(r[38], RowKey::Head(PageGroup::Host));
        p.inactive_open = true;
        read(&mut p);
        assert_eq!(
            rows(&p).len(),
            r.len() + 3 + 9 + 1 + 2,
            "replaced, completed, undone"
        );
    }

    #[test]
    fn rows_go_from_the_unorganized_note_through_each_head_and_section_to_the_issues() {
        let p = board();
        let r = rows(&p);
        assert_eq!(r[0], RowKey::Unorganized);
        assert_eq!(r[1], RowKey::Head(PageGroup::Kind(ClaimKind::Decision)));
        // A head per group, four rows of each section with more than four, all of the others, and
        // the six issues and PRs.
        assert_eq!(r.len(), 1 + 6 + 4 + 4 + 4 + 4 + 2 + 6);
        let first_task = listed(section(&p, ClaimKind::Task))[0].claim.id;
        assert_eq!(r[6], RowKey::Head(PageGroup::Kind(ClaimKind::Task)));
        assert_eq!(r[7], RowKey::Item(first_task));
        assert_eq!(r[r.len() - 7], RowKey::Head(PageGroup::Host));
        assert!(matches!(r[r.len() - 6], RowKey::Host(_)));
        // ↓ on the last decision in view goes to the tasks' head, then to the first task.
        assert_eq!(step(&r, Some(&r[5]), true), Some(r[6].clone()));
        assert_eq!(step(&r, Some(&r[6]), true), Some(RowKey::Item(first_task)));
        assert_eq!(step(&r, None, true), Some(RowKey::Unorganized));
    }

    #[test]
    fn a_closed_group_keeps_only_its_head_in_the_rows() {
        let mut p = board();
        let before = rows(&p);
        p.collapsed.insert(PageGroup::Kind(ClaimKind::Decision));
        p.collapsed.insert(PageGroup::Host);
        let closed = rows(&p);
        assert_eq!(closed.len(), before.len() - 4 - 6);
        assert_eq!(closed[..2], before[..2], "the decisions' head stays");
        assert_eq!(closed[2], RowKey::Head(PageGroup::Kind(ClaimKind::Task)));
        assert_eq!(closed.last(), Some(&RowKey::Head(PageGroup::Host)));
    }

    #[test]
    fn more_and_past_extend_the_rows_in_place() {
        let mut p = board();
        let before = rows(&p);
        p.shown.insert(ClaimKind::Decision, SECTION_STEP);
        read(&mut p);
        let more = rows(&p);
        assert_eq!(more.len(), before.len() + 5, "the nine decisions");
        assert_eq!(more[..6], before[..6]);
        assert_eq!(more[11..], before[6..], "the tasks right after");
        p.past_open.insert(ClaimKind::Decision);
        read(&mut p);
        let with_past = rows(&p);
        let replaced: Vec<RowKey> = past(section(&p, ClaimKind::Decision))
            .map(|l| RowKey::Item(l.claim.id))
            .collect();
        assert_eq!(with_past[11..14], replaced[..], "under the ones that hold");
        assert_eq!(with_past[14..], before[6..]);
        p.closed_open = true;
        read(&mut p);
        assert_eq!(rows(&p).len(), with_past.len() + 2);
    }
}
