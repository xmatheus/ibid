//! Types for GitHub (read-only) and the rule of the "possivelmente vencido" warning.

use crate::model::{Entity, EntityKind};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HostRefError {
    #[error("invalid repository reference")]
    Repo,
    #[error("invalid item reference")]
    Item,
}

/// "dono/nome": two non-empty parts of ASCII letters, digits, `-`, `_`, `.`; neither is `.` or
/// `..`. Canonical lowercase form (GitHub is case-insensitive): a single spelling per repository.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepoRef(String);

impl RepoRef {
    pub fn owner(&self) -> &str {
        self.0.split_once('/').map_or("", |(o, _)| o)
    }

    pub fn name(&self) -> &str {
        self.0.split_once('/').map_or("", |(_, n)| n)
    }
}

impl fmt::Display for RepoRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RepoRef {
    type Err = HostRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // `.` and `..` are reserved by GitHub (and would travel in a path like `repos/../user`).
        let part_ok = |p: &str| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        match s.split_once('/') {
            Some((o, n)) if part_ok(o) && part_ok(n) => Ok(Self(s.to_ascii_lowercase())),
            _ => Err(HostRefError::Repo),
        }
    }
}

impl TryFrom<String> for RepoRef {
    type Error = HostRefError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<RepoRef> for String {
    fn from(r: RepoRef) -> Self {
        r.0
    }
}

/// "dono/nome#12"; number > 0.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ItemRef {
    pub repo: RepoRef,
    pub number: u64,
}

impl fmt::Display for ItemRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.repo, self.number)
    }
}

impl FromStr for ItemRef {
    type Err = HostRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (repo, number) = s.split_once('#').ok_or(HostRefError::Item)?;
        // ASCII digits only, without sign and without leading zero.
        if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
            return Err(HostRefError::Item);
        }
        let number: u64 = number.parse().map_err(|_| HostRefError::Item)?;
        Ok(Self {
            repo: repo.parse().map_err(|_| HostRefError::Item)?,
            number,
        })
    }
}

