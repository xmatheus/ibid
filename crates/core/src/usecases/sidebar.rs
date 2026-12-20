//! What the sidebar and the `#` and `@` list read from what is stored.

use crate::fold::fold;
use crate::host::{HostItem, HostState, RepoRef};
use crate::ids::EntityId;
use crate::mentions::MentionSource;
use crate::model::{ClaimKind, Entity, EntityKind, INBOX_NAME, ProjectColor, Retraction};
use crate::ports::{Repos, Store, StoreError};
use crate::state::Standing;
use crate::usecases::in_force;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarRow {
    pub id: EntityId,
    pub name: String,
    /// Standing tasks and questions.
    pub open: usize,
    /// Has at least one linked repository.
    pub from_host: bool,
    /// The colour of its icon.
    pub color: ProjectColor,
}

/// Open items in the notes with no project and the projects by name (ignoring case and accents).
/// The notes box is the entity the Store returns for `INBOX_NAME`, not any similar name. Reads all
/// projects (the items of each): load once per screen refresh, not on every keystroke.
pub async fn sidebar<S: Store + Repos>(store: &S) -> Result<(usize, Vec<SidebarRow>), StoreError> {
    let (inbox, rows, _) = projects_and_repos(store).await?;
    Ok((inbox, rows))
}

/// The sidebar's lines of projects `ids` only, as `sidebar` reads them, and the inbox's open count
/// when it is among them: what a newly organized note changes, without reading every project.
/// An id that is no live project gives nothing.
pub async fn sidebar_rows<S: Store + Repos>(
    store: &S,
    ids: &[EntityId],
) -> Result<(Option<usize>, Vec<SidebarRow>), StoreError> {
    let inbox_id = store
        .entity_by_name(EntityKind::Project, INBOX_NAME)
        .await?
        .map(|e| e.id);
    let colors = store.project_colors().await?;
    let active = in_force(store).await?;
    let (mut inbox, mut rows) = (None, Vec::new());
    for e in store.entities(EntityKind::Project).await? {
        if !ids.contains(&e.id) {
            continue;
        }
        let (row, _) = row_and_repos(store, &e, &colors, &active).await?;
        if Some(e.id) == inbox_id {
            inbox = Some(row.open);
        } else {
            rows.push(row);
        }
    }
    Ok((inbox, rows))
}

/// What `sidebar` returns and, for each project (the inbox too), the linked repositories: one
/// `repos_of_project` read per project, one read for all the colours.
async fn projects_and_repos<S: Store + Repos>(
    store: &S,
) -> Result<(usize, Vec<SidebarRow>, Vec<(RepoRef, String)>), StoreError> {
    let inbox_id = store
        .entity_by_name(EntityKind::Project, INBOX_NAME)
        .await?
        .map(|e| e.id);
    let mut inbox = 0;
    let mut rows = Vec::new();
    let mut linked = Vec::new();
    let colors = store.project_colors().await?;
    let active = in_force(store).await?;
    for e in store.entities(EntityKind::Project).await? {
        let (row, repos) = row_and_repos(store, &e, &colors, &active).await?;
        if Some(e.id) == inbox_id {
            inbox = row.open;
        } else {
            rows.push(row);
        }
        linked.extend(repos.into_iter().map(|r| (r, e.name.clone())));
    }
    rows.sort_by_cached_key(|r| fold(&r.name));
    Ok((inbox, rows, linked))
}

/// A project's line in the sidebar; `colors` as `Store::project_colors` gives them, `active` as
/// `in_force` gives them.
pub(crate) async fn sidebar_row<S: Store + Repos>(
    store: &S,
    e: &Entity,
    colors: &HashMap<EntityId, ProjectColor>,
    active: &[Retraction],
) -> Result<SidebarRow, StoreError> {
    Ok(row_and_repos(store, e, colors, active).await?.0)
}

/// A project's line and the repositories linked to it.
async fn row_and_repos<S: Store + Repos>(
    store: &S,
    e: &Entity,
    colors: &HashMap<EntityId, ProjectColor>,
    active: &[Retraction],
) -> Result<(SidebarRow, Vec<RepoRef>), StoreError> {
    // As `load_project` counts tasks and questions, from the outline: no item is read whole.
    let j = super::outline::judge(store, e.id, active).await?;
    let open = j
        .outline
        .iter()
        .filter(|o| matches!(o.kind, ClaimKind::Task | ClaimKind::Question))
        .filter(|o| j.standing.get(&o.id) == Some(&Standing::Current))
        .count();
    let repos = store.repos_of_project(e.id).await?;
    let row = SidebarRow {
        id: e.id,
        from_host: !repos.is_empty(),
        name: e.name.clone(),
        open,
        color: colors.get(&e.id).copied().unwrap_or_default(),
    };
    Ok((row, repos))
}

/// Source of the suggestions: projects (as `sidebar`), people by name ignoring case and accents,
/// which projects each linked repository belongs to (`linked`), and the open issues and PRs from
/// the cache, from the most recently updated to the least. The items come from the repositories
/// linked to the tagged projects (`tagged`, by name), each repository once. If no tagged name
/// exists as a project (half-typed tag, typo), it counts as untagged: all linked repositories. If
/// at least one exists, only the repositories of the existing ones, maybe none. Reads all projects
/// like `sidebar`: load once per refresh, not on every keystroke.
pub async fn mention_source<S: Store + Repos>(
    store: &S,
    tagged: &[String],
) -> Result<MentionSource, StoreError> {
    let (_, rows, linked) = projects_and_repos(store).await?;
    let projects = rows
        .into_iter()
        .map(|r| (r.name, r.open, r.from_host))
        .collect();
    let mut repos: Vec<RepoRef> = Vec::new();
    let mut resolved = false;
    for name in tagged {
        if let Some(p) = store.entity_by_name(EntityKind::Project, name).await? {
            resolved = true;
            // The repositories already read per project: no extra reads.
            for (r, _) in linked.iter().filter(|(_, owner)| *owner == p.name) {
                if !repos.contains(r) {
                    repos.push(r.clone());
                }
            }
        }
    }
    if !resolved {
        repos = store.linked_repos().await?;
    }
    let mut items: Vec<HostItem> = Vec::new();
    for r in &repos {
        items.extend(
            store
                .host_items(r)
                .await?
                .into_iter()
                .filter(|i| i.state == HostState::Open),
        );
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.updated_at));
    let mut people: Vec<String> = store
        .entities(EntityKind::Person)
        .await?
        .into_iter()
        .map(|e| e.name)
        .collect();
    people.sort_by_cached_key(|n| fold(n));
    Ok(MentionSource {
        projects,
        items,
        people,
        linked,
    })
}
