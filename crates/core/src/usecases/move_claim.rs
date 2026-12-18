//! Mover um item para outro projeto: o "editar à mão" de um sistema só de inserção.

use crate::ids::{ClaimId, EntityId, RelationId};
use crate::model::{Author, Claim, EntityKind, Relation, RelationKind};
use crate::ports::{Clock, Store, StoreError};
use crate::project_view::standings;
use crate::state::Standing;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    /// Substituído, concluído, retratado ou pendente de pergunta: só se move item vigente.
    NotCurrent,
    /// O item já está nesse projeto.
    SameProject,
    NotAProject,
    Store(StoreError),
}

impl From<StoreError> for MoveError {
    fn from(e: StoreError) -> Self {
        MoveError::Store(e)
    }
}

/// Grava um item novo, igual ao antigo mas do usuário e no projeto de destino, e uma relação
/// `Supersedes` do novo para o antigo, numa gravação só. Devolve o id do item novo.
pub async fn move_claim<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    claim: ClaimId,
    to_project: EntityId,
) -> Result<ClaimId, MoveError> {
    let old = store.claim(claim).await?.ok_or(StoreError::NotFound)?;
    let target = store
        .entity(to_project)
        .await?
        .ok_or(StoreError::NotFound)?;
    if target.kind != EntityKind::Project {
        return Err(MoveError::NotAProject);
    }
    if standings(store, std::slice::from_ref(&old))
        .await?
        .get(&old.id)
        != Some(&Standing::Current)
    {
        return Err(MoveError::NotCurrent);
    }
    // Segue fusões dos dois lados.
    if store
        .claims_of_entity(to_project)
        .await?
        .iter()
        .any(|c| c.id == old.id)
    {
        return Err(MoveError::SameProject);
    }
    // O projeto de destino ocupa o lugar do primeiro projeto antigo; os outros projetos saem.
    let mut entities = Vec::new();
    let mut placed = false;
    for &e in &old.entities {
        let is_project = store
            .entity(e)
            .await?
            .is_some_and(|x| x.kind == EntityKind::Project);
        if !is_project {
            entities.push(e);
        } else if !placed {
            entities.push(to_project);
            placed = true;
        }
    }
    if !placed {
        entities.push(to_project);
    }
    let now = clock.now();
    let new = Claim {
        id: ClaimId::new(now),
        device: store.device(),
        created_at: now,
        entities,
        author: Author::User,
        pending_on: None,
        ..old.clone()
    };
    let relation = Relation {
        id: RelationId::new(now),
        kind: RelationKind::Supersedes,
        from: new.id,
        to: old.id,
        message: old.message,
        created_at: now,
    };
    store.supersede_claim(&new, &relation).await?;
    Ok(new.id)
}
