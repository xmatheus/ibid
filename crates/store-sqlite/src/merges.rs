//! Resolution of entity merges.

use crate::codec::*;
use ibid_core::ids::{DeviceId, EntityId};
use rusqlite::{Connection, params};

/// Merges in write order: (from, into).
pub(crate) struct Merges(Vec<(EntityId, EntityId)>);

impl Merges {
    pub(crate) fn load(c: &Connection) -> R<Self> {
        let mut st = c.prepare_cached("SELECT from_id, into_id FROM entity_merges ORDER BY seq")?;
        let v = st
            .query_map([], |r| Ok((EntityId(r.get(0)?), EntityId(r.get(1)?))))?
            .collect::<Result<_, _>>()?;
        Ok(Self(v))
    }

    /// The chain starting at `id`, itself included; the latest merge of each one wins; stops on a
    /// revisit.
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

/// Deletes the entity without undoing merges among the ones that remain: if it was merged into
/// T, whatever pointed to it now points to T; if it was a root, the source of the oldest merge
/// becomes the root and the other sources point to it. The rows that cite it are deleted and
/// the new ones inserted (purge is the only place with DELETE).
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
    // Only the last merge of each one counts.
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
            // The new root points to no one (not even through old, already superseded merges).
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
