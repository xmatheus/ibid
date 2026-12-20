//! A project's page: the five sections by kind, with what is current and what no longer is
//! separated, the repositories, the issues and PRs, and the notes left unstructured.

use crate::card::CardLine;
use crate::host::{HostItem, RepoRef};
use crate::ids::ClaimId;
use crate::item_page::copied_away;
use crate::model::{ClaimKind, Entity, Message};
use crate::project_view::HostItemView;
use crate::state::Standing;
use chrono::{DateTime, Utc};
use std::cmp::Reverse;

/// A group of the project page the person can close: one per kind of item, and the issues and PRs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageGroup {
    Kind(ClaimKind),
    Host,
}

impl PageGroup {
    pub const ALL: [PageGroup; 6] = [
        PageGroup::Kind(ClaimKind::Decision),
        PageGroup::Kind(ClaimKind::Task),
        PageGroup::Kind(ClaimKind::Question),
        PageGroup::Kind(ClaimKind::Fact),
        PageGroup::Kind(ClaimKind::Idea),
        PageGroup::Host,
    ];
}

/// How many rows a section shows before «Mostrar mais», and how many each click adds.
pub const SECTION_FIRST: usize = 4;
pub const SECTION_STEP: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: ClaimKind,
    /// What the section lists, together with `pending`.
    pub current: Vec<CardLine>,
    /// Items waiting for the answer to a question (`Standing::Pending`).
    pub pending: Vec<CardLine>,
    pub replaced: Vec<CardLine>,
    pub concluded: Vec<CardLine>,
    /// Undone by the person (without those that left with the question they were waiting on).
    pub undone: Vec<CardLine>,
}

impl Section {
    /// What the section lists: what is current and what awaits an answer, together and in the
    /// section's order.
    pub fn listed(&self) -> Vec<&CardLine> {
        let mut v: Vec<&CardLine> = self.current.iter().chain(&self.pending).collect();
        in_order(self.kind, &mut v);
        v
    }
}

