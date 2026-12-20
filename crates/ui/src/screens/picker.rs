//! «escolher projeto» / «Mover» (board `chat/09`): the project list that moves an item, opened
//! from a result card (and, later, from the item panel). The filter has the focus; ↑ ↓ choose,
//! Enter moves, Esc closes (or goes back to the first step). After moving, «Desfazer» stays 8 s.

use ibid_core::card::CardLine;
use ibid_core::ids::{ClaimId, EntityId, MessageId};
use ibid_core::model::INBOX_NAME;
use ibid_core::palette::matches;
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::i18n::T;
use crate::state::{Shell, State};
use crate::worker::{Job, MoveTo, Seq};

/// The list opened over an item.
pub struct Picker {
    pub claim: ClaimId,
    /// The item's message: the move request is its (one at a time, and the error appears under it).
    pub message: MessageId,
    /// The key of the element the list hangs from (the row's link), which gets the focus back.
    pub anchor: String,
    pub step: Step,
    pub filter: TextEdit,
    pub selected: usize,
    /// The move request sent and still without an answer: another Enter does not send it again.
    pub asked: Option<Seq>,
    /// The projects the item is in, in its order (the reserved one as `INBOX_NAME`).
    pub places: Vec<(EntityId, String)>,
}

pub enum Step {
    /// The item is in more than one project: which one it leaves.
    From { choices: Vec<(EntityId, String)> },
    /// Where it goes, leaving `from`.
    To { from: (EntityId, String) },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// "Notas sem projeto". The window does not know the id of the reserved project: the worker
    /// finds it.
    Inbox { here: bool },
    Project {
        id: EntityId,
        name: String,
        /// The item is already in it: it appears, but cannot be chosen.
        here: bool,
    },
    /// Nothing matches the filter: creates the project with this name and moves the item to it.
    Create(String),
}

impl Row {
    /// Can be chosen (it is not where the item already is).
    pub fn open(&self) -> bool {
        !matches!(
            self,
            Row::Inbox { here: true } | Row::Project { here: true, .. }
        )
    }
}

/// The time of the «Desfazer» after moving or completing, in seconds of the frame clock.
pub const UNDO_FOR: f64 = 8.0;

/// The 8 s after moving or completing: what «Desfazer» takes back.
#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
    pub was: ClaimId,
    pub now: ClaimId,
    /// Until when (frame clock) the button stays.
    pub until: f64,
    pub what: Took,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Took {
    Move,
    Completion,
    /// The text rewritten in the item panel.
    Edit,
    /// «Excluir» in the item panel (`was` and `now` are the item).
    Delete,
}

/// What the flow's cards know about the list: the 8 s «Desfazer» and whether it is open (open,
/// `Ctrl Z` does not act on the cards and the footer button does not show the shortcut).
#[derive(Debug, Clone, Copy, Default)]
pub struct OnCards<'a> {
    pub moved: Option<&'a Moved>,
    pub open: bool,
}

/// The key of the «escolher projeto» / «Mover» link of the item's row.
pub fn link_key(claim: ClaimId, message: MessageId) -> String {
    format!("move-{}-{}", claim.0, message.0)
}

/// The key of the «Desfazer» that takes the link's place after moving.
pub fn undo_key(claim: ClaimId, message: MessageId) -> String {
    format!("move-undo-{}-{}", claim.0, message.0)
}

/// The list over the row's item, or nothing if the item is in no project.
pub fn new(line: &CardLine, anchor: &str) -> Option<Picker> {
    let places: Vec<(EntityId, String)> = line
        .project_ids
        .iter()
        .copied()
        .zip(line.projects.iter().cloned())
        .collect();
    let step = match places.as_slice() {
        [] => return None,
        [one] => Step::To { from: one.clone() },
        _ => Step::From {
            choices: places.clone(),
        },
    };
    Some(Picker {
        claim: line.claim.id,
        message: line.claim.message,
        anchor: anchor.to_owned(),
        step,
        filter: TextEdit::new(""),
        selected: 0,
        asked: None,
        places,
    })
}

