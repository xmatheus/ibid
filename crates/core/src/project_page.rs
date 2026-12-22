//! A project's page: the five sections by kind, with what is current and what no longer is
//! separated, the repositories, the issues and PRs, and the notes left unstructured. A page holds
//! the counts of every group and the rows of only what it shows (`PageWant`): a project of 10,000
//! items is read as an outline, and only the rows in view are read whole.

use crate::card::CardLine;
use crate::host::{HostItem, RepoRef};
use crate::ids::ClaimId;
use crate::model::{ClaimKind, Entity, ItemOutline, Message};
use crate::project_view::HostItemView;
use crate::state::Standing;
use crate::usecases::PageOrder;
use chrono::{DateTime, Utc};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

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

/// What the page shows, so the read builds only those rows: the order, the rows each list shows
/// beyond its first, what is open and what is closed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageWant {
    pub order: PageOrder,
    /// «Por tipo»: rows of each section beyond the first `SECTION_FIRST`.
    pub more: HashMap<ClaimKind, usize>,
    /// The sections whose «não valem mais» is open.
    pub past_open: HashSet<ClaimKind>,
    /// Rows of each open «não valem mais» beyond the first `SECTION_STEP`.
    pub past_more: HashMap<ClaimKind, usize>,
    /// Closed groups: only their count is read.
    pub collapsed: HashSet<PageGroup>,
    /// «Por data»: rows beyond the first `SECTION_STEP`.
    pub dated_more: usize,
    /// «Por data»: «N inativos» open, and its rows beyond the first `SECTION_STEP`.
    pub inactive_open: bool,
    pub inactive_more: usize,
    /// Open issues and PRs beyond the first `SECTION_STEP`.
    pub host_more: usize,
    /// «N fecharam nesta semana» open, and its rows beyond the first `SECTION_STEP`.
    pub closed_open: bool,
    pub closed_more: usize,
    /// An item to show wherever it is: the read opens its group and shows its list up to it, and
    /// the page it answers says so in its own `want`.
    pub reveal: Option<ClaimId>,
}

impl PageWant {
    /// How many rows of section `kind` show.
    pub fn listed(&self, kind: ClaimKind) -> usize {
        SECTION_FIRST + self.more.get(&kind).copied().unwrap_or(0)
    }

    /// How many rows of the open «não valem mais» of `kind` show.
    pub fn past(&self, kind: ClaimKind) -> usize {
        SECTION_STEP + self.past_more.get(&kind).copied().unwrap_or(0)
    }

    pub fn dated(&self) -> usize {
        SECTION_STEP + self.dated_more
    }

    pub fn inactive(&self) -> usize {
        SECTION_STEP + self.inactive_more
    }

    pub fn host(&self) -> usize {
        SECTION_STEP + self.host_more
    }

    pub fn closed(&self) -> usize {
        SECTION_STEP + self.closed_more
    }

    /// This want, with item `pos` of `outline` in view: its group open, its list (and «Por data»)
    /// shown up to it; one that no longer holds opens its section's «não valem mais».
    pub fn revealing(&self, g: &Groups, outline: &[ItemOutline], pos: usize) -> PageWant {
        let mut w = self.clone();
        if let Some(j) = g.dated(outline).iter().position(|&i| i == pos) {
            w.dated_more = w.dated_more.max((j + 1).saturating_sub(SECTION_STEP));
        }
        for (k, kind) in KINDS.into_iter().enumerate() {
            let listed = g.listed[k].iter().position(|&i| i == pos);
            let past = g.past(k).position(|i| i == pos);
            if listed.is_some() || past.is_some() {
                w.collapsed.remove(&PageGroup::Kind(kind));
            }
            if let Some(i) = listed {
                let more = w.more.entry(kind).or_default();
                *more = (*more).max((i + 1).saturating_sub(SECTION_FIRST));
            } else if let Some(i) = past {
                w.past_open.insert(kind);
                let more = w.past_more.entry(kind).or_default();
                *more = (*more).max((i + 1).saturating_sub(SECTION_STEP));
            }
        }
        w
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: ClaimKind,
    /// The first rows of what the section lists (current and waiting for an answer), in its order;
    /// none while its group is closed or the page lists by date.
    pub listed: Vec<CardLine>,
    /// How many it lists in all.
    pub listed_n: usize,
    pub replaced_n: usize,
    pub concluded_n: usize,
    /// Undone by the person (without those that left with the question they were waiting on).
    pub undone_n: usize,
    /// The first rows of what no longer holds (replaced, completed, undone, in that order, each
    /// newest first); read only while its «não valem mais» is open.
    pub past: Vec<CardLine>,
}

impl Section {
    /// How many no longer hold.
    pub fn past_n(&self) -> usize {
        self.replaced_n + self.concluded_n + self.undone_n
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
    /// «Por data»: the first rows of everything the sections list, newest first (a tie keeps the
    /// sections' order); empty when the page lists by kind.
    pub dated: Vec<CardLine>,
    /// «Por data»: the first rows of what no longer holds in any section, newest first; read only
    /// while «N inativos» is open.
    pub inactive: Vec<CardLine>,
    /// The first open issues and PRs of the linked repositories, most recently updated first; none
    /// while the group is closed.
    pub host_items: Vec<HostItemView>,
    /// Open issues and open PRs in the cache.
    pub open_issues: usize,
    pub open_prs: usize,
    /// Closed or merged in the 7 days before the requested instant (`now`), most recently closed
    /// first: the first rows, read only while open, and how many.
    pub recently_closed: Vec<HostItem>,
    pub closed_n: usize,
    /// Of the rows read, the current ones that cite an issue or PR closed after them.
    pub stale: Vec<(ClaimId, HostItem)>,
    /// Recent unstructured notes that mark the project, newest first.
    pub unorganized: Vec<Message>,
    /// The repositories whose open list was cut at the first read's cap, in linking order.
    pub cut: Vec<CutList>,
    /// Current items of this project alone: what excluding it takes away.
    pub only_here: usize,
    /// Items that stay in force in another live project when this one is excluded.
    pub shared_elsewhere: usize,
    /// What the rows read show: the want asked, with what `PageWant::reveal` opened.
    pub want: PageWant,
}

impl ProjectPage {
    /// Every item the sections list.
    pub fn listed_n(&self) -> usize {
        self.sections.iter().map(|s| s.listed_n).sum()
    }

