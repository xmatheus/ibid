//! O que a barra lateral e a lista de `#` e `@` leem do que está gravado.

use crate::fold::fold;
use crate::host::{HostItem, HostState, RepoRef};
use crate::ids::EntityId;
use crate::mentions::MentionSource;
use crate::model::{ClaimKind, Entity, EntityKind, INBOX_NAME};
use crate::ports::{Repos, Store, StoreError};
use crate::state::Standing;
use crate::usecases::standings;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SidebarRow {
    pub id: EntityId,
    pub name: String,
    /// Tarefas e perguntas vigentes.
    pub open: usize,
    /// Tem ao menos um repositório ligado.
    pub from_host: bool,
}

/// Abertos nas notas sem projeto e os projetos por nome (sem caixa e sem acento). A caixa de
/// notas é a entidade que a Store devolve para `INBOX_NAME`, não qualquer nome parecido.
/// Lê todos os projetos (os itens de cada um): carregue uma vez por atualização da tela, não a
/// cada tecla.
pub async fn sidebar<S: Store + Repos>(store: &S) -> Result<(usize, Vec<SidebarRow>), StoreError> {
    let (inbox, rows, _) = projects_and_repos(store).await?;
    Ok((inbox, rows))
}

/// O que `sidebar` devolve e, de cada projeto (o inbox também), os repositórios ligados: uma
/// leitura de `repos_of_project` por projeto.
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
    for e in store.entities(EntityKind::Project).await? {
        let (row, repos) = row_and_repos(store, &e).await?;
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

/// A linha de um projeto na barra lateral.
pub(crate) async fn sidebar_row<S: Store + Repos>(
    store: &S,
    e: &Entity,
) -> Result<SidebarRow, StoreError> {
    Ok(row_and_repos(store, e).await?.0)
}

/// A linha de um projeto e os repositórios ligados a ele.
async fn row_and_repos<S: Store + Repos>(
    store: &S,
    e: &Entity,
) -> Result<(SidebarRow, Vec<RepoRef>), StoreError> {
    // Como `load_project` conta tarefas e perguntas, sem ler as issues e PRs do projeto.
    let claims = store.claims_of_entity(e.id).await?;
    let st = standings(store, &claims).await?;
    let open = claims
        .iter()
        .filter(|c| matches!(c.kind, ClaimKind::Task | ClaimKind::Question))
        .filter(|c| st.get(&c.id) == Some(&Standing::Current))
        .count();
    let repos = store.repos_of_project(e.id).await?;
    let row = SidebarRow {
        id: e.id,
        from_host: !repos.is_empty(),
        name: e.name.clone(),
        open,
    };
    Ok((row, repos))
}

/// Fonte das ofertas: projetos (como `sidebar`), pessoas por nome sem caixa e sem acento, de
/// que projetos é cada repositório ligado (`linked`), e as
/// issues e PRs abertos do cache, do atualizado por último para o primeiro. Os itens vêm dos
/// repositórios ligados aos projetos marcados (`tagged`, por nome), cada repositório uma vez.
/// Se nenhum nome marcado existe como projeto (marca pela metade, erro de digitação), vale como
/// sem marca: todos os repositórios ligados. Se ao menos um existe, só os dele(s), talvez nenhum.
/// Lê todos os projetos como `sidebar`: carregue uma vez por atualização, não a cada tecla.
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
            // Os repositórios já lidos por projeto: nenhuma leitura a mais.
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
