//! The colour of each project's icon (part of the `Store` port): an insert-only log of rows on the
//! surviving project, read with the rule of `colors_in_force`.

use crate::codec::*;
use crate::merges::Merges;
use crate::rows::exists;
use chrono::{DateTime, Utc};
use ibid_core::ids::{DeviceId, EntityId};
use ibid_core::model::{EntityKind, ProjectColor, colors_in_force};
use ibid_core::ports::StoreError;
use rusqlite::{Connection, params};
use std::collections::HashMap;

/// Every surviving project's colour in force, from one read of the log and of the merges.
pub(crate) fn in_force(c: &Connection) -> R<HashMap<EntityId, ProjectColor>> {
    let merges = Merges::load(c)?;
    let mut st =
        c.prepare_cached("SELECT project_id, color FROM project_color_log ORDER BY seq")?;
    let rows: Vec<(EntityId, ProjectColor)> = st
        .query_map([], |r| {
            Ok((
                EntityId(r.get(0)?),
                ProjectColor::from_text(&r.get::<_, String>(1)?),
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(colors_in_force(&rows, |id| merges.chain(id)))
}

/// One row on the survivor, unless `color` is already in force.
pub(crate) fn set(
    c: &Connection,
    device: DeviceId,
    project: EntityId,
    color: ProjectColor,
    at: DateTime<Utc>,
) -> R<()> {
    let is_project = exists(
        c,
        "SELECT 1 FROM entities WHERE id = ?1 AND kind = ?2",
        params![project.0, word(&EntityKind::Project)?],
    )?;
    if !is_project {
        return Err(StoreError::NotFound.into());
    }
    let root = Merges::load(c)?.resolve(project);
    if in_force(c)?.get(&root).copied().unwrap_or_default() != color {
        c.execute(
            "INSERT INTO project_color_log (project_id, color, at, device_id) \
             VALUES (?1, ?2, ?3, ?4)",
            params![root.0, color.stored(), ts(at), device.0],
        )?;
    }
    Ok(())
}
