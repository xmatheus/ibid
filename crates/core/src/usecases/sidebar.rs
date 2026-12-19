//! O que a barra lateral e a lista de `#` e `@` leem do que está gravado.

use crate::fold::fold;
use crate::host::{HostItem, HostState, RepoRef};
use crate::ids::EntityId;
use crate::mentions::MentionSource;
use crate::model::{EntityKind, INBOX_NAME};
use crate::ports::{Repos, Store, StoreError};
use crate::project_view::load_project;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarRow {
    pub id: EntityId,
    pub name: String,
    /// Tarefas e perguntas vigentes.
    pub open: usize,
    /// Tem ao menos um repositório ligado.
    pub from_host: bool,
}

/// Abertos nas notas sem projeto e os projetos por nome (sem caixa e sem acento).
pub async fn sidebar<S: Store + Repos>(store: &S) -> Result<(usize, Vec<SidebarRow>), StoreError> {
    let mut inbox = 0;
    let mut rows = Vec::new();
    for e in store.entities(EntityKind::Project).await? {
        let view = load_project(store, e.id).await?;
        let open = view.open_tasks.len() + view.open_questions.len();
        if fold(&e.name) == INBOX_NAME {
            inbox = open;
        } else {
            rows.push(SidebarRow {
                id: e.id,
                from_host: !store.repos_of_project(e.id).await?.is_empty(),
                name: e.name,
                open,
            });
        }
    }
    rows.sort_by_cached_key(|r| fold(&r.name));
    Ok((inbox, rows))
}

/// Fonte das ofertas: projetos, pessoas e issues e PRs abertos do cache dos repositórios ligados
/// aos projetos marcados (`tagged`, por nome) ou, sem marcados, de todos os ligados.
pub async fn mention_source<S: Store + Repos>(
    store: &S,
    tagged: &[String],
) -> Result<MentionSource, StoreError> {
    let projects = sidebar(store)
        .await?
        .1
        .into_iter()
        .map(|r| (r.name, r.open, r.from_host))
        .collect();
    let mut repos: Vec<RepoRef> = Vec::new();
    if tagged.is_empty() {
        repos = store.linked_repos().await?;
    }
    for name in tagged {
        if let Some(p) = store.entity_by_name(EntityKind::Project, name).await? {
            for r in store.repos_of_project(p.id).await? {
                if !repos.contains(&r) {
                    repos.push(r);
                }
            }
        }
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
    let people = store
        .entities(EntityKind::Person)
        .await?
        .into_iter()
        .map(|e| e.name)
        .collect();
    Ok(MentionSource {
        projects,
        items,
        people,
    })
}
