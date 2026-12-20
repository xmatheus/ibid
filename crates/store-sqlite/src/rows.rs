//! Queries and inserts shared by the port's methods.

use crate::codec::*;
use crate::merges::Merges;
use chrono::{DateTime, NaiveDate, Utc};
use ibid_core::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId};
use ibid_core::model::{
    AttachmentRef, Claim, Entity, EntityKind, Message, MessageState, Relation, Retraction,
    RetractionTarget,
};
use ibid_core::ports::{StoreError, StructureBatch};
use rusqlite::{Connection, OptionalExtension, Params, params};
use std::collections::HashMap;
use uuid::Uuid;

pub(crate) fn exists(c: &Connection, sql: &str, p: impl Params) -> R<bool> {
    Ok(c.query_row(&format!("SELECT EXISTS({sql})"), p, |r| r.get(0))?)
}

pub(crate) fn message_exists(c: &Connection, id: MessageId) -> R<bool> {
    exists(c, "SELECT 1 FROM messages WHERE id = ?1", [id.0])
}

pub(crate) fn load_message(c: &Connection, id: MessageId) -> R<Message> {
    let (device, text, sent_at) = c
        .query_row(
            "SELECT device_id, text, sent_at FROM messages WHERE id = ?1",
            [id.0],
            |r| Ok((DeviceId(r.get(0)?), r.get(1)?, get_ts(r, 2)?)),
        )
        .optional()?
        .ok_or(StoreError::NotFound)?;
    let mut st = c.prepare_cached(
        "SELECT sha256, mime FROM message_attachments WHERE message_id = ?1 ORDER BY position",
    )?;
    let attachments = st
        .query_map([id.0], |r| {
            Ok(AttachmentRef {
                sha256: r.get(0)?,
                mime: r.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Message {
        id,
        device,
        text,
        sent_at,
        attachments,
    })
}

/// Latest record by `at`; on a tie, the last one written. No record: Waiting.
pub(crate) fn state(c: &Connection, id: MessageId) -> R<MessageState> {
    Ok(c.query_row(
        "SELECT state FROM message_status WHERE message_id = ?1 ORDER BY seq DESC LIMIT 1",
        [id.0],
        |r| get_word(r, 0),
    )
    .optional()?
    .unwrap_or(MessageState::Waiting))
}

pub(crate) fn insert_state(
    c: &Connection,
    device: DeviceId,
    id: MessageId,
    s: MessageState,
    at: DateTime<Utc>,
) -> R<()> {
    c.execute(
        "INSERT INTO message_status (message_id, device_id, state, at) VALUES (?1, ?2, ?3, ?4)",
        params![id.0, device.0, word(&s)?, ts(at)],
    )?;
    Ok(())
}

pub(crate) const CLAIM: &str = "SELECT c.id, c.device_id, c.message_id, c.kind, c.text, c.created_at, c.due, \
                     c.author_provider, c.author_model, c.pending_on FROM claims c";

/// Items in the order of `tail`, each with its entities in the original order.
pub(crate) fn claims(c: &Connection, tail: &str, p: impl Params) -> R<Vec<Claim>> {
    let mut st = c.prepare_cached(&format!("{CLAIM} {tail}"))?;
    let mut out: Vec<Claim> = st
        .query_map(p, |r| {
            let due: Option<String> = r.get(6)?;
            Ok(Claim {
                id: ClaimId(r.get(0)?),
                device: DeviceId(r.get(1)?),
                message: MessageId(r.get(2)?),
                kind: get_word(r, 3)?,
                text: r.get(4)?,
                created_at: get_ts(r, 5)?,
                due: due
                    .map(|d| d.parse::<NaiveDate>().map_err(|e| bad(6, e)))
                    .transpose()?,
                author: get_author(r, 7)?,
                pending_on: r.get::<_, Option<Uuid>>(9)?.map(QuestionId),
                entities: vec![],
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut ents = c.prepare_cached(
        "SELECT entity_id FROM claim_entities WHERE claim_id = ?1 ORDER BY position",
    )?;
    for claim in &mut out {
        claim.entities = ents
            .query_map([claim.id.0], |r| Ok(EntityId(r.get(0)?)))?
            .collect::<Result<_, _>>()?;
    }
    Ok(out)
}

pub(crate) fn insert_claim(c: &Connection, claim: &Claim) -> R<()> {
    let (provider, model) = author(&claim.author);
    c.execute("INSERT INTO search (text) VALUES (?1)", [&claim.text])?;
    let search_rowid = c.last_insert_rowid();
    c.execute(
        "INSERT INTO claims (id, device_id, message_id, kind, text, created_at, due, \
         author_provider, author_model, pending_on, search_rowid) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            claim.id.0,
            claim.device.0,
            claim.message.0,
            word(&claim.kind)?,
            claim.text,
            ts(claim.created_at),
            claim.due.map(|d| d.to_string()),
            provider,
            model,
            claim.pending_on.map(|q| q.0),
            search_rowid,
        ],
    )?;
    for (i, e) in claim.entities.iter().enumerate() {
        c.execute(
            "INSERT INTO claim_entities (claim_id, position, entity_id, device_id) \
             VALUES (?1, ?2, ?3, ?4)",
            params![claim.id.0, i as i64, e.0, claim.device.0],
        )?;
    }
    Ok(())
}

pub(crate) fn insert_relation(c: &Connection, device: DeviceId, r: &Relation) -> R<()> {
    c.execute(
        "INSERT INTO relations (id, device_id, kind, from_claim, to_claim, message_id, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            r.id.0,
            device.0,
            word(&r.kind)?,
            r.from.0,
            r.to.0,
            r.message.0,
            ts(r.created_at)
        ],
    )?;
    Ok(())
}

pub(crate) fn insert_retraction(c: &Connection, device: DeviceId, r: &Retraction) -> R<()> {
    let (kind, id) = target(r.target);
    let (provider, model) = author(&r.author);
    c.execute(
        "INSERT INTO retractions (id, device_id, target_kind, target_id, at, author_provider, \
         author_model) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![r.id.0, device.0, kind, id, ts(r.at), provider, model],
    )?;
    Ok(())
}

/// The name in force of the entity `e`: a project's last rename row, else the name it was born with.
pub(crate) const NAME_IN_FORCE: &str = "COALESCE((SELECT l.name FROM project_name_log l \
     WHERE l.project_id = e.id ORDER BY l.seq DESC LIMIT 1), e.name)";
const KEY_IN_FORCE: &str = "COALESCE((SELECT l.name_key FROM project_name_log l \
     WHERE l.project_id = e.id ORDER BY l.seq DESC LIMIT 1), e.name_key)";

/// The survivor, not excluded, whose entity (itself or one merged into it) has `name` in force,
/// ignoring case.
pub(crate) fn entity_named(c: &Connection, kind: EntityKind, name: &str) -> R<Option<EntityId>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT e.id FROM entities e WHERE e.kind = ?1 AND {KEY_IN_FORCE} = ?2 ORDER BY e.rowid"
    ))?;
    let ids: Vec<EntityId> = st
        .query_map(params![word(&kind)?, name.to_lowercase()], |r| {
            Ok(EntityId(r.get(0)?))
        })?
        .collect::<Result<_, _>>()?;
    if ids.is_empty() {
        return Ok(None);
    }
    let merges = Merges::load(c)?;
    let out = excluded_projects(c)?;
    Ok(ids
        .into_iter()
        .map(|id| merges.resolve(id))
        .find(|id| !out.contains_key(id)))
}

/// Every project id, merged ones too.
pub(crate) fn project_ids(c: &Connection) -> R<Vec<EntityId>> {
    let mut st = c.prepare_cached("SELECT id FROM entities WHERE kind = ?1")?;
    let ids = st
        .query_map([word(&EntityKind::Project)?], |r| Ok(EntityId(r.get(0)?)))?
        .collect::<Result<_, _>>()?;
    Ok(ids)
}

/// The excluded projects (rows on survivors) with the instant of the row that excluded each.
pub(crate) fn excluded_projects(c: &Connection) -> R<HashMap<EntityId, DateTime<Utc>>> {
    let mut st = c.prepare_cached(
        "SELECT project_id, excluded, at FROM project_exclusion_log ORDER BY seq",
    )?;
    let mut last: HashMap<EntityId, Option<DateTime<Utc>>> = HashMap::new();
    let rows = st.query_map([], |r| {
        Ok((EntityId(r.get(0)?), r.get::<_, bool>(1)?, get_ts(r, 2)?))
    })?;
    for row in rows {
        let (p, on, at) = row?;
        last.insert(p, on.then_some(at));
    }
    Ok(last
        .into_iter()
        .filter_map(|(p, at)| Some((p, at?)))
        .collect())
}

pub(crate) fn entity_taken(c: &Connection, e: &Entity) -> R<bool> {
    Ok(exists(c, "SELECT 1 FROM entities WHERE id = ?1", [e.id.0])?
        || entity_named(c, e.kind, &e.name)?.is_some())
}

pub(crate) fn insert_entity(c: &Connection, device: DeviceId, e: &Entity) -> R<()> {
    let key = e.name.to_lowercase();
    // The key's row belongs to a project renamed away or excluded: `UNIQUE (kind, name_key)` would
    // refuse this one, so it is born with a key of its own and its name as a rename row.
    let renamed_away = exists(
        c,
        "SELECT 1 FROM entities WHERE kind = ?1 AND name_key = ?2",
        params![word(&e.kind)?, key],
    )?;
    let stored_key = if renamed_away {
        format!("{key}\u{1}{}", e.id.0)
    } else {
        key.clone()
    };
    c.execute(
        "INSERT INTO entities (id, device_id, kind, name, name_key) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![e.id.0, device.0, word(&e.kind)?, e.name, stored_key],
    )?;
    if renamed_away {
        insert_name(c, device, e.id, &e.name, None)?;
    }
    Ok(())
}

/// One rename row. `at`: None at birth (`add_entity` has no instant: the time of writing).
pub(crate) fn insert_name(
    c: &Connection,
    device: DeviceId,
    project: EntityId,
    name: &str,
    at: Option<DateTime<Utc>>,
) -> R<()> {
    let at = at.unwrap_or_else(Utc::now);
    c.execute(
        "INSERT INTO project_name_log (project_id, name, name_key, at, device_id) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![project.0, name, name.to_lowercase(), ts(at), device.0],
    )?;
    Ok(())
}

pub(crate) fn load_entity(c: &Connection, id: EntityId) -> R<Option<Entity>> {
    Ok(c.query_row(
        &format!("SELECT e.id, e.kind, {NAME_IN_FORCE} FROM entities e WHERE e.id = ?1"),
        [id.0],
        entity_row,
    )
    .optional()?)
}

/// Conflict if an id already exists or repeats in the list; NotFound if a target is not
/// stored nor created in the same `batch`.
pub(crate) fn check_retractions(
    c: &Connection,
    rs: &[Retraction],
    batch: Option<&StructureBatch>,
) -> R<()> {
    for (i, r) in rs.iter().enumerate() {
        if rs[..i].iter().any(|x| x.id == r.id)
            || exists(c, "SELECT 1 FROM retractions WHERE id = ?1", [r.id.0])?
        {
            return Err(StoreError::Conflict.into());
        }
    }
    for r in rs {
        let known = match r.target {
            RetractionTarget::Claim(id) => {
                batch.is_some_and(|b| b.claims.iter().any(|c| c.id == id))
                    || exists(c, "SELECT 1 FROM claims WHERE id = ?1", [id.0])?
            }
            RetractionTarget::Relation(id) => {
                batch.is_some_and(|b| b.relations.iter().any(|x| x.id == id))
                    || exists(c, "SELECT 1 FROM relations WHERE id = ?1", [id.0])?
            }
            RetractionTarget::Retraction(id) => {
                batch.is_some_and(|b| b.retractions.iter().any(|x| x.id == id))
                    || exists(c, "SELECT 1 FROM retractions WHERE id = ?1", [id.0])?
            }
        };
        if !known {
            return Err(StoreError::NotFound.into());
        }
    }
    Ok(())
}
