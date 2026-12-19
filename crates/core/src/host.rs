//! Tipos do GitHub (só leitura) e a regra do aviso "possivelmente vencido".

use crate::model::EntityKind;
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

/// "dono/nome": duas partes não vazias de letras ASCII, dígitos, `-`, `_`, `.`; nenhuma é `.` ou `..`.
/// Forma canônica em minúsculas (o GitHub não diferencia caixa): uma grafia só por repositório.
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
        // `.` e `..` são reservados pelo GitHub (e viajariam num caminho como `repos/../user`).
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

/// "dono/nome#12"; número > 0.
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
        // Só dígitos ASCII, sem sinal e sem zero à esquerda.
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
    /// Só para PullRequest.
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
    /// Some quando `state` != Open.
    pub closed_at: Option<DateTime<Utc>>,
}

/// Aviso "possivelmente vencido": o item do GitHub não está aberto e fechou depois de
/// `claim_created` (ou não se sabe quando fechou).
pub fn stale(item: &HostItem, claim_created: DateTime<Utc>) -> bool {
    item.state != HostState::Open && item.closed_at.is_none_or(|c| c > claim_created)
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
        // Uma grafia só: minúsculas, também vindo do JSON.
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
}
