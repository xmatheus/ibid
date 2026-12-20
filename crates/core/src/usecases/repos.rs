//! Repositories linked to projects and reading of GitHub issues and PRs (read-only).

use crate::host::{HostItem, HostState, RepoRef};
use crate::ids::EntityId;
use crate::model::{EntityKind, reserved_project_name};
use crate::ports::{Clock, CodeHost, HostError, Repos, Store, StoreError};
use crate::usecases::{NameError, create_project};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoError {
    /// The id does not exist or is not a project's.
    NotAProject,
    /// A project with the repository's name already exists (or the name is reserved).
    NameTaken,
    /// «Notas sem projeto» has no repositories.
    Inbox,
    Store(StoreError),
}

// Here only the links return NotFound: the project does not exist or is not a project.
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
    /// Repository and how many open items, in reading order.
    pub read: Vec<(RepoRef, usize)>,
    /// Were open in the cache and are not now.
    pub closed: Vec<HostItem>,
    pub failed: Vec<(RepoRef, HostError)>,
}

pub async fn link_repo<S: Store + Repos, C: Clock>(
    store: &S,
    clock: &C,
    project: EntityId,
    repo: &RepoRef,
) -> Result<(), RepoError> {
    if store.entity(project).await?.is_some_and(|e| e.is_inbox()) {
        return Err(RepoError::Inbox);
    }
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

/// Creates a project named after the repository (the part after the slash) and links it. NameTaken
/// if a project with that name already exists. Two writes: if the link fails, the created project
/// stays.
pub async fn import_repo<S: Store + Repos, C: Clock>(
    store: &S,
    clock: &C,
    repo: &RepoRef,
) -> Result<EntityId, RepoError> {
    let id = create_project(store, clock, repo.name())
        .await
        .map_err(|e| match e {
            NameError::Store(e) => RepoError::Store(e),
            // A RepoRef never has an empty name; "inbox" is reserved.
            NameError::Empty | NameError::Reserved | NameError::Taken | NameError::Invalid => {
                RepoError::NameTaken
            }
        })?;
    link_repo(store, clock, id, repo).await?;
    Ok(id)
}

/// Reads the linked repositories (all, or only those of `project`). For each: open items; those
/// that were open in the cache and did not come back are read one by one to learn how they closed.
/// A repository that fails does not interrupt the others and keeps the cache as it was. Never
/// writes to GitHub.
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
            // Cut short (the window closing): no other repository is read.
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
                // Transferred or deleted: it is out of the repository now.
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

/// A repository the account reads, and why it is already taken (`None`: free).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRow {
    pub repo: RepoRef,
    pub taken: Option<Taken>,
    /// Linked to the request's project, but outside GitHub's list (renamed, moved, or deleted):
    /// comes at the end, so it can be unlinked.
    pub gone: bool,
}

/// Why a repository does not become a new project. The first that applies, in this order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// Already linked to the request's project (`importable` with `project`).
    Here,
    /// Already linked to a project: which one (the first) and the names of the others, if more than
    /// one.
    Linked {
        project: EntityId,
        name: String,
        also: Vec<String>,
    },
    /// A project already has the repository's name: it can be linked to that project.
    Name { project: EntityId, name: String },
    /// The repository's name is the reserved one.
    Reserved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    /// GitHub did not list; beside the error, the request's project's linked repositories (as
    /// `Taken::Here` rows), so they can still be unlinked.
    Host(HostError, Vec<RepoRow>),
    Store(StoreError),
}

/// The account's repositories, in GitHub's order, for creating projects from them or linking them
/// to `project`, with the reason each one is already taken.
pub async fn importable<S: Store + Repos, H: CodeHost>(
    store: &S,
    host: &H,
    project: Option<EntityId>,
) -> Result<Vec<RepoRow>, ListError> {
    let here = match project {
        Some(p) => store.repos_of_project(p).await.map_err(ListError::Store)?,
        None => Vec::new(),
    };
    let repos = match host.repos().await {
        Ok(repos) => repos,
        Err(e) => {
            let rows = here
                .into_iter()
                .map(|repo| RepoRow {
                    repo,
                    taken: Some(Taken::Here),
                    gone: false,
                })
                .collect();
            return Err(ListError::Host(e, rows));
        }
    };
    let linked = store.linked_repos().await.map_err(ListError::Store)?;
    // Which project each linked repository is linked to (following merges).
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
        } else if reserved_project_name(repo.name()) {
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
    /// A project with the repository's name already exists (or the name is reserved).
    NameTaken,
    /// The first read failed: nothing was created.
    Read(HostError),
    Repo(RepoError),
    /// Linked (the link stays), but the database failed while reading it into the cache.
    LinkedNotRead(StoreError),
    /// The project was created and linked (both stay), but the database failed while reading it
    /// into the cache.
    CreatedNotRead(EntityId, StoreError),
}

/// Creates a project from the repository and reads it, in the CLI's order: the name is free → one
/// read (a wrong name leaves no project behind) → create and link → read into the cache. A database
/// error in that last read is `CreatedNotRead`: the project and its link are done.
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
        .map_err(|e| ImportError::CreatedNotRead(id, e))?;
    Ok((id, report))
}

/// Links the repository to the project (linking one already linked writes nothing) and reads the
/// project's repositories. A database error after the link is `LinkedNotRead`: the link is done.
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
        .map_err(ImportError::LinkedNotRead)
}

/// A project already has the repository's name, or the name is the reserved one.
async fn name_taken<S: Store>(store: &S, repo: &RepoRef) -> Result<bool, StoreError> {
    Ok(reserved_project_name(repo.name())
        || store
            .entity_by_name(EntityKind::Project, repo.name())
            .await?
            .is_some())
}
