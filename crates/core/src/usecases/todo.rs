//! «Pendências»: the open tasks of every live project by when they are due, and the open questions
//! after them.

use super::item_lines;
use super::outline::judge;
use super::standing::in_force;
use crate::card::CardLine;
use crate::ids::ClaimId;
use crate::model::{ClaimKind, EntityKind, ItemOutline};
use crate::ports::{Store, StoreError};
use crate::project_page::SECTION_FIRST;
use crate::state::Standing;
use chrono::{Days, NaiveDate};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The groups of the page, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TodoGroup {
    Overdue,
    Today,
    /// The seven days after today.
    Week,
    Later,
    NoDue,
    Questions,
}

impl TodoGroup {
    pub const ALL: [Self; 6] = [
        Self::Overdue,
        Self::Today,
        Self::Week,
        Self::Later,
        Self::NoDue,
        Self::Questions,
    ];

    /// Where an open item goes; `None` for the kinds that ask nothing of anyone.
    fn of(o: &ItemOutline, today: NaiveDate) -> Option<Self> {
        match (o.kind, o.due) {
            (ClaimKind::Question, _) => Some(Self::Questions),
            (ClaimKind::Task, None) => Some(Self::NoDue),
            (ClaimKind::Task, Some(d)) if d < today => Some(Self::Overdue),
            (ClaimKind::Task, Some(d)) if d == today => Some(Self::Today),
            (ClaimKind::Task, Some(d)) if d <= today + Days::new(7) => Some(Self::Week),
            (ClaimKind::Task, Some(_)) => Some(Self::Later),
            _ => None,
        }
    }
}

/// What the page shows: only these rows are read whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoWant {
    /// The person's day.
    pub today: NaiveDate,
    /// Groups closed: counted, none of their rows read.
    pub closed: BTreeSet<TodoGroup>,
    /// Rows of each group beyond the first `SECTION_FIRST`.
    pub more: BTreeMap<TodoGroup, usize>,
}

impl TodoWant {
    /// Only the counts (the sidebar's number).
    pub fn counts(today: NaiveDate) -> Self {
        Self {
            today,
            closed: TodoGroup::ALL.into(),
            more: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoSection {
    pub group: TodoGroup,
    /// Every item of the group, also those not read.
    pub total: usize,
    pub rows: Vec<CardLine>,
}

/// The groups that have some item, in the page's order: the soonest due first and, without a date,
/// the newest. An item of two projects comes once. Reads the outline of every live project: ask
/// for it off the thread that saves notes.
pub async fn todo<S: Store>(store: &S, want: &TodoWant) -> Result<Vec<TodoSection>, StoreError> {
    let active = in_force(store).await?;
    let mut open: HashMap<ClaimId, ItemOutline> = HashMap::new();
    for p in store.entities(EntityKind::Project).await? {
        let j = judge(store, p.id, &active).await?;
        open.extend(
            j.outline
                .into_iter()
                .filter(|o| {
                    matches!(
                        j.standing.get(&o.id),
                        Some(Standing::Current | Standing::Pending(_))
                    )
                })
                .map(|o| (o.id, o)),
        );
    }
    let mut groups: BTreeMap<TodoGroup, Vec<ItemOutline>> = BTreeMap::new();
    for o in open.into_values() {
        if let Some(g) = TodoGroup::of(&o, want.today) {
            groups.entry(g).or_default().push(o);
        }
    }
    let mut out = Vec::with_capacity(groups.len());
    for (group, mut items) in groups {
        let due = |o: &ItemOutline| o.due.filter(|_| group != TodoGroup::Questions);
        items.sort_unstable_by_key(|o| (due(o), Reverse(o.created_at), o.id));
        let shown = if want.closed.contains(&group) {
            0
        } else {
            SECTION_FIRST + want.more.get(&group).copied().unwrap_or(0)
        };
        let mut claims = Vec::new();
        for o in items.iter().take(shown) {
            claims.extend(store.claim(o.id).await?);
        }
        out.push(TodoSection {
            group,
            total: items.len(),
            rows: item_lines(store, &claims).await?,
        });
    }
    Ok(out)
}

/// The sidebar's number: the tasks overdue and due today.
pub fn todo_due(sections: &[TodoSection]) -> usize {
    sections
        .iter()
        .filter(|s| matches!(s.group, TodoGroup::Overdue | TodoGroup::Today))
        .map(|s| s.total)
        .sum()
}
