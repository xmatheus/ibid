//! The `Store` port over SQLite.

use crate::codec::*;
use crate::merges::*;
use crate::rows::*;
use crate::{SqliteStore, attachments, colors};
use chrono::{DateTime, FixedOffset, Utc};
use ibid_core::history::DayCount;
use ibid_core::ids::{
    ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId,
};
use ibid_core::model::{
    AttachmentRef, Claim, ClaimKind, Entity, EntityKind, ItemOutline, Message, MessageState,
    ProjectColor, Question, Relation, RelationKind, Retraction, RetractionTarget,
};
use ibid_core::ports::{
    AskedQuestion, Resolution, SearchMode, Since, Store, StoreError, StructureBatch,
};
use rusqlite::types::Type;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, params_from_iter};
use serde::Deserialize;
use serde::de::IntoDeserializer;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use uuid::Uuid;

impl Store for SqliteStore {
    fn device(&self) -> DeviceId {
        self.device
    }

    async fn add_message(
        &self,
        m: &Message,
        attachments: &[(AttachmentRef, Vec<u8>)],
    ) -> Result<(), StoreError> {
        let mut names = m
            .attachments
            .iter()
            .chain(attachments.iter().map(|(a, _)| a));
        if let Some(a) = names.find(|a| !attachments::valid_name(&a.sha256)) {
            return Err(backend(format!("invalid attachment name: {:?}", a.sha256)));
        }
        self.write(|c| {
            if message_exists(c, m.id)? {
                return Err(StoreError::Conflict.into());
            }
            c.execute(
                "INSERT INTO messages (id, device_id, text, sent_at) VALUES (?1, ?2, ?3, ?4)",
                params![m.id.0, m.device.0, m.text, ts(m.sent_at)],
            )?;
            for (a, bytes) in attachments {
                c.execute(
                    "INSERT OR IGNORE INTO attachments (sha256, device_id) VALUES (?1, ?2)",
                    params![a.sha256, self.device.0],
                )?;
                // Same sha256, same content: write only if missing (which also heals a row
                // without a file). Renamed before the commit: a written row implies a file.
                if !attachments::exists(&self.files, &a.sha256)? {
                    attachments::write(&self.files, &a.sha256, bytes)?;
                }
            }
            for (i, a) in m.attachments.iter().enumerate() {
                c.execute(
                    "INSERT INTO message_attachments (message_id, position, sha256, mime, device_id) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![m.id.0, i as i64, a.sha256, a.mime, m.device.0],
                )?;
            }
            Ok(())
        })
    }

    async fn attachment(&self, sha256: &str) -> Result<Vec<u8>, StoreError> {
        self.read(|c| {
            if !exists(c, "SELECT 1 FROM attachments WHERE sha256 = ?1", [sha256])? {
                return Err(StoreError::NotFound.into());
            }
            Ok(attachments::read(&self.files, sha256)?)
        })
    }

    async fn message(&self, id: MessageId) -> Result<Message, StoreError> {
        self.read(|c| load_message(c, id))
    }

    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError> {
        self.read(|c| {
            if !message_exists(c, id)? {
                return Err(StoreError::NotFound.into());
            }
            state(c, id)
        })
    }

