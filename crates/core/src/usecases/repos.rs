//! Repositories linked to projects and reading of GitHub issues and PRs (read-only).

use crate::host::{
    ALONE_READ_CAP, CHANGED_READ_CAP, Capped, FIRST_READ_CAP, HostItem, HostState, ItemRef,
    RepoRef, item_ref_of,
};
use crate::ids::EntityId;
use crate::model::{EntityKind, reserved_project_name};
use crate::ports::{Clock, CodeHost, HostError, Repos, Store, StoreError};
use crate::usecases::{NameError, create_project};
use chrono::{DateTime, Utc};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RepoError {
    /// The id does not exist or is not a project's.
    NotAProject,
    /// A project with the repository's name already exists (or the name is reserved).
    NameTaken,
    /// «Notas sem projeto» has no repositories.
    Inbox,
    /// The project is in «Excluídos».
    Excluded,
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
    if super::entities::is_excluded(store, project).await? {
        return Err(RepoError::Excluded);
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
            // A RepoRef never has an empty name; "inbox" is reserved; a new project is never excluded.
            NameError::Empty
            | NameError::Reserved
            | NameError::Taken
            | NameError::Invalid
            | NameError::Excluded => RepoError::NameTaken,
        })?;
    link_repo(store, clock, id, repo).await?;
    Ok(id)
}

/// Reads the linked repositories (all, or only those of `project`). A repository already read gets
/// only what changed since (`changed_items`); one never read, or with too much changed, gets its
/// most recently updated open items (`open_items`) plus those changes, and then the items open in
/// the cache that did not come back are read one by one, at most `ALONE_READ_CAP` (the rest leave
/// the cache). A list cut at `FIRST_READ_CAP` is remembered with GitHub's open count (`read_cap`). A
/// repository is read with the account it was linked with (`Repos::repo_account`). One
/// that fails does not interrupt the others and keeps the cache as it was. Never writes
/// to GitHub.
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
    for repo in repos {
        let host = host.as_account(store.repo_account(&repo).await?.as_deref());
        match read_repo(store, &host, &repo, now).await {
            Ok((open, closed)) => {
                report.read.push((repo, open));
                report.closed.extend(closed);
            }
            Err(Stop::Store(e)) => return Err(e),
            // Cut short (the window closing): no other repository is read.
            Err(Stop::Host(HostError::Cancelled)) => {
                report.failed.push((repo, HostError::Cancelled));
                break;
            }
            Err(Stop::Host(e)) => report.failed.push((repo, e)),
        }
    }
    Ok(report)
}

/// Reads these items alone and saves in the cache those GitHub returns; one that fails (missing,
/// no access, offline) is skipped, and a cut read (the window closing) stops. Returns those GitHub
/// says do not exist. Never writes to GitHub.
pub async fn read_items<S: Repos, H: CodeHost>(
    store: &S,
    host: &H,
    items: &[ItemRef],
) -> Result<Vec<ItemRef>, StoreError> {
    let mut read = Vec::new();
    let mut missing = Vec::new();
    for at in items {
        let host = host.as_account(store.repo_account(&at.repo).await?.as_deref());
        match host.item(at).await {
            Ok(item) => read.push(item),
            Err(HostError::Cancelled) => break,
            Err(HostError::NotFound) => missing.push(at.clone()),
            Err(_) => {}
        }
    }
    store.put_host_items(&read).await?;
    Ok(missing)
}

/// A later read asks for what changed since a little before the previous one: GitHub's own
/// clock (the newest change the cache holds, never after GitHub's time when it was read) when it
/// is earlier than the local instant of the read, so a local clock ahead of GitHub's skips nothing;
/// the margin covers changes GitHub lists a little late.
// shortcut: an item read alone between two reads (a note citing it) can raise the newest cached
// instant past GitHub's time at the last read; with a local clock ahead of GitHub's by more than
// the margin, changes made in between may be skipped. Store GitHub's instant per read if that shows.
fn since(last_read: DateTime<Utc>, cached: &[HostItem]) -> DateTime<Utc> {
    let newest = cached.iter().map(|i| i.updated_at).max();
    newest.map_or(last_read, |n| n.min(last_read)) - SINCE_MARGIN
}

const SINCE_MARGIN: chrono::Duration = chrono::Duration::minutes(5);

enum Stop {
    Host(HostError),
    Store(StoreError),
}

impl From<HostError> for Stop {
    fn from(e: HostError) -> Self {
        Stop::Host(e)
    }
}

impl From<StoreError> for Stop {
    fn from(e: StoreError) -> Self {
        Stop::Store(e)
    }
}

