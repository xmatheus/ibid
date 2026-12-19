//! Repositórios ligados a projetos e leitura de issues e PRs do GitHub (só leitura).

use crate::host::{HostItem, HostState, RepoRef};
use crate::ids::EntityId;
use crate::ports::{Clock, CodeHost, HostError, Repos, Store, StoreError};
use crate::usecases::{NameError, create_project};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoError {
    /// O id não existe ou não é de um projeto.
    NotAProject,
    /// Já há projeto com o nome do repositório (ou o nome é reservado).
    NameTaken,
    Store(StoreError),
}

// Aqui só as ligações devolvem NotFound: o projeto não existe ou não é projeto.
impl From<StoreError> for RepoError {
    fn from(e: StoreError) -> Self {
        match e {
            StoreError::NotFound => RepoError::NotAProject,
            e => RepoError::Store(e),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadReport {
    /// Repositório e quantos itens abertos, na ordem de leitura.
    pub read: Vec<(RepoRef, usize)>,
    /// Estavam abertos no cache e agora não estão.
    pub closed: Vec<HostItem>,
    pub failed: Vec<(RepoRef, HostError)>,
}

pub async fn link_repo<S: Store + Repos, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    repo: &RepoRef,
) -> Result<(), RepoError> {
    Ok(store
        .set_repo_link(project, repo, true, clock.now())
        .await?)
}

pub async fn unlink_repo<S: Store + Repos, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    repo: &RepoRef,
) -> Result<(), RepoError> {
    Ok(store
        .set_repo_link(project, repo, false, clock.now())
        .await?)
}

/// Cria um projeto com o nome do repositório (a parte depois da barra) e liga. NameTaken se já há
/// projeto com esse nome. Duas gravações: se a ligação falhar, o projeto criado fica.
pub async fn import_repo<S: Store + Repos, C: Clock>(
    store: &S,
    clock: &C,
    repo: &RepoRef,
) -> Result<EntityId, RepoError> {
    let id = create_project(store, clock, repo.name())
        .await
        .map_err(|e| match e {
            NameError::Store(e) => RepoError::Store(e),
            // Um RepoRef nunca tem nome vazio; "inbox" é reservado.
            NameError::Empty | NameError::Reserved | NameError::Taken | NameError::Invalid => {
                RepoError::NameTaken
            }
        })?;
    link_repo(store, clock, id, repo).await?;
    Ok(id)
}

/// Lê os repositórios ligados (todos, ou só os de `project`). Para cada um: itens abertos; os que
/// estavam abertos no cache e não vieram são lidos um a um para saber como fecharam. Um repositório
/// que falha não interrompe os outros e mantém o cache como estava. Nunca escreve no GitHub.
pub async fn read_host<S: Store + Repos, H: CodeHost, C: Clock>(
    store: &S,
    host: &H,
    clock: &C,
    project: Option<EntityId>,
) -> Result<ReadReport, StoreError> {
    let repos = match project {
        Some(p) => store.repos_of_project(p).await?,
        None => store.linked_repos().await?,
    };
    let now = clock.now();
    let mut report = ReadReport::default();
    'repos: for repo in repos {
        let open = match host.open_items(&repo).await {
            Ok(open) => open,
            Err(e) => {
                report.failed.push((repo, e));
                continue;
            }
        };
        let mut batch = open.clone();
        let mut closed = Vec::new();
        for cached in store.host_items(&repo).await? {
            if cached.state != HostState::Open || open.iter().any(|o| o.at == cached.at) {
                continue;
            }
            let now_item = match host.item(&cached.at).await {
                Ok(item) => item,
                // Transferido ou apagado: saiu do repositório agora.
                Err(HostError::NotFound) => HostItem {
                    state: HostState::Closed,
                    closed_at: Some(now),
                    ..cached
                },
                Err(e) => {
                    report.failed.push((repo, e));
                    continue 'repos;
                }
            };
            if now_item.state != HostState::Open {
                closed.push(now_item.clone());
            }
            batch.push(now_item);
        }
        store.put_host_items(&batch).await?;
        store.set_last_read(&repo, now).await?;
        report.read.push((repo, open.len()));
        report.closed.extend(closed);
    }
    Ok(report)
}
