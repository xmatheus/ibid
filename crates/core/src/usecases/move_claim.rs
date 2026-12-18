//! Mover um item para outro projeto: o "editar à mão" de um sistema só de inserção.

use super::standings;
use crate::ids::{ClaimId, EntityId, RelationId};
use crate::model::{Author, Claim, Entity, EntityKind, Relation, RelationKind};
use crate::ports::{Clock, Store, StoreError};
use crate::state::Standing;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    /// Substituído, concluído, retratado ou pendente de pergunta: só se move item vigente.
    NotCurrent,
    /// O item já está nesse projeto.
    SameProject,
    NotAProject,
    /// O item não está no projeto de origem.
    NotInProject,
    Store(StoreError),
}

impl From<StoreError> for MoveError {
    fn from(e: StoreError) -> Self {
        MoveError::Store(e)
    }
}

/// O projeto vivo em que `e` acabou: a própria entidade, ou aquela em que foi fundida.
async fn survivor<S: Store>(store: &S, e: &Entity) -> Result<EntityId, StoreError> {
    Ok(store
        .entity_by_name(EntityKind::Project, &e.name)
        .await?
        .map_or(e.id, |x| x.id))
}

async fn project<S: Store>(store: &S, id: EntityId) -> Result<Entity, MoveError> {
    let e = store.entity(id).await?.ok_or(StoreError::NotFound)?;
    if e.kind == EntityKind::Project {
        Ok(e)
    } else {
        Err(MoveError::NotAProject)
    }
}

/// Grava um item novo, igual ao antigo mas do usuário, com o projeto `from` trocado por `to`
/// (as outras entidades ficam, em ordem), e uma relação `Supersedes` do novo para o antigo,
/// numa gravação só. Devolve o id do item novo. Fusões valem nos dois projetos.
pub async fn move_claim<S: Store, C: Clock>(
    store: &S,
    clock: &C,
    claim: ClaimId,
    from: EntityId,
    to: EntityId,
) -> Result<ClaimId, MoveError> {
    let old = store.claim(claim).await?.ok_or(StoreError::NotFound)?;
    let from = survivor(store, &project(store, from).await?).await?;
    let to = survivor(store, &project(store, to).await?).await?;
    if from == to {
        return Err(MoveError::SameProject);
    }
    if standings(store, std::slice::from_ref(&old))
        .await?
        .get(&old.id)
        != Some(&Standing::Current)
    {
        return Err(MoveError::NotCurrent);
    }
    // Cada entidade do item, com o projeto vivo em que cai (None se não é projeto).
    let mut resolved = Vec::new();
    for &e in &old.entities {
        let alive = match store.entity(e).await? {
            Some(x) if x.kind == EntityKind::Project => Some(survivor(store, &x).await?),
            _ => None,
        };
        resolved.push((e, alive));
    }
    if !resolved.iter().any(|(_, a)| *a == Some(from)) {
        return Err(MoveError::NotInProject);
    }
    let has_to = resolved.iter().any(|(_, a)| *a == Some(to));
    let mut entities = Vec::new();
    let mut placed = has_to;
    for (e, alive) in resolved {
        if alive != Some(from) {
            entities.push(e);
        } else if !placed {
            entities.push(to);
            placed = true;
        }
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
