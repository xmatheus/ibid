//! Repositórios ligados a projetos e leitura de issues e PRs do GitHub (só leitura).

use crate::fold::fold;
use crate::host::{HostItem, HostState, RepoRef};
use crate::ids::EntityId;
use crate::model::{EntityKind, INBOX_NAME};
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
            // Cortada (a janela fechando): nenhum outro repositório é lido.
            Err(HostError::Cancelled) => {
                report.failed.push((repo, HostError::Cancelled));
                break;
            }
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
                Err(HostError::Cancelled) => {
                    report.failed.push((repo, HostError::Cancelled));
                    break 'repos;
                }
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

/// Um repositório que a conta lê, e por que já está tomado (`None`: livre).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRow {
    pub repo: RepoRef,
    pub taken: Option<Taken>,
    /// Ligado ao projeto do pedido, mas fora da lista do GitHub (mudou de nome, de lugar, ou
    /// foi apagado): vem no fim, para poder ser desligado.
    pub gone: bool,
}

/// Por que um repositório não vira um projeto novo. O primeiro que vale, nesta ordem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// Já ligado ao projeto do pedido (`importable` com `project`).
    Here,
    /// Já ligado a um projeto: qual (o primeiro) e os nomes dos outros, se a mais de um.
    Linked {
        project: EntityId,
        name: String,
        also: Vec<String>,
    },
    /// Um projeto já tem o nome do repositório: ele pode ser ligado a esse projeto.
    Name { project: EntityId, name: String },
    /// O nome do repositório é o reservado.
    Reserved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    Host(HostError),
    Store(StoreError),
}

/// Os repositórios da conta, na ordem do GitHub, para criar projetos a partir deles ou ligá-los a
/// `project`, com o motivo de cada um já tomado.
pub async fn importable<S: Store + Repos, H: CodeHost>(
    store: &S,
    host: &H,
    project: Option<EntityId>,
) -> Result<Vec<RepoRow>, ListError> {
    let repos = host.repos().await.map_err(ListError::Host)?;
    let linked = store.linked_repos().await.map_err(ListError::Store)?;
    let here = match project {
        Some(p) => store.repos_of_project(p).await.map_err(ListError::Store)?,
        None => Vec::new(),
    };
    // A qual projeto cada repositório ligado está ligado (seguindo fusões).
    let mut owner: Vec<(RepoRef, EntityId, String, Vec<String>)> = Vec::new();
    if !linked.is_empty() {
        for p in store
            .entities(EntityKind::Project)
            .await
            .map_err(ListError::Store)?
        {
            for r in store
                .repos_of_project(p.id)
                .await
                .map_err(ListError::Store)?
            {
                match owner.iter_mut().find(|(o, ..)| *o == r) {
                    Some((.., also)) => also.push(p.name.clone()),
                    None => owner.push((r, p.id, p.name.clone(), Vec::new())),
                }
            }
        }
    }
    let mut out = Vec::new();
    let gone: Vec<RepoRef> = here
        .iter()
        .filter(|r| !repos.contains(r))
        .cloned()
        .collect();
    for repo in repos {
        let taken = if here.contains(&repo) {
            Some(Taken::Here)
        } else if let Some((_, project, name, also)) = owner.iter().find(|(r, ..)| *r == repo) {
            Some(Taken::Linked {
                project: *project,
                name: name.clone(),
                also: also.clone(),
            })
        } else if fold(repo.name()) == INBOX_NAME {
            Some(Taken::Reserved)
        } else {
            store
                .entity_by_name(EntityKind::Project, repo.name())
                .await
                .map_err(ListError::Store)?
                .map(|e| Taken::Name {
                    project: e.id,
                    name: e.name,
                })
        };
        out.push(RepoRow {
            repo,
            taken,
            gone: false,
        });
    }
    out.extend(gone.into_iter().map(|repo| RepoRow {
        repo,
        taken: Some(Taken::Here),
        gone: true,
    }));
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// Já há projeto com o nome do repositório (ou o nome é reservado).
    NameTaken,
    /// A primeira leitura falhou: nada foi criado.
    Read(HostError),
    Repo(RepoError),
}

/// Cria um projeto a partir do repositório e o lê, na ordem da CLI: o nome está livre → uma
/// leitura (um nome errado não deixa projeto para trás) → cria e liga → lê para o cache.
pub async fn import_and_read<S: Store + Repos, H: CodeHost, C: Clock>(
    store: &S,
    host: &H,
    clock: &C,
    repo: &RepoRef,
) -> Result<(EntityId, ReadReport), ImportError> {
    let store_err = |e| ImportError::Repo(RepoError::Store(e));
    if name_taken(store, repo).await.map_err(store_err)? {
        return Err(ImportError::NameTaken);
    }
    host.open_items(repo).await.map_err(ImportError::Read)?;
    let id = import_repo(store, clock, repo).await.map_err(|e| match e {
        RepoError::NameTaken => ImportError::NameTaken,
        e => ImportError::Repo(e),
    })?;
    let report = read_host(store, host, clock, Some(id))
        .await
        .map_err(store_err)?;
    Ok((id, report))
}

/// Liga o repositório ao projeto (ligar o já ligado não grava) e lê os repositórios do projeto.
pub async fn link_and_read<S: Store + Repos, H: CodeHost, C: Clock>(
    store: &S,
    host: &H,
    clock: &C,
    project: EntityId,
    repo: &RepoRef,
) -> Result<ReadReport, ImportError> {
    link_repo(store, clock, project, repo)
        .await
        .map_err(ImportError::Repo)?;
    read_host(store, host, clock, Some(project))
        .await
        .map_err(|e| ImportError::Repo(RepoError::Store(e)))
}

/// Um projeto já tem o nome do repositório, ou o nome é o reservado.
async fn name_taken<S: Store>(store: &S, repo: &RepoRef) -> Result<bool, StoreError> {
    Ok(fold(repo.name()) == INBOX_NAME
        || store
            .entity_by_name(EntityKind::Project, repo.name())
            .await?
            .is_some())
}