/// One repository: how many items are open in the cache after the read, and those that were open
/// and closed. The cache is written only when every read of it succeeded.
async fn read_repo<S: Store + Repos, H: CodeHost>(
    store: &S,
    host: &H,
    repo: &RepoRef,
    now: DateTime<Utc>,
) -> Result<(usize, Vec<HostItem>), Stop> {
    let cached = store.host_items(repo).await?;
    let changed = match store.last_read(repo).await? {
        Some(at) => Some(host.changed_items(repo, since(at, &cached)).await?),
        None => None,
    };
    // shortcut: an item deleted or transferred after the first read is never in `changed_items`
    // and stays open in the cache; read the cached open ones one by one now and then if that shows.
    let mut forget = Vec::new();
    let (batch, cap) = match changed {
        Some(changed) if changed.len() < CHANGED_READ_CAP => {
            let cap = match store.read_cap(repo).await? {
                Some(_) => recount(host, repo, open_after(&cached, &changed)).await?,
                None => None,
            };
            (changed, cap)
        }
        // Never read, or too much changed: the open list, plus the newest changes if any (they
        // hold recent closings), and then the cached open items neither brought back.
        changed => {
            let open = host.open_items(repo).await?;
            let cap = match open.len() >= FIRST_READ_CAP {
                true => recount(host, repo, open.len()).await?,
                false => None,
            };
            let mut batch = open;
            for c in changed.unwrap_or_default() {
                if !batch.iter().any(|b| b.at == c.at) {
                    batch.push(c);
                }
            }
            // Closed since they were cached, or (with a cut list) just older than the list: read
            // alone, at most `ALONE_READ_CAP`, cited ones first, then the most recently updated.
            // The rest are forgotten rather than kept as open on no evidence, and a note citing one
            // reads it again.
            let mut missing: Vec<&HostItem> = cached
                .iter()
                .filter(|c| c.state == HostState::Open && !batch.iter().any(|b| b.at == c.at))
                .collect();
            if missing.len() > ALONE_READ_CAP {
                let cited = cited(store).await?;
                missing.sort_by_key(|c| (!cited.contains(&c.at), std::cmp::Reverse(c.updated_at)));
                forget = missing
                    .split_off(ALONE_READ_CAP)
                    .into_iter()
                    .map(|c| c.at.clone())
                    .collect();
            }
            for c in missing {
                batch.push(match host.item(&c.at).await {
                    Ok(item) => item,
                    // Transferred or deleted: it is out of the repository now.
                    Err(HostError::NotFound) => HostItem {
                        state: HostState::Closed,
                        closed_at: Some(now),
                        ..c.clone()
                    },
                    Err(e) => return Err(e.into()),
                });
            }
            (batch, cap)
        }
    };
    let cached: Vec<HostItem> = cached
        .into_iter()
        .filter(|c| !forget.contains(&c.at))
        .collect();
    let was_open = |i: &HostItem| {
        cached
            .iter()
            .any(|c| c.at == i.at && c.state == HostState::Open)
    };
    let closed = batch
        .iter()
        .filter(|i| i.state != HostState::Open && was_open(i))
        .cloned()
        .collect();
    let open = open_after(&cached, &batch);
    store.put_host_items(&batch).await?;
    store.forget_host_items(&forget).await?;
    store.set_read_cap(repo, cap).await?;
    store.set_last_read(repo, now).await?;
    Ok((open, closed))
}

/// The issues and PRs some note cites.
async fn cited<S: Store>(store: &S) -> Result<Vec<ItemRef>, StoreError> {
    let mut out = Vec::new();
    for kind in [EntityKind::Issue, EntityKind::PullRequest] {
        out.extend(store.entities(kind).await?.iter().filter_map(item_ref_of));
    }
    Ok(out)
}

/// How many items are open once `batch` overwrites `cached`.
fn open_after(cached: &[HostItem], batch: &[HostItem]) -> usize {
    let mut state: HashMap<&ItemRef, HostState> = cached.iter().map(|i| (&i.at, i.state)).collect();
    state.extend(batch.iter().map(|i| (&i.at, i.state)));
    state.values().filter(|s| **s == HostState::Open).count()
}

/// The cap after asking GitHub how many are open: none once the cache `have`s them all; a count
/// that cannot be read leaves the cap without a number.
async fn recount<H: CodeHost>(
    host: &H,
    repo: &RepoRef,
    have: usize,
) -> Result<Option<Capped>, Stop> {
    match host.open_count(repo).await {
        Ok(n) if n <= have as u64 => Ok(None),
        Ok(n) => Ok(Some(Capped { open: Some(n) })),
        Err(HostError::Cancelled) => Err(Stop::Host(HostError::Cancelled)),
        Err(_) => Ok(Some(Capped { open: None })),
    }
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
/// read (a wrong name leaves no project behind) → create and link → keep `host`'s account as the one
/// that reads it → read into the cache. A database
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
    store
        .set_repo_account(repo, host.account(), clock.now())
        .await
        .map_err(|e| ImportError::CreatedNotRead(id, e))?;
    let report = read_host(store, host, clock, Some(id))
        .await
        .map_err(|e| ImportError::CreatedNotRead(id, e))?;
    Ok((id, report))
}

/// Links the repository to the project (linking one already linked writes nothing) and reads the
/// project's repositories; from then on the repository is read with `host`'s account. A database
/// error after the link is `LinkedNotRead`: the link is done.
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
    store
        .set_repo_account(repo, host.account(), clock.now())
        .await
        .map_err(ImportError::LinkedNotRead)?;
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
