//! Leitura das respostas JSON do `gh api` (formato da API REST do GitHub).
//!
//! Com `--paginate` (sem `--slurp`) o `gh` escreve um array JSON por página, um depois do outro.
//! Um elemento que não dá para mapear falha a chamada inteira: nada é pulado em silêncio.

use chrono::{DateTime, Utc};
use ibid_core::host::{HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use ibid_core::ports::HostError;
use serde::Deserialize;
use serde::de::DeserializeOwned;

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

/// Um elemento do endpoint `issues`: issue ou, com `pull_request`, PR.
#[derive(Deserialize)]
struct RawItem {
    number: u64,
    title: String,
    state: RawState,
    html_url: String,
    updated_at: DateTime<Utc>,
    closed_at: Option<DateTime<Utc>>,
    pull_request: Option<RawPr>,
}

pub(crate) fn repos(out: &str) -> Result<Vec<RepoRef>, HostError> {
    pages::<RawRepo>(out)?
        .into_iter()
        .map(|r| {
            r.full_name
                .parse()
                .map_err(|_| failed(format!("invalid repository name {:?}", r.full_name)))
        })
        .collect()
}

pub(crate) fn items(out: &str, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
    pages::<RawItem>(out)?
        .into_iter()
        .map(|r| to_item(r, repo))
        .collect()
}

pub(crate) fn item(out: &str, repo: &RepoRef) -> Result<HostItem, HostError> {
    to_item(serde_json::from_str(out).map_err(bad_json)?, repo)
}

/// Todas as páginas, em ordem; zero páginas (saída vazia) é falha.
fn pages<T: DeserializeOwned>(out: &str) -> Result<Vec<T>, HostError> {
    let mut all = Vec::new();
    let mut n = 0;
    for page in serde_json::Deserializer::from_str(out).into_iter::<Vec<T>>() {
        all.extend(page.map_err(bad_json)?);
        n += 1;
    }
    if n == 0 {
        return Err(failed("gh printed no JSON".into()));
    }
    Ok(all)
}

fn to_item(r: RawItem, repo: &RepoRef) -> Result<HostItem, HostError> {
    if r.number == 0 {
        return Err(failed("item number 0".into()));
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
        _ => Some(
            r.closed_at
                .ok_or_else(|| failed(format!("closed item #{} without closed_at", r.number)))?,
        ),
    };
    Ok(HostItem {
        at: ItemRef {
            repo: repo.clone(),
            number: r.number,
        },
        kind,
        title: r
            .title
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect(),
        state,
        url: r.html_url,
        updated_at: r.updated_at,
        closed_at,
    })
}

fn bad_json(e: serde_json::Error) -> HostError {
    failed(format!("unexpected JSON from gh: {e}"))
}

fn failed(reason: String) -> HostError {
    HostError::Failed(crate::run::short(&reason))
}
