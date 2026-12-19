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
    /// `https://api.github.com/repos/{dono}/{nome}`: diz de que repositório o item é.
    repository_url: String,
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
        .map(|r| {
            if !belongs(&r, repo) {
                return Err(failed(format!(
                    "item #{} is from {}, not {repo}",
                    r.number, r.repository_url
                )));
            }
            to_item(r, repo)
        })
        .collect()
}

/// Uma resposta de outro número ou repositório (issue transferida: o gh segue o redirecionamento)
/// não é o item pedido: NotFound.
pub(crate) fn item(out: &str, at: &ItemRef) -> Result<HostItem, HostError> {
    let r: RawItem = serde_json::from_str(out).map_err(bad_json)?;
    if r.number != at.number || !belongs(&r, &at.repo) {
        return Err(HostError::NotFound);
    }
    to_item(r, &at.repo)
}

fn belongs(r: &RawItem, repo: &RepoRef) -> bool {
    r.repository_url
        .to_ascii_lowercase()
        .ends_with(&format!("/repos/{repo}"))
}

/// Controles e marcas de direção do texto (bidi) não chegam a um terminal.
fn shown(c: char) -> char {
    let bidi =
        matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}');
    if c.is_control() || bidi { ' ' } else { c }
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
    if !r.html_url.starts_with("https://") {
        return Err(failed(format!("item #{} has a non-https url", r.number)));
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
        title: r.title.chars().map(shown).collect(),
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
