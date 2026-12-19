//! Resolução de fusões de entidades.

use crate::codec::*;
use ibid_core::ids::{DeviceId, EntityId};
use rusqlite::{Connection, params};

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

/// Apaga a entidade sem desfazer fusões entre as que ficam: se ela estava fundida em T,
/// quem apontava para ela passa a apontar para T; se era raiz, a fonte da fusão mais antiga
/// vira a raiz e as outras fontes apontam para ela. As linhas que a citam são apagadas e
/// as novas, inseridas (o purge é o único lugar com DELETE).
pub(crate) fn drop_entity(c: &Connection, device: DeviceId, e: EntityId) -> R<()> {
    let mut st =
        c.prepare_cached("SELECT seq, from_id, into_id, at FROM entity_merges ORDER BY seq")?;
    let rows: Vec<(i64, EntityId, EntityId, String)> = st
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                EntityId(r.get(1)?),
                EntityId(r.get(2)?),
                r.get(3)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    // Só a última fusão de cada um vale.
    let last = |from: EntityId| rows.iter().rev().find(|r| r.1 == from).map(|r| r.0);
    let target = rows.iter().rev().find(|r| r.1 == e).map(|r| r.2);
    let sources: Vec<&(i64, EntityId, EntityId, String)> = rows
        .iter()
        .filter(|r| r.2 == e && last(r.1) == Some(r.0))
        .collect();
    c.execute(
        "DELETE FROM entity_merges WHERE from_id = ?1 OR into_id = ?1",
        [e.0],
    )?;
    let (root, rest) = match (target, sources.split_first()) {
        (Some(t), _) => (t, &sources[..]),
        (None, Some((first, rest))) => {
            // A nova raiz não aponta para ninguém (nem por fusões antigas, já vencidas).
            c.execute("DELETE FROM entity_merges WHERE from_id = ?1", [first.1.0])?;
            (first.1, rest)
        }
        (None, None) => (e, &[][..]),
    };
    for (_, x, _, at) in rest {
        c.execute(
            "INSERT INTO entity_merges (from_id, into_id, device_id, at) VALUES (?1, ?2, ?3, ?4)",
            params![x.0, root.0, device.0, at],
        )?;
    }
    c.execute("DELETE FROM entities WHERE id = ?1", [e.0])?;
    Ok(())
}