    async fn set_message_state(
        &self,
        id: MessageId,
        s: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            if !message_exists(c, id)? {
                return Err(StoreError::NotFound.into());
            }
            insert_state(c, self.device, id, s, at)
        })
    }

    async fn oldest_waiting(&self) -> Result<Option<Message>, StoreError> {
        self.read(|c| {
            let waiting = word(&MessageState::Waiting)?;
            let id = c
                .query_row(
                    "SELECT m.id FROM messages m WHERE COALESCE((SELECT s.state FROM message_status s \
                     WHERE s.message_id = m.id ORDER BY s.seq DESC LIMIT 1), ?1) = ?1 \
                     ORDER BY m.sent_at, m.rowid LIMIT 1",
                    [waiting],
                    |r| Ok(MessageId(r.get(0)?)),
                )
                .optional()?;
            id.map(|id| load_message(c, id)).transpose()
        })
    }

    async fn messages_before(
        &self,
        before: Option<MessageId>,
        limit: usize,
    ) -> Result<Vec<Message>, StoreError> {
        self.read(|c| {
            let limit = i64::try_from(limit).unwrap_or(i64::MAX);
            // Position (sent_at, rowid) of `before`; without it, no upper bound.
            let (at, row) = match before {
                None => (None, i64::MAX),
                Some(b) => {
                    let (at, row): (String, i64) = c
                        .query_row(
                            "SELECT sent_at, rowid FROM messages WHERE id = ?1",
                            [b.0],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?
                        .ok_or(StoreError::NotFound)?;
                    (Some(at), row)
                }
            };
            // The newest `limit` (ties broken by write order); the oldest first in the output.
            let mut st = c.prepare(
                "SELECT id FROM (SELECT id, sent_at, rowid AS r FROM messages \
                 WHERE ?2 IS NULL OR (sent_at, rowid) < (?2, ?3) \
                 ORDER BY sent_at DESC, rowid DESC LIMIT ?1) ORDER BY sent_at, r",
            )?;
            let ids = st
                .query_map(params![limit, at, row], |r| Ok(MessageId(r.get(0)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            ids.into_iter().map(|id| load_message(c, id)).collect()
        })
    }

    async fn messages_from(&self, from: Since, limit: usize) -> Result<Vec<Message>, StoreError> {
        self.read(|c| {
            let limit = i64::try_from(limit).unwrap_or(i64::MAX);
            // The page starts past (sent_at, rowid): at an instant, before every row of it; after
            // a message, at that message.
            let (at, row) = match from {
                Since::At(at) => (ts(at), i64::MIN),
                Since::After(a) => {
                    let (at, row): (String, i64) = c
                        .query_row(
                            "SELECT sent_at, rowid FROM messages WHERE id = ?1",
                            [a.0],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?
                        .ok_or(StoreError::NotFound)?;
                    (at, row)
                }
            };
            let mut st = c.prepare_cached(
                "SELECT id FROM messages WHERE (sent_at, rowid) > (?2, ?3) \
                 ORDER BY sent_at, rowid LIMIT ?1",
            )?;
            let ids = st
                .query_map(params![limit, at, row], |r| Ok(MessageId(r.get(0)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            ids.into_iter().map(|id| load_message(c, id)).collect()
        })
    }

    async fn notes_per_day(&self, offset: FixedOffset) -> Result<Vec<DayCount>, StoreError> {
        self.read(|c| {
            // `sent_at` is RFC 3339 in UTC; shifted by the offset, its date is the local day.
            let shift = format!("{:+} seconds", offset.local_minus_utc());
            let mut st = c.prepare_cached(
                "SELECT date(sent_at, ?1) AS d, count(*) FROM messages GROUP BY d ORDER BY d",
            )?;
            let rows = st
                .query_map([shift], |r| {
                    let day: String = r.get(0)?;
                    let notes: i64 = r.get(1)?;
                    Ok((day, notes))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows.into_iter()
                .map(|(day, notes)| {
                    let day = chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d")
                        .map_err(|e| StoreError::Backend(e.to_string()))?;
                    Ok(DayCount {
                        day,
                        notes: usize::try_from(notes).unwrap_or_default(),
                    })
                })
                .collect::<Result<Vec<_>, StoreError>>()
                .map_err(E::from)
        })
    }

    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError> {
        self.write(|c| {
            if !message_exists(c, b.message)? {
                return Err(StoreError::NotFound.into());
            }
            let allowed = match b.answers {
                // A plain batch does not retract: retractions only in the complement of an answer.
                None => {
                    b.retractions.is_empty()
                        && !exists(
                            c,
                            "SELECT 1 FROM claims WHERE message_id = ?1",
                            [b.message.0],
                        )?
                        && !exists(
                            c,
                            "SELECT 1 FROM questions WHERE message_id = ?1",
                            [b.message.0],
                        )?
                }
                Some(q) => {
                    let asked: MessageId = c
                        .query_row(
                            "SELECT message_id FROM questions WHERE id = ?1",
                            [q.0],
                            |r| Ok(MessageId(r.get(0)?)),
                        )
                        .optional()?
                        .ok_or(StoreError::NotFound)?;
                    asked == b.message
                        && exists(
                            c,
                            "SELECT 1 FROM question_resolutions WHERE question_id = ?1 \
                             AND answer IS NOT NULL",
                            [q.0],
                        )?
                        && !exists(
                            c,
                            "SELECT 1 FROM question_followups WHERE question_id = ?1",
                            [q.0],
                        )?
                }
            };
            let foreign = b.claims.iter().any(|x| x.message != b.message)
                || b.question.iter().any(|q| q.message != b.message);
            let mut taken = false;
            for e in &b.new_entities {
                taken = taken || entity_taken(c, e)?;
            }
            // A new entity that no item in the batch cites has no reason to exist.
            let uncited = b
                .new_entities
                .iter()
                .any(|e| !b.claims.iter().any(|x| x.entities.contains(&e.id)));
            if !allowed || foreign || uncited || taken {
                return Err(StoreError::Conflict.into());
            }
            check_retractions(c, &b.retractions, Some(b))?;
            for r in &b.relations {
                for id in [r.from, r.to] {
                    if !b.claims.iter().any(|x| x.id == id)
                        && !exists(c, "SELECT 1 FROM claims WHERE id = ?1", [id.0])?
                    {
                        return Err(StoreError::NotFound.into());
                    }
                }
            }
            for &id in b.claims.iter().flat_map(|x| &x.entities) {
                if !b.new_entities.iter().any(|e| e.id == id)
                    && !exists(c, "SELECT 1 FROM entities WHERE id = ?1", [id.0])?
                {
                    return Err(StoreError::NotFound.into());
                }
            }
            for e in &b.new_entities {
                insert_entity(c, self.device, e)?;
            }
            if let Some(q) = &b.question {
                c.execute(
                    "INSERT INTO questions (id, device_id, message_id, text, options_json) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        q.id.0,
                        self.device.0,
                        q.message.0,
                        q.text,
                        serde_json::to_string(&q.options)?
                    ],
                )?;
            }
            for claim in &b.claims {
                insert_claim(c, claim)?;
            }
            for r in &b.relations {
                insert_relation(c, self.device, r)?;
            }
            for r in &b.retractions {
                insert_retraction(c, self.device, r)?;
            }
            if let Some(q) = b.answers {
                c.execute(
                    "INSERT INTO question_followups (question_id, device_id) VALUES (?1, ?2)",
                    params![q.0, self.device.0],
                )?;
            }
            insert_state(c, self.device, b.message, b.next, b.at)
        })
    }

    async fn add_entity(&self, e: &Entity) -> Result<(), StoreError> {
        self.write(|c| {
            if entity_taken(c, e)? {
                return Err(StoreError::Conflict.into());
            }
            insert_entity(c, self.device, e)
        })
    }

    async fn entity_by_name(
        &self,
        kind: EntityKind,
        name: &str,
    ) -> Result<Option<Entity>, StoreError> {
        self.read(|c| match entity_named(c, kind, name)? {
            Some(id) => load_entity(c, Merges::load(c)?.resolve(id)),
            None => Ok(None),
        })
    }

    /// Without the ones that were merged into another.
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError> {
        self.read(|c| {
            let merges = Merges::load(c)?;
            let mut st = c.prepare(&format!(
                "SELECT e.id, e.kind, {NAME_IN_FORCE} FROM entities e WHERE e.kind = ?1 \
                 ORDER BY e.rowid"
            ))?;
            let all: Vec<Entity> = st
                .query_map([word(&kind)?], entity_row)?
                .collect::<Result<_, _>>()?;
            let out = excluded_projects(c)?;
            Ok(all
                .into_iter()
                .filter(|e| merges.resolve(e.id) == e.id && !out.contains_key(&e.id))
                .collect())
        })
    }

    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError> {
        self.read(|c| load_entity(c, id))
    }

    async fn survivor(&self, id: EntityId) -> Result<Option<EntityId>, StoreError> {
        self.read(|c| {
            Ok(match load_entity(c, id)? {
                Some(_) => Some(Merges::load(c)?.resolve(id)),
                None => None,
            })
        })
    }

    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            for id in [from, into] {
                match load_entity(c, id)? {
                    None => return Err(StoreError::NotFound.into()),
                    // The survivor would be the reserved project.
                    Some(e) if e.is_inbox() => return Err(StoreError::Conflict.into()),
                    Some(_) => {}
                }
            }
            // Cycle: the chain from `into` already reaches `from` (includes from == into).
            if Merges::load(c)?.chain(into).contains(&from) {
                return Err(StoreError::Conflict.into());
            }
            c.execute(
                "INSERT INTO entity_merges (from_id, into_id, device_id, at) VALUES (?1, ?2, ?3, ?4)",
                params![from.0, into.0, self.device.0, ts(at)],
            )?;
            Ok(())
        })
    }

    async fn claims_of_entity(&self, e: EntityId) -> Result<Vec<Claim>, StoreError> {
        self.read(|c| {
            let merges = Merges::load(c)?;
            let target = merges.resolve(e);
            let mut st = c.prepare("SELECT id FROM entities")?;
            let ids: Vec<Uuid> = st
                .query_map([], |r| r.get(0))?
                .collect::<Result<Vec<Uuid>, _>>()?
                .into_iter()
                .filter(|&id| merges.resolve(EntityId(id)) == target)
                .collect();
            // In chunks: SQLite limits the parameters of a query.
            let mut rowids = BTreeSet::new();
            for chunk in ids.chunks(CHUNK) {
                let mut st = c.prepare(&format!(
                    "SELECT DISTINCT c.rowid FROM claim_entities ce \
                     JOIN claims c ON c.id = ce.claim_id WHERE ce.entity_id IN ({})",
                    placeholders(chunk.len())
                ))?;
                for rowid in st.query_map(params_from_iter(chunk), |r| r.get::<_, i64>(0))? {
                    rowids.insert(rowid?);
                }
            }
            let rowids: Vec<i64> = rowids.into_iter().collect();
            let mut out = vec![];
            for chunk in rowids.chunks(CHUNK) {
                out.extend(claims(
                    c,
                    &format!(
                        "WHERE c.rowid IN ({}) ORDER BY c.rowid",
                        placeholders(chunk.len())
                    ),
                    params_from_iter(chunk),
                )?);
            }
            Ok(out)
        })
    }

    async fn outline_of_entity(
        &self,
        e: EntityId,
    ) -> Result<(Vec<ItemOutline>, Vec<Relation>), StoreError> {
        self.read(|c| {
            let mine = entity_ids_of(c, e)?;
            let ids = hex_list(mine.iter().map(|id| id.0));
            // The project entities that are not this one: few, so each item asks its own rows.
            let mut st = c.prepare_cached("SELECT id FROM entities WHERE kind = ?1")?;
            let others: Vec<Uuid> = st
                .query_map([word(&EntityKind::Project)?], |r| r.get(0))?
                .collect::<Result<Vec<Uuid>, _>>()?
                .into_iter()
                .filter(|id| !mine.contains(&EntityId(*id)))
                .collect();
            let others = hex_list(others.into_iter());
            // One pass over the entity's index; an item tagged twice (a merged id) comes twice and
            // is kept once, in write order.
            let mut st = c.prepare_cached(
                "SELECT c.rowid, c.id, c.message_id, c.kind, c.created_at, c.due, \
                 c.author_provider IS NULL, c.pending_on, EXISTS (SELECT 1 FROM claim_entities o \
                 WHERE o.claim_id = c.id AND o.entity_id IN (SELECT unhex(value) FROM json_each(?2))) \
                 FROM claim_entities ce CROSS JOIN claims c ON c.id = ce.claim_id \
                 WHERE ce.entity_id IN (SELECT unhex(value) FROM json_each(?1))",
            )?;
            let mut rows = st
                .query_map([&ids, &others], |r| {
                    // Borrowed text: no allocation per row on a read of every item.
                    let text = |i: usize| r.get_ref(i)?.as_str_or_null().map_err(|e| bad(i, e));
                    let kind = text(3)?.unwrap_or_default();
                    Ok((
                        r.get::<_, i64>(0)?,
                        ItemOutline {
                            id: ClaimId(r.get(1)?),
                            message: MessageId(r.get(2)?),
                            kind: ClaimKind::deserialize(kind.into_deserializer())
                                .map_err(|e: serde::de::value::Error| bad(3, e))?,
                            created_at: DateTime::parse_from_rfc3339(
                                text(4)?.unwrap_or_default(),
                            )
                            .map_err(|e| bad(4, e))?
                            .to_utc(),
                            due: text(5)?
                                .map(|d| d.parse::<chrono::NaiveDate>().map_err(|e| bad(5, e)))
                                .transpose()?,
                            by_person: r.get(6)?,
                            pending_on: r.get::<_, Option<Uuid>>(7)?.map(QuestionId),
                            elsewhere: r.get(8)?,
                        },
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows.sort_unstable_by_key(|(rowid, _)| *rowid);
            rows.dedup_by_key(|(rowid, _)| *rowid);
            let outline: Vec<ItemOutline> = rows.into_iter().map(|(_, o)| o).collect();
            // Fewer relations in the whole file than items here: read them all and keep those that
            // touch an item; otherwise ask each item's two indexes.
            let relations: i64 = c
                .prepare_cached("SELECT coalesce(max(rowid), 0) FROM relations")?
                .query_row([], |r| r.get(0))?;
            let tail = if usize::try_from(relations).unwrap_or(usize::MAX) < outline.len() {
                "ORDER BY rowid"
            } else {
                "WHERE rowid IN (SELECT r.rowid FROM claim_entities ce \
                 CROSS JOIN relations r ON r.to_claim = ce.claim_id \
                 WHERE ce.entity_id IN (SELECT unhex(value) FROM json_each(?1)) \
                 UNION SELECT r.rowid FROM claim_entities ce \
                 CROSS JOIN relations r ON r.from_claim = ce.claim_id \
                 WHERE ce.entity_id IN (SELECT unhex(value) FROM json_each(?1))) ORDER BY rowid"
            };
            let mut st = c.prepare_cached(&format!(
                "SELECT id, kind, from_claim, to_claim, message_id, created_at FROM relations {tail}"
            ))?;
            let relation = |r: &rusqlite::Row| {
                Ok(Relation {
                    id: RelationId(r.get(0)?),
                    kind: get_word::<RelationKind>(r, 1)?,
                    from: ClaimId(r.get(2)?),
                    to: ClaimId(r.get(3)?),
                    message: MessageId(r.get(4)?),
                    created_at: get_ts(r, 5)?,
                })
            };
            let found = if tail.starts_with("ORDER") {
                st.query_map([], relation)?
                    .collect::<Result<Vec<_>, _>>()?
            } else {
                st.query_map([&ids], relation)?
                    .collect::<Result<Vec<_>, _>>()?
            };
            let items: HashSet<ClaimId> = outline.iter().map(|o| o.id).collect();
            let relations = found
                .into_iter()
                .filter(|r| items.contains(&r.from) || items.contains(&r.to))
                .collect();
            Ok((outline, relations))
        })
    }

    async fn claims_of_entity_before(
        &self,
        e: EntityId,
        before: DateTime<Utc>,
        skip: usize,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError> {
        let (skip, limit) = (
            i64::try_from(skip).unwrap_or(i64::MAX),
            i64::try_from(limit).unwrap_or(i64::MAX),
        );
        self.read(|c| {
            let ids = hex_list(entity_ids_of(c, e)?.into_iter().map(|id| id.0));
            // An entity in few of the items is read from its own index and sorted; one in many,
            // by walking the messages from the newest until the page is full. Counting stops
            // where the choice is made.
            let total: i64 = c
                .prepare_cached("SELECT coalesce(max(rowid), 0) FROM claims")?
                .query_row([], |r| r.get(0))?;
            let sparse_up_to = total / SPARSE;
            let found: i64 = c
                .prepare_cached(
                    "SELECT count(*) FROM (SELECT 1 FROM claim_entities \
                     WHERE entity_id IN (SELECT unhex(value) FROM json_each(?1)) LIMIT ?2)",
                )?
                .query_row(params![ids, sparse_up_to + 1], |r| r.get(0))?;
            let tail = if found <= sparse_up_to {
                "JOIN messages m ON m.id = c.message_id WHERE c.rowid IN ( \
                 SELECT DISTINCT c2.rowid FROM claim_entities ce \
                 CROSS JOIN claims c2 ON c2.id = ce.claim_id \
                 CROSS JOIN messages m2 ON m2.id = c2.message_id \
                 WHERE ce.entity_id IN (SELECT unhex(value) FROM json_each(?1)) \
                 AND m2.sent_at < ?2 ORDER BY m2.sent_at DESC, c2.rowid LIMIT ?3 OFFSET ?4) \
                 ORDER BY m.sent_at DESC, c.rowid"
            } else {
                "JOIN messages m ON m.id = c.message_id WHERE m.sent_at < ?2 \
                 AND EXISTS (SELECT 1 FROM claim_entities ce WHERE ce.claim_id = c.id \
                 AND ce.entity_id IN (SELECT unhex(value) FROM json_each(?1))) \
                 ORDER BY m.sent_at DESC, c.rowid LIMIT ?3 OFFSET ?4"
            };
            claims(c, tail, params![ids, ts(before), limit, skip])
        })
    }

    async fn claim(&self, id: ClaimId) -> Result<Option<Claim>, StoreError> {
        self.read(|c| Ok(claims(c, "WHERE c.id = ?1", [id.0])?.pop()))
    }

    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError> {
        self.read(|c| claims(c, "WHERE c.message_id = ?1 ORDER BY c.rowid", [m.0]))
    }

    async fn relations_touching(&self, ids: &[ClaimId]) -> Result<Vec<Relation>, StoreError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        self.read(|c| {
            // In chunks: SQLite limits the parameters of a query. By rowid: no repeats, in write
            // order.
            let mut found = BTreeMap::new();
            for chunk in ids.chunks(CHUNK) {
                let list = placeholders(chunk.len());
                let mut st = c.prepare(&format!(
                    "SELECT rowid, id, kind, from_claim, to_claim, message_id, created_at \
                     FROM relations WHERE from_claim IN ({list}) OR to_claim IN ({list})"
                ))?;
                let rows = st.query_map(params_from_iter(chunk.iter().map(|id| id.0)), |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        Relation {
                            id: RelationId(r.get(1)?),
                            kind: get_word::<RelationKind>(r, 2)?,
                            from: ClaimId(r.get(3)?),
                            to: ClaimId(r.get(4)?),
                            message: MessageId(r.get(5)?),
                            created_at: get_ts(r, 6)?,
                        },
                    ))
                })?;
                for row in rows {
                    let (rowid, rel) = row?;
                    found.insert(rowid, rel);
                }
            }
            Ok(found.into_values().collect())
        })
    }

    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError> {
        self.read(|c| {
            let mut st = c.prepare_cached(
                "SELECT id, target_kind, target_id, at, author_provider, author_model \
                 FROM retractions ORDER BY rowid",
            )?;
            let out = st
                .query_map([], retraction_row)?
                .collect::<Result<_, _>>()?;
            Ok(out)
        })
    }

    async fn retractions_touching(
        &self,
        claims: &[ClaimId],
        relations: &[RelationId],
    ) -> Result<Vec<Retraction>, StoreError> {
        let claims = hex_list(claims.iter().map(|x| x.0));
        let relations = hex_list(relations.iter().map(|x| x.0));
        self.read(|c| {
            let mut st = c.prepare_cached(
                "WITH RECURSIVE hit(id) AS ( \
                   SELECT id FROM retractions WHERE target_kind = 'claim' \
                     AND target_id IN (SELECT unhex(value) FROM json_each(?1)) \
                   UNION SELECT id FROM retractions WHERE target_kind = 'relation' \
                     AND target_id IN (SELECT unhex(value) FROM json_each(?2)) \
                   UNION SELECT r.id FROM retractions r JOIN hit ON r.target_id = hit.id \
                     WHERE r.target_kind = 'retraction') \
                 SELECT id, target_kind, target_id, at, author_provider, author_model \
                 FROM retractions WHERE id IN hit ORDER BY rowid",
            )?;
            let out = st
                .query_map([claims, relations], retraction_row)?
                .collect::<Result<_, _>>()?;
            Ok(out)
        })
    }

    async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError> {
        self.write(|c| {
            check_retractions(c, rs, None)?;
            rs.iter()
                .try_for_each(|r| insert_retraction(c, self.device, r))
        })
    }

    async fn supersede_claim(&self, new: &Claim, relation: &Relation) -> Result<(), StoreError> {
        self.write(|c| {
            // Every cause of NotFound before any cause of Conflict.
            let mut known = exists(c, "SELECT 1 FROM claims WHERE id = ?1", [relation.to.0])?
                && message_exists(c, new.message)?;
            for e in &new.entities {
                known = known && exists(c, "SELECT 1 FROM entities WHERE id = ?1", [e.0])?;
            }
            if !known {
                return Err(StoreError::NotFound.into());
            }
            if relation.from != new.id || relation.kind != RelationKind::Supersedes {
                return Err(StoreError::Conflict.into());
            }
            // Repeated ids: the primary key gives Conflict.
            insert_claim(c, new)?;
            insert_relation(c, self.device, relation)
        })
    }

    async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError> {
        self.write(|c| {
            let known = exists(c, "SELECT 1 FROM claims WHERE id = ?1", [relation.to.0])?
                && message_exists(c, relation.message)?;
            if !known {
                return Err(StoreError::NotFound.into());
            }
            if relation.kind != RelationKind::Concludes || relation.from != relation.to {
                return Err(StoreError::Conflict.into());
            }
            // Repeated id: the primary key gives Conflict.
            insert_relation(c, self.device, relation)
        })
    }

    async fn search_text(
        &self,
        query: &str,
        mode: SearchMode,
        limit: usize,
    ) -> Result<Vec<Claim>, StoreError> {
        let Some(expr) = match_expr(query, mode) else {
            return Ok(vec![]);
        };
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.read(|c| {
            claims(
                c,
                // The search row is written with its item, in the same order: ordering by it lets
                // the index stop at the limit instead of sorting every match.
                "JOIN search ON search.rowid = c.search_rowid WHERE search MATCH ?1 \
                 ORDER BY search.rowid DESC LIMIT ?2",
                params![expr, limit],
            )
        })
    }

    async fn question(&self, id: QuestionId) -> Result<Question, StoreError> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT id, message_id, text, options_json FROM questions WHERE id = ?1",
                [id.0],
                question_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)?)
        })
    }

    async fn open_questions(&self) -> Result<Vec<Question>, StoreError> {
        self.read(|c| {
            let mut st = c.prepare(
                "SELECT q.id, q.message_id, q.text, q.options_json FROM questions q \
                 JOIN messages m ON m.id = q.message_id \
                 WHERE NOT EXISTS (SELECT 1 FROM question_resolutions r WHERE r.question_id = q.id) \
                 ORDER BY m.sent_at, q.rowid",
            )?;
            let out = st.query_map([], question_row)?.collect::<Result<_, _>>()?;
            Ok(out)
        })
    }

    async fn questions_of_message(&self, m: MessageId) -> Result<Vec<AskedQuestion>, StoreError> {
        self.read(|c| {
            let mut st = c.prepare(
                "SELECT q.id, q.message_id, q.text, q.options_json, r.question_id IS NOT NULL, \
                 r.answer, f.question_id IS NOT NULL, r.at FROM questions q \
                 LEFT JOIN question_resolutions r ON r.question_id = q.id \
                 LEFT JOIN question_followups f ON f.question_id = q.id \
                 WHERE q.message_id = ?1 ORDER BY q.rowid",
            )?;
            let out = st
                .query_map([m.0], |r| {
                    let resolved: bool = r.get(4)?;
                    let answer: Option<String> = r.get(5)?;
                    let followed_up: bool = r.get(6)?;
                    let resolution = if resolved {
                        let at = get_ts(r, 7)?;
                        Some(match answer {
                            Some(text) => Resolution::Answered {
                                text,
                                followed_up,
                                at,
                            },
                            None => Resolution::Dismissed { at },
                        })
                    } else {
                        None
                    };
                    Ok(AskedQuestion {
                        question: question_row(r)?,
                        resolution,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(out)
        })
    }

    async fn resolve_question(
        &self,
        id: QuestionId,
        answer: Option<&str>,
        retractions: &[Retraction],
        next: MessageState,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            let message: MessageId = c
                .query_row(
                    "SELECT message_id FROM questions WHERE id = ?1",
                    [id.0],
                    |r| Ok(MessageId(r.get(0)?)),
                )
                .optional()?
                .ok_or(StoreError::NotFound)?;
            if exists(
                c,
                "SELECT 1 FROM question_resolutions WHERE question_id = ?1",
                [id.0],
            )? {
                return Err(StoreError::Conflict.into());
            }
            check_retractions(c, retractions, None)?;
            c.execute(
                "INSERT INTO question_resolutions (question_id, device_id, answer, at) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![id.0, self.device.0, answer, ts(at)],
            )?;
            for r in retractions {
                insert_retraction(c, self.device, r)?;
            }
            insert_state(c, self.device, message, next, at)
        })
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.read(|c| {
            Ok(c.query_row(
                "SELECT value FROM settings WHERE key = ?1 ORDER BY at DESC, seq DESC LIMIT 1",
                [key],
                |r| r.get(0),
            )
            .optional()?)
        })
    }

    async fn set_setting(
        &self,
        key: &str,
        value: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            c.execute(
                "INSERT INTO settings (key, value, device_id, at) VALUES (?1, ?2, ?3, ?4)",
                params![key, value, self.device.0, ts(at)],
            )?;
            Ok(())
        })
    }

    async fn purge_message(
        &self,
        id: MessageId,
        at: DateTime<Utc>,
    ) -> Result<Vec<String>, StoreError> {
        self.with(|conn| {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let orphans = {
                let c: &Connection = &tx;
                let gone = load_message(c, id)?;
                let ids = |sql: &str| -> R<HashSet<Uuid>> {
                    let mut st = c.prepare(sql)?;
                    let v = st
                        .query_map([id.0], |r| r.get(0))?
                        .collect::<Result<_, _>>()?;
                    Ok(v)
                };
                let claims = ids("SELECT id FROM claims WHERE message_id = ?1")?;
                let relations = ids("SELECT r.id FROM relations r WHERE r.message_id = ?1 \
                 OR r.from_claim IN (SELECT id FROM claims WHERE message_id = ?1) \
                 OR r.to_claim IN (SELECT id FROM claims WHERE message_id = ?1)")?;
                // Cascading: the retraction that targeted another deleted retraction goes too.
                let mut st = c.prepare("SELECT id, target_kind, target_id FROM retractions")?;
                let all: Vec<(Uuid, String, Uuid)> = st
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<Result<_, _>>()?;
                let mut retractions: HashSet<Uuid> = HashSet::new();
                loop {
                    let before = retractions.len();
                    for (rid, kind, t) in &all {
                        let dangling = match kind.as_str() {
                            "claim" => claims.contains(t),
                            "relation" => relations.contains(t),
                            _ => retractions.contains(t),
                        };
                        if dangling {
                            retractions.insert(*rid);
                        }
                    }
                    if retractions.len() == before {
                        break;
                    }
                }

                for r in &retractions {
                    c.execute("DELETE FROM retractions WHERE id = ?1", [r])?;
                }
                for r in &relations {
                    c.execute("DELETE FROM relations WHERE id = ?1", [r])?;
                }
                c.execute(
                    "DELETE FROM search WHERE rowid IN \
                 (SELECT search_rowid FROM claims WHERE message_id = ?1)",
                    [id.0],
                )?;
                // People, topics, issues and PRs cited only by the deleted items go with them
                // (projects never).
                let cited: HashSet<Uuid> =
                    ids("SELECT DISTINCT ce.entity_id FROM claim_entities ce \
                     JOIN claims c ON c.id = ce.claim_id WHERE c.message_id = ?1")?;
                for claim in &claims {
                    c.execute("DELETE FROM claim_entities WHERE claim_id = ?1", [claim])?;
                }
                c.execute("DELETE FROM claims WHERE message_id = ?1", [id.0])?;
                let project = word(&EntityKind::Project)?;
                let mut cited: Vec<Uuid> = cited.into_iter().collect();
                cited.sort();
                for e in &cited {
                    let alone = exists(
                        c,
                        "SELECT 1 FROM entities WHERE id = ?1 AND kind <> ?2 \
                         AND NOT EXISTS (SELECT 1 FROM claim_entities WHERE entity_id = ?1)",
                        params![e, project],
                    )?;
                    if alone {
                        drop_entity(c, self.device, EntityId(*e))?;
                    }
                }
                let questions = "SELECT id FROM questions WHERE message_id = ?1";
                c.execute(
                    &format!("DELETE FROM question_followups WHERE question_id IN ({questions})"),
                    [id.0],
                )?;
                c.execute(
                    &format!("DELETE FROM question_resolutions WHERE question_id IN ({questions})"),
                    [id.0],
                )?;
                c.execute("DELETE FROM questions WHERE message_id = ?1", [id.0])?;
                c.execute("DELETE FROM message_status WHERE message_id = ?1", [id.0])?;
                c.execute(
                    "DELETE FROM message_attachments WHERE message_id = ?1",
                    [id.0],
                )?;
                let mut orphans: Vec<String> = Vec::new();
                for a in gone.attachments {
                    if !orphans.contains(&a.sha256)
                        && !exists(
                            c,
                            "SELECT 1 FROM message_attachments WHERE sha256 = ?1",
                            [&a.sha256],
                        )?
                    {
                        c.execute("DELETE FROM attachments WHERE sha256 = ?1", [&a.sha256])?;
                        orphans.push(a.sha256);
                    }
                }
                c.execute("DELETE FROM messages WHERE id = ?1", [id.0])?;
                c.execute(
                    "INSERT INTO purges (device_id, at) VALUES (?1, ?2)",
                    params![self.device.0, ts(at)],
                )?;
                orphans
            };
            tx.commit()?;
            // After the commit and still holding the connection: deletes only the files that still
            // have no row (another connection may have rewritten the attachment). Best effort:
            // whatever is left is swept on the next open.
            let _ = (|| -> R<()> {
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                for h in &orphans {
                    if !exists(&tx, "SELECT 1 FROM attachments WHERE sha256 = ?1", [h])? {
                        attachments::remove(&self.files, h);
                    }
                }
                tx.commit()?;
                Ok(())
            })();
            // Removes from the -wal the pages with the deleted text; with an active reader, it
            // stays owed.
            self.settle_wal(conn);
            Ok(orphans)
        })
    }

    async fn set_project_color(
        &self,
        project: EntityId,
        color: ProjectColor,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| colors::set(c, self.device, project, color, at))
    }

    async fn project_colors(&self) -> Result<HashMap<EntityId, ProjectColor>, StoreError> {
        self.read(colors::in_force)
    }

    async fn rename_project(
        &self,
        project: EntityId,
        name: &str,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            let is_project =
                load_entity(c, project)?.is_some_and(|e| e.kind == EntityKind::Project);
            if !is_project {
                return Err(StoreError::NotFound.into());
            }
            let root = Merges::load(c)?.resolve(project);
            let current = load_entity(c, root)?.ok_or(StoreError::NotFound)?;
            let elsewhere =
                entity_named(c, EntityKind::Project, name)?.is_some_and(|id| id != root);
            if current.is_inbox() || elsewhere {
                return Err(StoreError::Conflict.into());
            }
            if current.name != name {
                insert_name(c, self.device, root, name, Some(at))?;
            }
            Ok(())
        })
    }

    async fn set_project_excluded(
        &self,
        project: EntityId,
        excluded: bool,
        retractions: &[Retraction],
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            let is_project =
                load_entity(c, project)?.is_some_and(|e| e.kind == EntityKind::Project);
            if !is_project {
                return Err(StoreError::NotFound.into());
            }
            let merges = Merges::load(c)?;
            let root = merges.resolve(project);
            let current = load_entity(c, root)?.ok_or(StoreError::NotFound)?;
            let now_excluded = excluded_projects(c)?.contains_key(&root);
            // Every name that answers for the root (its own and those merged into it) must be free.
            if current.is_inbox() || now_excluded == excluded {
                return Err(StoreError::Conflict.into());
            }
            if !excluded {
                for id in project_ids(c)? {
                    if merges.resolve(id) == root
                        && let Some(e) = load_entity(c, id)?
                        && entity_named(c, EntityKind::Project, &e.name)?.is_some()
                    {
                        return Err(StoreError::NameTaken(e.name).into());
                    }
                }
            }
            check_retractions(c, retractions, None)?;
            for r in retractions {
                insert_retraction(c, self.device, r)?;
            }
            c.execute(
                "INSERT INTO project_exclusion_log (project_id, excluded, at, device_id) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![root.0, excluded, ts(at), self.device.0],
            )?;
            Ok(())
        })
    }

    async fn excluded_projects(&self) -> Result<Vec<(Entity, DateTime<Utc>)>, StoreError> {
        self.read(|c| {
            let mut out = Vec::new();
            for (id, at) in excluded_projects(c)? {
                if let Some(e) = load_entity(c, id)? {
                    out.push((e, at));
                }
            }
            out.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
            Ok(out)
        })
    }
}