    /// Every item that no longer holds.
    pub fn inactive_n(&self) -> usize {
        self.sections.iter().map(Section::past_n).sum()
    }

    /// Open issues and PRs.
    pub fn open_n(&self) -> usize {
        self.open_issues + self.open_prs
    }
}

/// A repository whose open list is cut: the page shows its `shown` most recently updated open
/// items, of `open` on GitHub (None: that count could not be read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CutList {
    pub repo: RepoRef,
    pub shown: usize,
    pub open: Option<u64>,
}

pub(crate) const KINDS: [ClaimKind; 5] = [
    ClaimKind::Decision,
    ClaimKind::Task,
    ClaimKind::Question,
    ClaimKind::Fact,
    ClaimKind::Idea,
];

/// Every item of a project, judged and in the order its page lists them, as positions in the
/// outline it was grouped from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Groups {
    /// Per section (decisions, tasks, questions, facts, ideas): what it lists, in its order.
    pub listed: [Vec<usize>; 5],
    /// Per section, newest first.
    pub replaced: [Vec<usize>; 5],
    pub concluded: [Vec<usize>; 5],
    pub undone: [Vec<usize>; 5],
}

impl Groups {
    /// What no longer holds in section `k`: replaced, completed and undone, in that order.
    pub fn past(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        self.replaced[k]
            .iter()
            .chain(&self.concluded[k])
            .chain(&self.undone[k])
            .copied()
    }

    /// «Por data»: everything the sections list, newest first (a tie keeps the sections' order).
    pub fn dated(&self, outline: &[ItemOutline]) -> Vec<usize> {
        let mut v: Vec<usize> = self.listed.iter().flatten().copied().collect();
        v.sort_by_key(|&i| Reverse(outline[i].created_at));
        v
    }

    /// «Por data»: what no longer holds in any section, newest first.
    pub fn inactive(&self, outline: &[ItemOutline]) -> Vec<usize> {
        let mut v: Vec<usize> = (0..KINDS.len()).flat_map(|k| self.past(k)).collect();
        v.sort_by_key(|&i| Reverse(outline[i].created_at));
        v
    }
}

/// The order of a section: newest to oldest, except tasks, which go by due date (no due date last)
/// as in `project_view`. Stable: a tie keeps the input order.
fn in_order(kind: ClaimKind, v: &mut [usize], o: &[ItemOutline]) {
    v.sort_by_key(|&i| Reverse(o[i].created_at));
    if kind == ClaimKind::Task {
        v.sort_by_key(|&i| o[i].created_at);
        v.sort_by_key(|&i| (o[i].due.is_none(), o[i].due));
    }
}