/// Opens the list over the row's item, hanging from `anchor`, with the focus on the filter (or on
/// the list, in the step of choosing which project it leaves).
pub fn open(s: &mut State, tx: &mut Tx, line: &CardLine, anchor: &str) {
    let Some(mut p) = new(line, anchor) else {
        return;
    };
    p.selected = first_open(&rows(&p, &s.chat.shell, &T(s.lang)));
    focus(tx, &p);
    s.picker = Some(p);
}

fn focus(tx: &mut Tx, p: &Picker) {
    match p.step {
        Step::From { .. } => tx.focus_when_shown("picker", false),
        Step::To { .. } => tx.focus_when_shown("picker-filter", false),
    }
}

/// The rows of the list. In the first step, the projects the item is in. In the second,
/// "Notas sem projeto" and the projects by name (without the one it leaves, when the item is in
/// more than one), filtered by the start of any word, case- and accent-insensitive; with nothing
/// that matches, only «Criar o projeto».
pub fn rows(p: &Picker, shell: &Shell, tr: &T) -> Vec<Row> {
    let from = match &p.step {
        Step::From { choices } => {
            return choices
                .iter()
                .map(|(id, name)| Row::Project {
                    id: *id,
                    name: name.clone(),
                    here: false,
                })
                .collect();
        }
        Step::To { from } => from,
    };
    let query = p.filter.text.trim();
    let keep = |shown: &str| query.is_empty() || matches(shown, query);
    let mut out = Vec::new();
    let two = p.places.len() > 1;
    // Leaving one of two projects, the item stays in the other: «Notas sem projeto» does not fit.
    if !two && keep(tr.inbox()) {
        out.push(Row::Inbox {
            here: p.places.iter().any(|(_, n)| n == INBOX_NAME),
        });
    }
    for r in &shell.projects {
        if two && r.id == from.0 {
            continue;
        }
        if keep(&r.name) {
            out.push(Row::Project {
                id: r.id,
                name: r.name.clone(),
                here: p.places.iter().any(|(id, _)| *id == r.id),
            });
        }
    }
    // The name of a project that already exists (even the one it leaves) is not created: the core
    // would refuse.
    let taken = shell
        .projects
        .iter()
        .any(|r| ibid_core::fold::fold(&r.name) == ibid_core::fold::fold(query));
    if out.is_empty() && !query.is_empty() && !taken {
        out.push(Row::Create(query.to_owned()));
    }
    out
}

/// The first row that can be chosen (0 if none).
pub fn first_open(rows: &[Row]) -> usize {
    rows.iter().position(Row::open).unwrap_or(0)
}

/// The next row that can be chosen, downwards or upwards, wrapping around.
fn step(rows: &[Row], from: usize, down: bool) -> usize {
    let n = rows.len();
    (1..=n)
        .map(|i| {
            if down {
                (from + i) % n
            } else {
                (from + n - i % n) % n
            }
        })
        .find(|&i| rows[i].open())
        .unwrap_or(from)
}

/// The keys with the list open (`nav::keys`, before everything): none reaches the page behind it.
/// ↑ ↓ choose, Enter moves (or goes on), Esc goes back or closes; the rest goes to the filter.
pub fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(p) = &mut s.picker else {
        return false;
    };
    if ev.mods.ctrl || ev.mods.alt || ev.mods.cmd {
        // `Ctrl Z` undoes what was typed in the filter, never a card.
        return false;
    }
    let all = rows(p, &s.chat.shell, &T(s.lang));
    match ev.key {
        Key::Escape => escape(s, tx),
        Key::Up | Key::Down if !all.is_empty() => {
            p.selected = step(&all, p.selected.min(all.len() - 1), ev.key == Key::Down);
            tx.scroll_into_view(format!("picker-opt-{}", p.selected));
            true
        }
        Key::Enter => {
            let i = p.selected;
            choose(s, tx, i);
            true
        }
        _ => false,
    }
}

/// Esc: from the second step of an item in two projects, goes back to the first; otherwise closes
/// and returns the focus to the link.
pub fn escape(s: &mut State, tx: &mut Tx) -> bool {
    let Some(p) = &mut s.picker else {
        return false;
    };
    match &p.step {
        Step::To { from } if p.places.len() > 1 => {
            p.selected = p.places.iter().position(|c| c.0 == from.0).unwrap_or(0);
            p.step = Step::From {
                choices: p.places.clone(),
            };
            p.filter = TextEdit::new("");
            focus(tx, p);
        }
        _ => close(s, tx),
    }
    true
}