/// The order of a section: newest to oldest, except tasks, which go by due date (no due date last)
/// as in `project_view`. Stable: a tie keeps the input order.
fn in_order<L: std::borrow::Borrow<CardLine>>(kind: ClaimKind, v: &mut [L]) {
    v.sort_by_key(|l| Reverse(l.borrow().claim.created_at));
    if kind == ClaimKind::Task {
        v.sort_by_key(|l| l.borrow().claim.created_at);
        v.sort_by_key(|l| (l.borrow().claim.due.is_none(), l.borrow().claim.due));
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPage {
    pub project: Entity,
    pub inbox: bool,
    /// The instant of the project's id.
    pub created_at: DateTime<Utc>,
    /// Linked repositories, each with its last read (None = never read).
    pub repos: Vec<(RepoRef, Option<DateTime<Utc>>)>,
    /// Decisions, tasks, questions, facts and ideas, in that order.
    pub sections: [Section; 5],
    pub host_items: Vec<HostItemView>,
    /// Closed or merged in the 7 days before the requested instant (`now`), most recent first.
    pub recently_closed: Vec<HostItem>,
    pub stale: Vec<(ClaimId, HostItem)>,
    /// Recent unstructured notes that mark the project, newest first.
    pub unorganized: Vec<Message>,
    /// The repositories whose open list was cut at the first read's cap, in linking order.
    pub cut: Vec<CutList>,
    /// Items that stay in force in another live project when this one is excluded.
    pub shared_elsewhere: usize,
}

/// A repository whose open list is cut: the page shows its `shown` most recently updated open
/// items, of `open` on GitHub (None: that count could not be read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutList {
    pub repo: RepoRef,
    pub shown: usize,
    pub open: Option<u64>,
}

const KINDS: [ClaimKind; 5] = [
    ClaimKind::Decision,
    ClaimKind::Task,
    ClaimKind::Question,
    ClaimKind::Fact,
    ClaimKind::Idea,
];

/// Groups the rows by kind and by state. Each list from newest to oldest, except the tasks that are
/// current or waiting, which go by due date (no due date last) as in `project_view`. An item moved
/// to another project (or whose moved copy is already in the list) is left out.
pub fn sections(mut lines: Vec<CardLine>) -> [Section; 5] {
    // Stable: a date tie keeps the input order.
    lines.sort_by_key(|l| Reverse(l.claim.created_at));
    let mut out = KINDS.map(|kind| Section {
        kind,
        current: Vec::new(),
        pending: Vec::new(),
        replaced: Vec::new(),
        concluded: Vec::new(),
        undone: Vec::new(),
    });
    for l in lines {
        if copied_away(&l) {
            continue;
        }
        let s = &mut out[KINDS.iter().position(|k| *k == l.claim.kind).unwrap_or(0)];
        let list = match l.standing {
            Standing::Current => &mut s.current,
            Standing::Pending(_) => &mut s.pending,
            Standing::SupersededBy(_) => &mut s.replaced,
            Standing::ConcludedBy(_) => &mut s.concluded,
            // Retracted and pending: it left with the question (undo is refused with an open
            // question).
            Standing::Retracted if l.claim.pending_on.is_some() => continue,
            Standing::Retracted => &mut s.undone,
        };
        list.push(l);
    }
    for tasks in [&mut out[1].current, &mut out[1].pending] {
        in_order(ClaimKind::Task, tasks);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, MessageId, QuestionId};
    use crate::model::{Author, Claim};
    use chrono::{Duration, NaiveDate};

    fn t0() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-18T14:00:00Z")
            .unwrap()
            .to_utc()
    }

    fn claim(kind: ClaimKind, text: &str, mins: i64, author: Author) -> Claim {
        let at = t0() + Duration::minutes(mins);
        Claim {
            id: ClaimId::new(at),
            device: DeviceId::new(at),
            message: MessageId::new(at),
            kind,
            text: text.into(),
            entities: vec![],
            created_at: at,
            due: None,
            author,
            pending_on: None,
        }
    }

    fn model() -> Author {
        Author::Model {
            provider: "claude".into(),
            model: "sonnet".into(),
        }
    }

    fn line(kind: ClaimKind, text: &str, mins: i64, standing: Standing) -> CardLine {
        CardLine {
            claim: claim(kind, text, mins, model()),
            standing,
            projects: vec!["site".into()],
            project_ids: vec![],
            people: vec![],
            replaces: vec![],
            concludes: vec![],
            replaced_by: None,
            concluded_by: None,
            ended_at: None,
        }
    }

    fn due(mut l: CardLine, d: &str) -> CardLine {
        l.claim.due = Some(NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap());
        l
    }

    fn texts(v: &[CardLine]) -> Vec<&str> {
        v.iter().map(|l| l.claim.text.as_str()).collect()
    }

    #[test]
    fn sections_group_by_kind_and_by_standing() {
        use ClaimKind::*;
        let q = QuestionId::new(t0());
        let other = claim(Decision, "Lançamento passa para março", 50, model());
        let mut replaced = line(
            Decision,
            "Lançamento em fevereiro",
            1,
            Standing::SupersededBy(other.id),
        );
        replaced.replaced_by = Some(other.clone());
        let copy = claim(Decision, "Ação em lote", 40, Author::User);
        let mut moved = line(Decision, "Ação em lote", 2, Standing::SupersededBy(copy.id));
        moved.replaced_by = Some(copy);
        let done = claim(Fact, "As fotos foram feitas", 60, model());
        let mut concluded = line(
            Task,
            "Marcar as fotos da assembleia",
            3,
            Standing::ConcludedBy(done.id),
        );
        concluded.concluded_by = Some(done);
        let mut left = line(Idea, "Saiu com a pergunta", 4, Standing::Retracted);
        left.claim.pending_on = Some(q);
        let s = sections(vec![
            line(
                Decision,
                "O formulário antigo continua no ar",
                5,
                Standing::Current,
            ),
            line(
                Decision,
                "Prazo do jurídico passa para 22/01",
                9,
                Standing::Pending(q),
            ),
            line(
                Decision,
                "Banco: SQLite, não é só migração",
                7,
                Standing::Current,
            ),
            line(Task, "sem prazo", 6, Standing::Current),
            due(line(Task, "depois", 8, Standing::Current), "2027-01-15"),
            due(line(Task, "antes", 10, Standing::Current), "2027-01-10"),
            line(Question, "Quem aprova os textos?", 11, Standing::Current),
            line(
                Fact,
                "O boleto vai para o email antigo",
                12,
                Standing::Current,
            ),
            line(Idea, "Atas em texto", 13, Standing::Current),
            line(Idea, "Trocar a fonte", 14, Standing::Retracted),
            replaced,
            moved,
            concluded,
            left,
        ]);
        assert_eq!(
            s.each_ref().map(|x| x.kind),
            [Decision, Task, Question, Fact, Idea]
        );
        assert_eq!(
            texts(&s[0].current),
            [
                "Banco: SQLite, não é só migração",
                "O formulário antigo continua no ar"
            ]
        );
        assert_eq!(texts(&s[0].pending), ["Prazo do jurídico passa para 22/01"]);
        assert_eq!(texts(&s[0].replaced), ["Lançamento em fevereiro"]);
        assert_eq!(texts(&s[1].current), ["antes", "depois", "sem prazo"]);
        assert_eq!(texts(&s[1].concluded), ["Marcar as fotos da assembleia"]);
        assert_eq!(texts(&s[2].current), ["Quem aprova os textos?"]);
        assert_eq!(texts(&s[3].current), ["O boleto vai para o email antigo"]);
        assert_eq!(texts(&s[4].current), ["Atas em texto"]);
        assert_eq!(texts(&s[4].undone), ["Trocar a fonte"]);
        let everywhere: Vec<&str> = s
            .iter()
            .flat_map(|x| [&x.current, &x.pending, &x.replaced, &x.concluded, &x.undone])
            .flat_map(|v| texts(v))
            .collect();
        assert!(
            !everywhere.contains(&"Ação em lote"),
            "moved to another project"
        );
        assert!(!everywhere.contains(&"Saiu com a pergunta"));
    }

    #[test]
    fn newest_first_inside_replaced_and_undone() {
        let s = sections(vec![
            line(ClaimKind::Fact, "antigo", 1, Standing::Retracted),
            line(ClaimKind::Fact, "novo", 2, Standing::Retracted),
        ]);
        assert_eq!(texts(&s[3].undone), ["novo", "antigo"]);
    }

    #[test]
    fn a_section_lists_what_is_in_effect_and_what_waits_together_in_its_order() {
        let q = QuestionId::new(t0());
        let s = sections(vec![
            line(ClaimKind::Decision, "mais antiga", 1, Standing::Current),
            line(ClaimKind::Decision, "espera", 2, Standing::Pending(q)),
            line(ClaimKind::Decision, "mais nova", 3, Standing::Current),
            line(ClaimKind::Task, "sem prazo", 4, Standing::Current),
            due(
                line(
                    ClaimKind::Task,
                    "espera, com prazo",
                    5,
                    Standing::Pending(q),
                ),
                "2027-01-12",
            ),
            due(
                line(ClaimKind::Task, "prazo depois", 6, Standing::Current),
                "2027-01-15",
            ),
            due(
                line(ClaimKind::Task, "prazo antes", 7, Standing::Current),
                "2027-01-10",
            ),
        ]);
        let listed = |s: &Section| -> Vec<String> {
            s.listed().iter().map(|l| l.claim.text.clone()).collect()
        };
        assert_eq!(listed(&s[0]), ["mais nova", "espera", "mais antiga"]);
        assert_eq!(
            listed(&s[1]),
            [
                "prazo antes",
                "espera, com prazo",
                "prazo depois",
                "sem prazo"
            ]
        );
    }
}