/// Groups the items by kind and by state (`standing`, judged on every item). Each list from newest
/// to oldest, except what tasks list, which goes by due date (no due date last) as in
/// `project_view`; a tie keeps the outline's order. An item moved or edited away (`copied`: what
/// superseded it is its own copy, which the list already has) is left out, and so is one undone
/// while it waited on a question (it left with the question).
pub fn groups(
    outline: &[ItemOutline],
    standing: &HashMap<ClaimId, Standing>,
    copied: &HashSet<ClaimId>,
) -> Groups {
    let mut order: Vec<usize> = (0..outline.len()).collect();
    order.sort_by_key(|&i| Reverse(outline[i].created_at));
    let mut g = Groups::default();
    let mut current: [Vec<usize>; 5] = Default::default();
    let mut pending: [Vec<usize>; 5] = Default::default();
    for i in order {
        let o = &outline[i];
        if copied.contains(&o.id) {
            continue;
        }
        let k = KINDS.iter().position(|x| *x == o.kind).unwrap_or(0);
        let list = match standing.get(&o.id) {
            Some(Standing::Current) => &mut current[k],
            Some(Standing::Pending(_)) => &mut pending[k],
            Some(Standing::SupersededBy(_)) => &mut g.replaced[k],
            Some(Standing::ConcludedBy(_)) => &mut g.concluded[k],
            Some(Standing::Retracted) if o.pending_on.is_some() => continue,
            Some(Standing::Retracted) => &mut g.undone[k],
            None => continue,
        };
        list.push(i);
    }
    in_order(ClaimKind::Task, &mut current[1], outline);
    in_order(ClaimKind::Task, &mut pending[1], outline);
    for (k, kind) in KINDS.into_iter().enumerate() {
        let mut v = std::mem::take(&mut current[k]);
        v.append(&mut pending[k]);
        in_order(kind, &mut v, outline);
        g.listed[k] = v;
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DeviceId, MessageId, QuestionId};
    use crate::item_page::copied_away;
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
            images: vec![],
        }
    }

    fn due(mut l: CardLine, d: &str) -> CardLine {
        l.claim.due = Some(NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap());
        l
    }

    /// The lines grouped as a page groups their outlines.
    struct Grouped {
        lines: Vec<CardLine>,
        g: Groups,
    }

    fn sections(lines: Vec<CardLine>) -> Grouped {
        let outline: Vec<ItemOutline> = lines
            .iter()
            .map(|l| ItemOutline::of(&l.claim, false))
            .collect();
        let st = lines.iter().map(|l| (l.claim.id, l.standing)).collect();
        let copied = lines
            .iter()
            .filter(|l| copied_away(l))
            .map(|l| l.claim.id)
            .collect();
        let g = groups(&outline, &st, &copied);
        Grouped { lines, g }
    }

    impl Grouped {
        fn texts(&self, v: &[usize]) -> Vec<&str> {
            v.iter()
                .map(|&i| self.lines[i].claim.text.as_str())
                .collect()
        }
        fn listed(&self, k: usize) -> Vec<&str> {
            self.texts(&self.g.listed[k])
        }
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
            s.listed(0),
            [
                "Prazo do jurídico passa para 22/01",
                "Banco: SQLite, não é só migração",
                "O formulário antigo continua no ar"
            ]
        );
        assert_eq!(s.texts(&s.g.replaced[0]), ["Lançamento em fevereiro"]);
        assert_eq!(s.listed(1), ["antes", "depois", "sem prazo"]);
        assert_eq!(
            s.texts(&s.g.concluded[1]),
            ["Marcar as fotos da assembleia"]
        );
        assert_eq!(s.listed(2), ["Quem aprova os textos?"]);
        assert_eq!(s.listed(3), ["O boleto vai para o email antigo"]);
        assert_eq!(s.listed(4), ["Atas em texto"]);
        assert_eq!(s.texts(&s.g.undone[4]), ["Trocar a fonte"]);
        let everywhere: Vec<&str> = (0..5)
            .flat_map(|k| {
                let mut v = s.listed(k);
                v.extend(s.texts(&s.g.past(k).collect::<Vec<_>>()));
                v
            })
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
        assert_eq!(s.texts(&s.g.undone[3]), ["novo", "antigo"]);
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
        assert_eq!(s.listed(0), ["mais nova", "espera", "mais antiga"]);
        assert_eq!(
            s.listed(1),
            [
                "prazo antes",
                "espera, com prazo",
                "prazo depois",
                "sem prazo"
            ]
        );
        let dated = s.g.dated(
            &s.lines
                .iter()
                .map(|l| ItemOutline::of(&l.claim, false))
                .collect::<Vec<_>>(),
        );
        assert_eq!(
            s.texts(&dated),
            [
                "prazo antes",
                "prazo depois",
                "espera, com prazo",
                "sem prazo",
                "mais nova",
                "espera",
                "mais antiga"
            ]
        );
    }
}
