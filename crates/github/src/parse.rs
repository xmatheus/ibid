//! Reading of the JSON responses of `gh api` (GitHub REST API format).
//!
//! With `--paginate` (without `--slurp`) `gh` writes one JSON array per page, one after another.
//! An element that cannot be mapped fails the whole call: nothing is silently skipped.

use chrono::{DateTime, Utc};
use ibid_core::host::{HostAccount, HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use ibid_core::ports::HostError;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;

#[derive(Deserialize)]
struct RawRepo {
    full_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum RawState {
    Open,
    Closed,
}

#[derive(Deserialize)]
struct RawPr {
    merged_at: Option<DateTime<Utc>>,
}

/// An element of the `issues` endpoint: an issue or, with `pull_request`, a PR.
#[derive(Deserialize)]
struct RawItem {
    /// `https://api.github.com/repos/{owner}/{name}`: says which repository the item belongs to.
    repository_url: String,
    number: u64,
    title: String,
    state: RawState,
    html_url: String,
    updated_at: DateTime<Utc>,
    closed_at: Option<DateTime<Utc>>,
    pull_request: Option<RawPr>,
}

#[derive(Deserialize)]
struct RawAuth {
    hosts: HashMap<String, Vec<RawAccount>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAccount {
    login: String,
    active: bool,
    #[serde(default)]
    token_source: String,
}

/// `gh auth status --json hosts`: the github.com accounts. With a token in the environment
/// (`GH_TOKEN`) the person already chose who reads: none to choose from.
pub(crate) fn accounts(out: &str) -> Option<Vec<HostAccount>> {
    let mut hosts = serde_json::from_str::<RawAuth>(out).ok()?.hosts;
    let found = hosts.remove(crate::GITHUB)?;
    if found.iter().any(|a| a.token_source.ends_with("_TOKEN")) {
        return None;
    }
    let named = found.into_iter().filter(|a| !a.login.is_empty());
    let account = |a: RawAccount| HostAccount {
        login: a.login,
        active: a.active,
    };
    Some(named.map(account).collect())
}

pub(crate) fn repos(out: &str) -> Result<Vec<RepoRef>, HostError> {
    pages::<RawRepo>(out)?
        .into_iter()
        .map(|r| r.full_name.parse().map_err(|_| HostError::BadResponse))
        .collect()
}

#[derive(Deserialize)]
struct RawRepoCount {
    open_issues_count: u64,
}

/// `repos/{owner}/{name}`: how many issues and PRs are open.
pub(crate) fn open_count(out: &str) -> Result<u64, HostError> {
    serde_json::from_str::<RawRepoCount>(out)
        .map(|r| r.open_issues_count)
        .map_err(|_| HostError::BadResponse)
}

pub(crate) fn items(out: &str, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
    pages::<RawItem>(out)?
        .into_iter()
        .map(|r| {
            belongs(&r, repo)?;
            to_item(r, repo)
        })
        .collect()
}

/// A response from another repository is Renamed (gh follows the redirect of a renamed
/// repository); one with another number in the same repository (a transferred issue) is not the
/// requested item: NotFound.
pub(crate) fn item(out: &str, at: &ItemRef) -> Result<HostItem, HostError> {
    let r: RawItem = serde_json::from_str(out).map_err(|_| HostError::BadResponse)?;
    belongs(&r, &at.repo)?;
    if r.number != at.number {
        return Err(HostError::NotFound);
    }
    to_item(r, &at.repo)
}

/// Ok if the item belongs to `repo`; Renamed with the repository it came from, if from another.
fn belongs(r: &RawItem, repo: &RepoRef) -> Result<(), HostError> {
    let from: RepoRef = r
        .repository_url
        .split_once("/repos/")
        .and_then(|(_, rest)| rest.parse().ok())
        .ok_or(HostError::BadResponse)?;
    if from == *repo {
        Ok(())
    } else {
        Err(HostError::Renamed {
            now: from.to_string(),
        })
    }
}

/// Control characters and text-direction marks (bidi) do not reach a terminal.
fn shown(c: char) -> char {
    let bidi =
        matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}');
    if c.is_control() || bidi { ' ' } else { c }
}

/// All the pages, in order; zero pages (empty output) is a failure.
fn pages<T: DeserializeOwned>(out: &str) -> Result<Vec<T>, HostError> {
    let mut all = Vec::new();
    let mut n = 0;
    for page in serde_json::Deserializer::from_str(out).into_iter::<Vec<T>>() {
        all.extend(page.map_err(|_| HostError::BadResponse)?);
        n += 1;
    }
    if n == 0 {
        return Err(HostError::BadResponse);
    }
    Ok(all)
}

fn to_item(r: RawItem, repo: &RepoRef) -> Result<HostItem, HostError> {
    if r.number == 0 {
        return Err(HostError::BadResponse);
    }
    if !r.html_url.starts_with("https://") {
        return Err(HostError::BadResponse);
    }
    let kind = match r.pull_request {
        Some(_) => HostItemKind::PullRequest,
        None => HostItemKind::Issue,
    };
    let merged = r.pull_request.is_some_and(|p| p.merged_at.is_some());
    let state = match r.state {
        RawState::Open => HostState::Open,
        RawState::Closed if merged => HostState::Merged,
        RawState::Closed => HostState::Closed,
    };
    let closed_at = match state {
        HostState::Open => None,
        _ => Some(r.closed_at.ok_or(HostError::BadResponse)?),
    };
    Ok(HostItem {
        at: ItemRef {
            repo: repo.clone(),
            number: r.number,
        },
        kind,
        title: r.title.chars().map(shown).collect(),
        state,
        url: r.html_url,
        updated_at: r.updated_at,
        closed_at,
    })
}
