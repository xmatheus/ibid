//! Projetos criados pelo usuário e fusão de entidades.

use crate::fold::fold;
use crate::ids::EntityId;
use crate::model::{Entity, EntityKind, INBOX_NAME};
use crate::ports::{Clock, Store, StoreError};

/// O projeto reservado («Notas sem projeto»), novo e ainda não gravado. Nasce sob demanda: quando
/// uma nota sem projeto chega (`batch.rs`) ou quando a pessoa move um item para ele.
pub(crate) fn new_inbox(now: chrono::DateTime<chrono::Utc>) -> Entity {
    Entity {
        id: EntityId::new(now),
        kind: EntityKind::Project,
        name: INBOX_NAME.to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameError {
    Empty,
    /// "inbox".
    Reserved,
    Taken,
    /// Começa com `#` ou `@`, ou tem aspas ou quebra de linha: o nome não caberia numa marcação
    /// `#"…"`.
    Invalid,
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
    /// Uma das duas já foi fundida em outra.
    AlreadyMerged,
    Store(StoreError),
}

impl From<StoreError> for MergeError {
    fn from(e: StoreError) -> Self {
        MergeError::Store(e)
    }
}

/// Um nome que uma marcação `#"…"` lê inteiro: sem aspas e sem quebra de linha, e que não começa
/// com `#` nem `@` (`##sede` não seria lido como o projeto «#sede»).
pub fn valid_name(name: &str) -> bool {
    !name.contains(['"', '\n', '\r']) && !name.starts_with(['#', '@'])
}

/// Só o usuário cria projetos. Nome sem espaços nas pontas; igual a outro sem contar caixa
/// (e seguindo fusões) é `Taken`; com aspas ou quebra de linha, `Invalid`.
pub async fn create_project<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<EntityId, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if !valid_name(name) {
        return Err(NameError::Invalid);
    }
    if fold(name) == INBOX_NAME {
        return Err(NameError::Reserved);
    }
    create_entity(store, clock, EntityKind::Project, name).await
}

/// Pessoa criada pelo usuário (`@nome`); mesmas regras de nome, sem a reserva do "inbox".
pub async fn create_person<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    name: &str,
) -> Result<EntityId, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if !valid_name(name) {
        return Err(NameError::Invalid);
    }
    create_entity(store, clock, EntityKind::Person, name).await
}

async fn create_entity<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    kind: EntityKind,
    name: &str,
) -> Result<EntityId, NameError> {
    if store.entity_by_name(kind, name).await?.is_some() {
        return Err(NameError::Taken);
    }
    let id = EntityId::new(clock.now());
    store
        .add_entity(&Entity {
            id,
            kind,
            name: name.to_owned(),
        })
        .await?;
    Ok(id)
}

/// Funde `from` em `into`. Os dois precisam existir, ser do mesmo tipo e não ter sido fundidos
/// antes; o ciclo quem recusa é a Store.
pub async fn merge<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    from: EntityId,
    into: EntityId,
) -> Result<(), MergeError> {
    let from_entity = store.entity(from).await?.ok_or(StoreError::NotFound)?;
    let into_entity = store.entity(into).await?.ok_or(StoreError::NotFound)?;
    if from_entity.kind != into_entity.kind {
        return Err(MergeError::KindMismatch);
    }
    // `entities` esconde as fundidas.
    let live = store.entities(from_entity.kind).await?;
    if [from, into]
        .iter()
        .any(|id| !live.iter().any(|e| e.id == *id))
    {
        return Err(MergeError::AlreadyMerged);
    }
    store.merge_entities(from, into, clock.now()).await?;
    Ok(())
}