/// Closes the list; the focus goes back to the link it opened from.
pub fn close(s: &mut State, tx: &mut Tx) {
    if let Some(p) = s.picker.take() {
        tx.focus(p.anchor, true);
    }
}

/// The filter changed: the first remaining row becomes the chosen one.
pub fn filtered(s: &mut State) {
    let tr = T(s.lang);
    if let Some(p) = &mut s.picker {
        p.selected = first_open(&rows(p, &s.chat.shell, &tr));
    }
}

/// Chooses row `i`: in the first step, goes on to the second; in the second, asks for the move
/// (just once, while there is no answer).
pub fn choose(s: &mut State, tx: &mut Tx, i: usize) {
    let tr = T(s.lang);
    let Some(p) = &mut s.picker else {
        return;
    };
    if p.asked.is_some() {
        return;
    }
    let all = rows(p, &s.chat.shell, &tr);
    let Some(row) = all.get(i).filter(|r| r.open()).cloned() else {
        return;
    };
    p.selected = i;
    let from = match &p.step {
        Step::From { .. } => {
            if let Row::Project { id, name, .. } = row {
                p.step = Step::To { from: (id, name) };
                p.filter = TextEdit::new("");
                p.selected = first_open(&rows(p, &s.chat.shell, &tr));
                focus(tx, p);
            }
            return;
        }
        Step::To { from } => from.0,
    };
    let to = match row {
        Row::Inbox { .. } => MoveTo::Inbox,
        Row::Project { id, .. } => MoveTo::Project(id),
        Row::Create(name) => MoveTo::New(name),
    };
    let (message, job) = (
        p.message,
        Job::Move {
            claim: p.claim,
            from,
            to,
        },
    );
    if crate::view::message::act(s, message, job.clone()) {
        let seq = s
            .chat
            .stream
            .acting
            .iter()
            .find(|(_, (m, j))| *m == message && *j == job)
            .map(|(seq, _)| *seq);
        if let Some(p) = &mut s.picker {
            p.asked = seq;
        }
    }
}

/// The worker moved the item: «Desfazer» for 8 s in the link's place, the list closes and the
/// focus goes to the «Desfazer». An answer to a request that no longer holds (the message left)
/// goes away.
pub fn moved(s: &mut State, tx: &mut Tx, seq: Seq, was: ClaimId, now: ClaimId) {
    let Some((message, job)) = s.chat.stream.acting.get(&seq) else {
        return;
    };
    let message = *message;
    let tr = T(s.lang);
    if let Job::Move { to, .. } = job {
        let name = match to {
            MoveTo::Inbox => Some(tr.inbox().to_owned()),
            MoveTo::New(name) => Some(name.trim().to_owned()),
            MoveTo::Project(id) => s
                .chat
                .shell
                .projects
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.name.clone()),
        };
        if let Some(name) = name {
            tx.announce(tr.moved_to(&name), rune::LiveRegion::Polite);
        }
    }
    s.moved = Some(Moved {
        was,
        now,
        until: tx.clock() + UNDO_FOR,
        what: Took::Move,
    });
    s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
    if s.picker.as_ref().is_some_and(|p| p.asked == Some(seq)) {
        s.picker = None;
        tx.focus_when_shown(undo_key(now, message), true);
    }
}

/// The move request answered (finished or failed): the list that was waiting for it closes.
pub fn answered(s: &mut State, tx: &mut Tx, seq: Seq) {
    if s.picker.as_ref().is_some_and(|p| p.asked == Some(seq)) {
        close(s, tx);
    }
}

/// On every frame: after the 8 s, the «Desfazer» goes and the link returns. Says whether it changed
/// and how much is left.
pub fn tick(moved: &mut Option<Moved>, t: f64) -> (bool, Option<f64>) {
    match moved {
        Some(m) if t >= m.until => {
            *moved = None;
            (true, None)
        }
        Some(m) => (false, Some(m.until - t)),
        None => (false, None),
    }
}

/// «Desfazer» after moving: retracts the moved copy. The button stays (disabled) until the answer.
pub fn undo(s: &mut State, message: MessageId, now: ClaimId) {
    crate::view::message::act(s, message, Job::UndoItem(now));
}