impl TryFrom<String> for ItemRef {
    type Error = HostRefError;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl From<ItemRef> for String {
    fn from(r: ItemRef) -> Self {
        r.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostItemKind {
    Issue,
    PullRequest,
}

impl HostItemKind {
    pub fn entity_kind(self) -> EntityKind {
        match self {
            Self::Issue => EntityKind::Issue,
            Self::PullRequest => EntityKind::PullRequest,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostState {
    Open,
    Closed,
    /// Only for PullRequest.
    Merged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostItem {
    pub at: ItemRef,
    pub kind: HostItemKind,
    pub title: String,
    pub state: HostState,
    pub url: String,
    pub updated_at: DateTime<Utc>,
    /// Some when `state` != Open.
    pub closed_at: Option<DateTime<Utc>>,
}

/// "Possivelmente vencido" warning: the GitHub item is not open and closed after `claim_created`
/// (or it is not known when it closed).
pub fn stale(item: &HostItem, claim_created: DateTime<Utc>) -> bool {
    item.state != HostState::Open && item.closed_at.is_none_or(|c| c > claim_created)
}

/// The item an entity refers to: Issue or PullRequest named "dono/repo#número".
pub fn item_ref_of(e: &Entity) -> Option<ItemRef> {
    match e.kind {
        EntityKind::Issue | EntityKind::PullRequest => e.name.parse().ok(),
        _ => None,
    }
}

pub const HOST_ITEM_CAP: usize = 40;

/// Up to `cap` items for the prompt: first those mentioned in the text (`mentioned`), then the open
/// ones, from the last updated to the first; no repeats.
pub fn pick_host_items(cached: Vec<HostItem>, mentioned: &[ItemRef], cap: usize) -> Vec<HostItem> {
    let (mut first, mut rest): (Vec<HostItem>, Vec<HostItem>) =
        cached.into_iter().partition(|i| mentioned.contains(&i.at));
    first.sort_by_key(|i| mentioned.iter().position(|m| *m == i.at));
    rest.retain(|i| i.state == HostState::Open);
    rest.sort_by_key(|i| std::cmp::Reverse(i.updated_at));
    let mut seen = std::collections::HashSet::new();
    first
        .into_iter()
        .chain(rest)
        .filter(|i| seen.insert(i.at.clone()))
        .take(cap)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().to_utc()
    }

    #[test]
    fn repo_ref_accepts_owner_and_name() {
        for (ok, canonical) in [
            ("acme/site", "acme/site"),
            ("Acme-Org/api_de.notas", "acme-org/api_de.notas"),
        ] {
            let r: RepoRef = ok.parse().unwrap();
            assert_eq!(r.to_string(), canonical);
        }
        let r: RepoRef = "acme/site".parse().unwrap();
        assert_eq!((r.owner(), r.name()), ("acme", "site"));
        for bad in [
            "",
            "acme",
            "acme/",
            "/site",
            "a/b/c",
            "acme/si te",
            "acme/site#1",
        ] {
            assert_eq!(bad.parse::<RepoRef>(), Err(HostRefError::Repo), "{bad:?}");
        }
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, "\"acme/site\"");
        assert_eq!(serde_json::from_str::<RepoRef>(&json).unwrap(), r);
        assert!(serde_json::from_str::<RepoRef>("\"acme/si te\"").is_err());
        // A single spelling: lowercase, also when coming from JSON.
        let upper: RepoRef = "Acme/Site".parse().unwrap();
        assert_eq!(upper, r);
        assert_eq!(upper.to_string(), "acme/site");
        let from_json: RepoRef = serde_json::from_str("\"ACME/Site\"").unwrap();
        assert_eq!(serde_json::to_string(&from_json).unwrap(), "\"acme/site\"");
        let item: ItemRef = "Acme/Site#12".parse().unwrap();
        assert_eq!(item.to_string(), "acme/site#12");
    }

    #[test]
    fn repo_ref_rejects_dot_parts() {
        for bad in ["../user", "./x", "acme/..", "acme/.", "./.", "../.."] {
            assert_eq!(bad.parse::<RepoRef>(), Err(HostRefError::Repo), "{bad:?}");
        }
        assert!("../user#1".parse::<ItemRef>().is_err());
        for ok in ["acme/.github", "a.b/c.d", "acme/..x", ".acme/x"] {
            assert!(ok.parse::<RepoRef>().is_ok(), "{ok:?}");
        }
    }

    #[test]
    fn item_ref_round_trips() {
        let i: ItemRef = "acme/site#12".parse().unwrap();
        assert_eq!((i.repo.to_string(), i.number), ("acme/site".into(), 12));
        assert_eq!(i.to_string(), "acme/site#12");
        for bad in [
            "acme/site#0",
            "acme/site#x",
            "#12",
            "acme/site",
            "acme#12",
            "acme/site#+12",
            "acme/site#012",
            "acme/site#",
        ] {
            assert_eq!(bad.parse::<ItemRef>(), Err(HostRefError::Item), "{bad:?}");
        }
        let json = serde_json::to_string(&i).unwrap();
        assert_eq!(json, "\"acme/site#12\"");
        assert_eq!(serde_json::from_str::<ItemRef>(&json).unwrap(), i);
    }

    #[test]
    fn stale_only_when_closed_after_the_item() {
        let item = |state, closed: Option<&str>| HostItem {
            at: "acme/site#12".parse().unwrap(),
            kind: HostItemKind::PullRequest,
            title: "Migração".into(),
            state,
            url: "https://github.com/acme/site/pull/12".into(),
            updated_at: t("2026-12-18T15:00:00Z"),
            closed_at: closed.map(t),
        };
        let claim = t("2026-12-18T14:00:00Z");
        assert!(!stale(&item(HostState::Open, None), claim));
        assert!(stale(
            &item(HostState::Closed, Some("2026-12-18T15:00:00Z")),
            claim
        ));
        assert!(!stale(
            &item(HostState::Closed, Some("2026-12-18T13:00:00Z")),
            claim
        ));
        assert!(stale(
            &item(HostState::Merged, Some("2026-12-18T15:00:00Z")),
            claim
        ));
        assert!(!stale(
            &item(HostState::Merged, Some("2026-12-18T13:00:00Z")),
            claim
        ));
        assert!(stale(&item(HostState::Closed, None), claim));
        assert!(!stale(
            &item(HostState::Closed, Some("2026-12-18T14:00:00Z")),
            claim
        ));
    }

    fn cached(at: &str, state: HostState, updated: &str) -> HostItem {
        HostItem {
            at: at.parse().unwrap(),
            kind: HostItemKind::Issue,
            title: "Migração do banco não é só cópia".into(),
            state,
            url: String::new(),
            updated_at: t(updated),
            closed_at: None,
        }
    }

    fn refs(items: &[HostItem]) -> Vec<String> {
        items.iter().map(|i| i.at.to_string()).collect()
    }

    #[test]
    fn mentioned_items_come_first_then_open_by_update() {
        let items = vec![
            cached("acme/site#1", HostState::Open, "2026-12-10T10:00:00Z"),
            cached(
                "acme/api-de-notas#2",
                HostState::Open,
                "2026-12-15T10:00:00Z",
            ),
            cached("acme/site#3", HostState::Open, "2026-12-12T10:00:00Z"),
            cached("acme/site#4", HostState::Open, "2026-12-01T10:00:00Z"),
        ];
        let mentioned: Vec<ItemRef> = vec!["acme/site#4".parse().unwrap()];
        let got = pick_host_items(items, &mentioned, HOST_ITEM_CAP);
        assert_eq!(
            refs(&got),
            [
                "acme/site#4",
                "acme/api-de-notas#2",
                "acme/site#3",
                "acme/site#1"
            ]
        );
    }

    #[test]
    fn cap_drops_the_least_recently_updated() {
        let items: Vec<HostItem> = (1..=45)
            .map(|n| {
                let day = format!("2026-12-{:02}T10:00:00Z", (n % 28) + 1);
                let mut i = cached(&format!("acme/site#{n}"), HostState::Open, &day);
                i.updated_at += chrono::Duration::seconds(n as i64);
                i
            })
            .collect();
        let mut expected = items.clone();
        expected.sort_by_key(|i| std::cmp::Reverse(i.updated_at));
        expected.truncate(HOST_ITEM_CAP);
        let got = pick_host_items(items, &[], HOST_ITEM_CAP);
        assert_eq!(got.len(), HOST_ITEM_CAP);
        assert_eq!(refs(&got), refs(&expected));
        // The mentioned one gets in even though it is the oldest; the cap still holds.
        let oldest = expected.last().unwrap().at.clone();
        let got = pick_host_items(expected.clone(), std::slice::from_ref(&oldest), 3);
        assert_eq!(refs(&got)[0], oldest.to_string());
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn closed_items_enter_only_when_mentioned() {
        let items = vec![
            cached("acme/site#1", HostState::Closed, "2026-12-15T10:00:00Z"),
            cached("acme/site#2", HostState::Merged, "2026-12-14T10:00:00Z"),
            cached("acme/site#3", HostState::Open, "2026-12-01T10:00:00Z"),
        ];
        assert_eq!(
            refs(&pick_host_items(items.clone(), &[], HOST_ITEM_CAP)),
            ["acme/site#3"]
        );
        let mentioned: Vec<ItemRef> = vec![
            "acme/site#2".parse().unwrap(),
            "acme/site#3".parse().unwrap(),
            "acme/site#99".parse().unwrap(),
        ];
        assert_eq!(
            refs(&pick_host_items(items, &mentioned, HOST_ITEM_CAP)),
            ["acme/site#2", "acme/site#3"]
        );
    }

    #[test]
    fn item_ref_of_reads_issue_and_pull_request_names() {
        let entity = |kind, name: &str| Entity {
            id: crate::ids::EntityId::new(t("2026-12-18T10:00:00Z")),
            kind,
            name: name.into(),
        };
        assert_eq!(
            item_ref_of(&entity(EntityKind::Issue, "acme/site#12")),
            Some("acme/site#12".parse().unwrap())
        );
        assert_eq!(
            item_ref_of(&entity(EntityKind::PullRequest, "Acme/Site#7")),
            Some("acme/site#7".parse().unwrap())
        );
        assert_eq!(
            item_ref_of(&entity(EntityKind::Topic, "acme/site#12")),
            None
        );
        assert_eq!(item_ref_of(&entity(EntityKind::Issue, "texto")), None);
    }
}
