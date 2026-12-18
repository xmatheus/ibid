//! Resolução de fusões de entidades.

use crate::codec::*;
use ibid_core::ids::EntityId;
use rusqlite::Connection;

/// Fusões em ordem de gravação: (de, para).
pub(crate) struct Merges(Vec<(EntityId, EntityId)>);

impl Merges {
    pub(crate) fn load(c: &Connection) -> R<Self> {
        let mut st = c.prepare_cached("SELECT from_id, into_id FROM entity_merges ORDER BY seq")?;
        let v = st
            .query_map([], |r| Ok((EntityId(r.get(0)?), EntityId(r.get(1)?))))?
            .collect::<Result<_, _>>()?;
        Ok(Self(v))
    }

    /// A cadeia a partir de `id`, ele incluso; vale a fusão mais recente de cada um; para ao revisitar.
    pub(crate) fn chain(&self, mut id: EntityId) -> Vec<EntityId> {
        let mut seen = vec![id];
        while let Some(&(_, into)) = self.0.iter().rev().find(|(from, _)| *from == id) {
            if seen.contains(&into) {
                break;
            }
            seen.push(into);
            id = into;
        }
        seen
    }

    pub(crate) fn resolve(&self, id: EntityId) -> EntityId {
        *self.chain(id).last().unwrap_or(&id)
    }
}