/// A request of the item's row failed: the screen reader hears the same as the row says.
pub fn failed(s: &State, tx: &mut Tx, seq: Seq, e: &crate::worker::JobError) {
    let Some((_, job)) = s.chat.stream.acting.get(&seq) else {
        return;
    };
    let tr = T(s.lang);
    let (what, why) = match job {
        Job::Move { .. } => crate::view::picker::not_moved(&s.chat, job, e, &tr),
        _ => return,
    };
    tx.announce(tr.failed_because(what, &why), rune::LiveRegion::Polite);
}

/// The 8 s «Desfazer» answered (succeeded or not): the button goes; if not, the row says why.
pub fn undo_answered(s: &mut State, seq: Seq) {
    let Some((_, Job::UndoItem(now))) = s.chat.stream.acting.get(&seq) else {
        return;
    };
    if s.moved.as_ref().is_some_and(|m| m.now == *now) {
        s.moved = None;
    }
}

/// «Tentar de novo» of a move that failed, to the same destination. If the project of «Criar»
/// was already created (the move is what failed), it goes to it, without creating again.
pub fn retry(s: &mut State, message: MessageId, job: &Job) {
    let job =
        match job {
            Job::Move {
                claim,
                from,
                to: MoveTo::New(name),
            } => {
                let made =
                    s.chat.shell.projects.iter().find(|p| {
                        ibid_core::fold::fold(&p.name) == ibid_core::fold::fold(name.trim())
                    });
                match made {
                    Some(p) => Job::Move {
                        claim: *claim,
                        from: *from,
                        to: MoveTo::Project(p.id),
                    },
                    None => job.clone(),
                }
            }
            _ => job.clone(),
        };
    crate::view::message::act(s, message, job);
}

#[cfg(test)]
mod tests {
    use ibid_core::card::CardLine;
    use ibid_core::model::INBOX_NAME;

    use super::{Picker, Row, Step, first_open, new, rows};
    use crate::i18n::{Lang, T};
    use crate::sample::{Notes, item, project_id, reply};
    use crate::state::Chat;