fn retraction_row(r: &rusqlite::Row) -> rusqlite::Result<Retraction> {
    let kind: String = r.get(1)?;
    let id: Uuid = r.get(2)?;
    let target = match kind.as_str() {
        "claim" => RetractionTarget::Claim(ClaimId(id)),
        "relation" => RetractionTarget::Relation(RelationId(id)),
        "retraction" => RetractionTarget::Retraction(RetractionId(id)),
        _ => return Err(rusqlite::Error::InvalidColumnType(1, kind, Type::Text)),
    };
    Ok(Retraction {
        id: RetractionId(r.get(0)?),
        target,
        at: get_ts(r, 3)?,
        author: get_author(r, 4)?,
    })
}

/// An entity in fewer than one item in this many is read from its own index, not by walking the
/// messages (`claims_of_entity_before`).
const SPARSE: i64 = 50;

/// A JSON array of these ids in hex: one parameter (`unhex(value)` over `json_each`), however
/// many there are.
fn hex_list(ids: impl Iterator<Item = Uuid>) -> String {
    serde_json::Value::from(ids.map(|id| id.simple().to_string()).collect::<Vec<_>>()).to_string()
}

/// The entity ids that resolve to the same survivor as `e` (itself included).
fn entity_ids_of(c: &Connection, e: EntityId) -> R<Vec<EntityId>> {
    let merges = Merges::load(c)?;
    let target = merges.resolve(e);
    let mut st = c.prepare_cached("SELECT id FROM entities")?;
    let ids = st
        .query_map([], |r| r.get::<_, Uuid>(0))?
        .collect::<Result<Vec<Uuid>, _>>()?
        .into_iter()
        .map(EntityId)
        .filter(|&id| merges.resolve(id) == target)
        .collect();
    Ok(ids)
}
