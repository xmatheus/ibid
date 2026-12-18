//! Projetos criados pelo usuário e fusão de entidades.

use crate::ids::EntityId;
use crate::model::{Entity, EntityKind, INBOX_NAME};
use crate::ports::{Clock, Store, StoreError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    Empty,
    /// "inbox".
    Reserved,
    Taken,
    Store(StoreError),
}

impl From<StoreError> for NameError {
    fn from(e: StoreError) -> Self {
        NameError::Store(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeError {
    KindMismatch,
    Store(StoreError),
}

impl From<StoreError> for MergeError {
    fn from(e: StoreError) -> Self {
        MergeError::Store(e)
    }
}

/// Só o usuário cria projetos. Nome sem espaços nas pontas; igual a outro sem contar caixa
/// (e seguindo fusões) é `Taken`.
pub async fn create_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<EntityId, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name.to_lowercase() == INBOX_NAME {
        return Err(NameError::Reserved);
    }
    if store
        .entity_by_name(EntityKind::Project, name)
        .await?
        .is_some()
    {
        return Err(NameError::Taken);
    }
    let id = EntityId::new(clock.now());
    store
        .add_entity(&Entity {
            id,
            kind: EntityKind::Project,
            name: name.to_owned(),
        })
        .await?;
    Ok(id)
}

async fn find<S: Store>(store: &S, id: EntityId) -> Result<Entity, StoreError> {
    for kind in [
        EntityKind::Project,
        EntityKind::Issue,
        EntityKind::PullRequest,
        EntityKind::Person,
        EntityKind::Topic,
    ] {
        if let Some(e) = store.entities(kind).await?.into_iter().find(|e| e.id == id) {
            return Ok(e);
        }
    }
    Err(StoreError::NotFound)
}

/// Funde `from` em `into`. Os dois precisam ser do mesmo tipo; o ciclo quem recusa é a Store.
pub async fn merge<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    from: EntityId,
    into: EntityId,
) -> Result<(), MergeError> {
    if find(store, from).await?.kind != find(store, into).await?.kind {
        return Err(MergeError::KindMismatch);
    }
    store.merge_entities(from, into, clock.now()).await?;
    Ok(())
}