    /// The first row of card `id` of the notes.
    fn line_of(chat: &Chat, text: &str) -> CardLine {
        chat.stream
            .cards
            .iter()
            .flat_map(|c| &c.lines)
            .find(|l| l.claim.text == text)
            .unwrap_or_else(|| panic!("no item {text}"))
            .clone()
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                Row::Inbox { here } => {
                    format!("Notas sem projeto{}", if *here { " *" } else { "" })
                }
                Row::Project { name, here, .. } => {
                    format!("{name}{}", if *here { " *" } else { "" })
                }
                Row::Create(q) => format!("+{q}"),
            })
            .collect()
    }

    fn notes() -> Notes {
        let n = Notes::new();
        for p in [
            "notas",
            "api",
            "site-institucional-da-cooperativa-2027",
            "site-antigo-wordpress",
            "água viva",
        ] {
            n.project(p);
        }
        n.note(
            "lembrar de renovar o domínio",
            Some(Ok(reply(
                &[item("task", "Renovar o domínio", &[])],
                &[],
                None,
            ))),
        );
        n.note(
            "#api trocar a auth",
            Some(Ok(reply(
                &[item("decision", "Auth por device flow", &["api"])],
                &[],
                None,
            ))),
        );
        n.note(
            "#notas e #api: gh nos dois",
            Some(Ok(reply(
                &[item(
                    "decision",
                    "Autenticação via gh CLI",
                    &["notas", "api"],
                )],
                &[],
                None,
            ))),
        );
        n
    }

    fn picker(chat: &Chat, text: &str) -> Picker {
        new(&line_of(chat, text), "anchor").unwrap()
    }

    fn typed(mut p: Picker, q: &str) -> Picker {
        p.filter = rune::TextEdit::new(q);
        p
    }

    #[test]
    fn the_inbox_comes_first_and_the_project_it_is_in_is_marked_and_skipped() {
        let n = notes();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let p = picker(&chat, "Renovar o domínio");
        assert!(matches!(&p.step, Step::To { from } if from.1 == INBOX_NAME));
        let all = rows(&p, &chat.shell, &tr);
        assert_eq!(
            names(&all),
            [
                "Notas sem projeto *",
                "água viva",
                "api",
                "notas",
                "site-antigo-wordpress",
                "site-institucional-da-cooperativa-2027"
            ]
        );
        assert_eq!(first_open(&all), 1, "the first that can be chosen");
        let p = picker(&chat, "Auth por device flow");
        let all = rows(&p, &chat.shell, &tr);
        assert_eq!(names(&all)[2], "api *");
        assert_eq!(first_open(&all), 0, "Notas sem projeto can be chosen");
    }

    #[test]
    fn typing_filters_by_the_start_of_any_word_without_case_or_accents() {
        let n = notes();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let base = || picker(&chat, "Auth por device flow");
        assert_eq!(
            names(&rows(&typed(base(), "site"), &chat.shell, &tr)),
            [
                "site-antigo-wordpress",
                "site-institucional-da-cooperativa-2027"
            ]
        );
        assert_eq!(
            names(&rows(&typed(base(), "AGUA"), &chat.shell, &tr)),
            ["água viva"]
        );
        assert_eq!(
            names(&rows(&typed(base(), "viva"), &chat.shell, &tr)),
            ["água viva"],
            "the start of any word"
        );
        assert_eq!(
            names(&rows(&typed(base(), "sem proj"), &chat.shell, &tr)),
            ["Notas sem projeto"]
        );
        assert_eq!(
            rows(&typed(base(), " relat "), &chat.shell, &tr),
            [Row::Create("relat".into())]
        );
        assert!(
            names(&rows(&typed(base(), "ite"), &chat.shell, &tr))
                .iter()
                .all(|r| r.starts_with('+')),
            "the middle of a word does not match"
        );
    }

    #[test]
    fn an_item_in_two_projects_first_asks_which_it_leaves_then_marks_the_other() {
        let n = notes();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let mut p = picker(&chat, "Autenticação via gh CLI");
        assert!(matches!(p.step, Step::From { .. }));
        assert_eq!(names(&rows(&p, &chat.shell, &tr)), ["notas", "api"]);
        let api = project_id(&n, "api");
        p.step = Step::To {
            from: (api, "api".into()),
        };
        let all = rows(&p, &chat.shell, &tr);
        assert_eq!(
            names(&all),
            [
                "água viva",
                "notas *",
                "site-antigo-wordpress",
                "site-institucional-da-cooperativa-2027"
            ],
            "no api (it leaves it) and no Notas sem projeto (board 09); notas is already there"
        );
        // Finding 4: the name of a project that exists (even the one it leaves) does not become
        // «Criar».
        for q in ["api", "API", "Notas"] {
            assert!(
                !rows(
                    &typed(
                        new(&line_of(&chat, "Autenticação via gh CLI"), "a")
                            .map(|mut p| {
                                p.step = Step::To {
                                    from: (api, "api".into()),
                                };
                                p
                            })
                            .unwrap(),
                        q
                    ),
                    &chat.shell,
                    &tr
                )
                .iter()
                .any(|r| matches!(r, Row::Create(_))),
                "sem «Criar o projeto «{q}»»"
            );
        }
        let one = picker(&chat, "Auth por device flow");
        assert_eq!(
            names(&rows(&typed(one, "água VIVA"), &chat.shell, &tr)),
            ["água viva"]
        );
    }

    /// Finding 5: the item in a project merged into another: what is left shows «está aqui».
    #[test]
    fn a_merged_project_marks_its_survivor_as_here() {
        let n = notes();
        let api = project_id(&n, "api");
        n.project("velho");
        let velho = project_id(&n, "velho");
        n.note(
            "#velho a reunião é na sexta",
            Some(Ok(reply(
                &[item("fact", "A reunião é na sexta", &["velho"])],
                &[],
                None,
            ))),
        );
        pollster::block_on(ibid_core::usecases::merge(n.store(), n.clock(), velho, api)).unwrap();
        let chat = n.chat();
        let tr = T(Lang::Pt);
        let all = rows(&picker(&chat, "A reunião é na sexta"), &chat.shell, &tr);
        assert!(
            names(&all).contains(&"api *".to_owned()),
            "{:?}",
            names(&all)
        );
    }
}
