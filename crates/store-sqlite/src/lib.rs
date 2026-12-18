//! Adaptador SQLite da porta `Store`. Só INSERT, exceto em `purge_message`.

mod attachments;

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use ibid_core::ids::{
    ClaimId, DeviceId, EntityId, MessageId, QuestionId, RelationId, RetractionId,
};
use ibid_core::model::{
    AttachmentRef, Author, Claim, Entity, EntityKind, Message, MessageState, Question, Relation,
    RelationKind, Retraction, RetractionTarget,
};
use ibid_core::ports::{AskedQuestion, Resolution, Store, StoreError, StructureBatch};
use rusqlite::types::Type;
use rusqlite::{
    Connection, OptionalExtension, Params, Row, TransactionBehavior, ffi, params, params_from_iter,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

const SCHEMA: &str = include_str!("schema.sql");
const SCHEMA_VERSION: i64 = 1;

pub struct SqliteStore {
    conn: Mutex<Connection>,
    device: DeviceId,
    files: PathBuf,
    /// Pasta temporária de `in_memory`: apagada no drop.
    owns_files: bool,
}

/// Erro interno: deixa `?` converter erros do SQLite, de E/S e de JSON.
struct E(StoreError);

impl From<StoreError> for E {
    fn from(e: StoreError) -> Self {
        Self(e)
    }
}

impl From<rusqlite::Error> for E {
    /// Só as violações de restrição em que o esquema se apoia viram Conflict/NotFound.
    fn from(e: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(f, _) = &e {
            match f.extended_code.get() {
                ffi::SQLITE_CONSTRAINT_PRIMARYKEY | ffi::SQLITE_CONSTRAINT_UNIQUE => {
                    return Self(StoreError::Conflict);
                }
                ffi::SQLITE_CONSTRAINT_FOREIGNKEY => return Self(StoreError::NotFound),
                _ => {}
            }
        }
        Self(StoreError::Backend(e.to_string()))
    }
}

impl From<serde_json::Error> for E {
    fn from(e: serde_json::Error) -> Self {
        Self(StoreError::Backend(e.to_string()))
    }
}

impl From<std::io::Error> for E {
    fn from(e: std::io::Error) -> Self {
        Self(StoreError::Backend(e.to_string()))
    }
}

type R<T> = Result<T, E>;

/// Instante com largura fixa: a ordem do texto é a ordem do tempo.
fn ts(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Nanos, true)
}

/// Enum como texto: palavra solta ("decision") ou JSON quando tem dados.
fn word<T: Serialize>(v: &T) -> R<String> {
    Ok(match serde_json::to_value(v)? {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    })
}

fn bad(i: usize, e: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(i, Type::Text, Box::new(e))
}

fn get_word<T: DeserializeOwned>(r: &Row, i: usize) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_str(&s)
        .or_else(|_| serde_json::from_value(serde_json::Value::String(s)))
        .map_err(|e| bad(i, e))
}

fn get_ts(r: &Row, i: usize) -> rusqlite::Result<DateTime<Utc>> {
    let s: String = r.get(i)?;
    DateTime::parse_from_rfc3339(&s)
        .map(|d| d.to_utc())
        .map_err(|e| bad(i, e))
}

/// Colunas i e i+1 (provedor, modelo); nulas = usuário.
fn get_author(r: &Row, i: usize) -> rusqlite::Result<Author> {
    Ok(match (r.get(i)?, r.get(i + 1)?) {
        (Some(provider), Some(model)) => Author::Model { provider, model },
        _ => Author::User,
    })
}

fn author(a: &Author) -> (Option<&str>, Option<&str>) {
    match a {
        Author::User => (None, None),
        Author::Model { provider, model } => (Some(provider), Some(model)),
    }
}

fn target(t: RetractionTarget) -> (&'static str, Uuid) {
    match t {
        RetractionTarget::Claim(id) => ("claim", id.0),
        RetractionTarget::Relation(id) => ("relation", id.0),
        RetractionTarget::Retraction(id) => ("retraction", id.0),
    }
}

/// `?1, ?2, ...`: a mesma lista pode aparecer duas vezes na consulta.
fn placeholders(n: usize) -> String {
    (1..=n)
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn exists(c: &Connection, sql: &str, p: impl Params) -> R<bool> {
    Ok(c.query_row(&format!("SELECT EXISTS({sql})"), p, |r| r.get(0))?)
}

fn message_exists(c: &Connection, id: MessageId) -> R<bool> {
    exists(c, "SELECT 1 FROM messages WHERE id = ?1", [id.0])
}

fn load_message(c: &Connection, id: MessageId) -> R<Message> {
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

/// Último registro por `at`; empate, o gravado por último. Sem registro: Waiting.
fn state(c: &Connection, id: MessageId) -> R<MessageState> {
    Ok(c.query_row(
        "SELECT state FROM message_status WHERE message_id = ?1 ORDER BY at DESC, seq DESC LIMIT 1",
        [id.0],
        |r| get_word(r, 0),
    )
    .optional()?
    .unwrap_or(MessageState::Waiting))
}

fn insert_state(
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

const CLAIM: &str = "SELECT c.id, c.device_id, c.message_id, c.kind, c.text, c.created_at, c.due, \
                     c.author_provider, c.author_model, c.pending_on FROM claims c";

/// Itens na ordem de `tail`, cada um com suas entidades na ordem original.
fn claims(c: &Connection, tail: &str, p: impl Params) -> R<Vec<Claim>> {
    let mut st = c.prepare(&format!("{CLAIM} {tail}"))?;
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

fn insert_claim(c: &Connection, claim: &Claim) -> R<()> {
    let (provider, model) = author(&claim.author);
    c.execute(
        "INSERT INTO claims (id, device_id, message_id, kind, text, created_at, due, \
         author_provider, author_model, pending_on) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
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
        ],
    )?;
    for (i, e) in claim.entities.iter().enumerate() {
        c.execute(
            "INSERT INTO claim_entities (claim_id, position, entity_id, device_id) \
             VALUES (?1, ?2, ?3, ?4)",
            params![claim.id.0, i as i64, e.0, claim.device.0],
        )?;
    }
    c.execute(
        "INSERT INTO search (text, ref) VALUES (?1, ?2)",
        params![claim.text, claim.id.0],
    )?;
    Ok(())
}

fn insert_relation(c: &Connection, device: DeviceId, r: &Relation) -> R<()> {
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

fn insert_retraction(c: &Connection, device: DeviceId, r: &Retraction) -> R<()> {
    let (kind, id) = target(r.target);
    let (provider, model) = author(&r.author);
    c.execute(
        "INSERT INTO retractions (id, device_id, target_kind, target_id, at, author_provider, \
         author_model) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![r.id.0, device.0, kind, id, ts(r.at), provider, model],
    )?;
    Ok(())
}

fn entity_taken(c: &Connection, e: &Entity) -> R<bool> {
    exists(
        c,
        "SELECT 1 FROM entities WHERE id = ?1 OR (kind = ?2 AND name_key = ?3)",
        params![e.id.0, word(&e.kind)?, e.name.to_lowercase()],
    )
}

fn insert_entity(c: &Connection, device: DeviceId, e: &Entity) -> R<()> {
    c.execute(
        "INSERT INTO entities (id, device_id, kind, name, name_key) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            e.id.0,
            device.0,
            word(&e.kind)?,
            e.name,
            e.name.to_lowercase()
        ],
    )?;
    Ok(())
}

fn entity_row(r: &Row) -> rusqlite::Result<Entity> {
    Ok(Entity {
        id: EntityId(r.get(0)?),
        kind: get_word(r, 1)?,
        name: r.get(2)?,
    })
}

fn load_entity(c: &Connection, id: EntityId) -> R<Option<Entity>> {
    Ok(c.query_row(
        "SELECT id, kind, name FROM entities WHERE id = ?1",
        [id.0],
        entity_row,
    )
    .optional()?)
}

/// Fusões em ordem de gravação: (de, para).
struct Merges(Vec<(EntityId, EntityId)>);

impl Merges {
    fn load(c: &Connection) -> R<Self> {
        let mut st = c.prepare_cached("SELECT from_id, into_id FROM entity_merges ORDER BY seq")?;
        let v = st
            .query_map([], |r| Ok((EntityId(r.get(0)?), EntityId(r.get(1)?))))?
            .collect::<Result<_, _>>()?;
        Ok(Self(v))
    }

    /// A cadeia a partir de `id`, ele incluso; vale a fusão mais recente de cada um; para ao revisitar.
    fn chain(&self, mut id: EntityId) -> Vec<EntityId> {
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

    fn resolve(&self, id: EntityId) -> EntityId {
        *self.chain(id).last().unwrap_or(&id)
    }
}

/// Conflict se um id já existe ou se repete na lista; NotFound se um alvo não está
/// gravado nem é criado no mesmo `batch`.
fn check_retractions(c: &Connection, rs: &[Retraction], batch: Option<&StructureBatch>) -> R<()> {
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

fn question_row(r: &Row) -> rusqlite::Result<Question> {
    let options: String = r.get(3)?;
    Ok(Question {
        id: QuestionId(r.get(0)?),
        message: MessageId(r.get(1)?),
        text: r.get(2)?,
        options: serde_json::from_str(&options).map_err(|e| bad(3, e))?,
    })
}

/// Palavras de letras e dígitos, cada uma como prefixo entre aspas, unidas por OR.
/// Nunca passa texto do usuário cru ao MATCH. None se não há palavra.
fn match_expr(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" OR "))
}

impl SqliteStore {
    /// Abre ou cria o banco; os anexos ficam em `<db>.files/`, ao lado.
    pub fn open(db: &Path) -> Result<Self, StoreError> {
        let mut files = db.as_os_str().to_owned();
        files.push(".files");
        let conn = Connection::open(db).map_err(|e| E::from(e).0)?;
        Self::setup(conn, files.into(), false).map_err(|E(e)| e)
    }

    /// Banco em memória; anexos numa pasta temporária apagada no drop.
    pub fn in_memory() -> Result<Self, StoreError> {
        let files = std::env::temp_dir().join(attachments::unique("ibid-anexos"));
        let conn = Connection::open_in_memory().map_err(|e| E::from(e).0)?;
        Self::setup(conn, files, true).map_err(|E(e)| e)
    }

    fn setup(mut conn: Connection, files: PathBuf, owns_files: bool) -> R<Self> {
        // Primeira leitura: arquivo que não é banco falha aqui, antes de qualquer escrita.
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(StoreError::Backend(format!(
                "esquema {version} é mais novo que o suportado ({SCHEMA_VERSION})"
            ))
            .into());
        }
        conn.pragma_update(None, "foreign_keys", true)?;
        let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        if version == 0 {
            let tx = conn.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.execute(
                "INSERT INTO device (id) VALUES (?1)",
                [DeviceId::new(Utc::now()).0],
            )?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        let device = DeviceId(conn.query_row("SELECT id FROM device", [], |r| r.get(0))?);
        std::fs::create_dir_all(&files)?;
        Ok(Self {
            conn: Mutex::new(conn),
            device,
            files,
            owns_files,
        })
    }

    /// Apaga os arquivos dos anexos; arquivo já ausente não é erro.
    pub fn remove_files(&self, sha256: &[String]) -> Result<(), StoreError> {
        sha256
            .iter()
            .try_for_each(|h| attachments::remove(&self.files, h))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with<T>(&self, f: impl FnOnce(&mut Connection) -> R<T>) -> Result<T, StoreError> {
        f(&mut self.conn()).map_err(|E(e)| e)
    }

    /// Uma transação: grava só se `f` termina sem erro.
    fn write<T>(&self, f: impl FnOnce(&Connection) -> R<T>) -> Result<T, StoreError> {
        self.with(|c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = f(&tx)?;
            tx.commit()?;
            Ok(out)
        })
    }
}

impl Drop for SqliteStore {
    fn drop(&mut self) {
        if self.owns_files {
            let _ = std::fs::remove_dir_all(&self.files);
        }
    }
}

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
            return Err(StoreError::Backend(format!(
                "nome de anexo inválido: {:?}",
                a.sha256
            )));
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
                // Mesmo sha256, mesmo conteúdo: o arquivo só é escrito na primeira vez.
                let fresh = c.execute(
                    "INSERT OR IGNORE INTO attachments (sha256, device_id) VALUES (?1, ?2)",
                    params![a.sha256, self.device.0],
                )?;
                if fresh == 1 {
                    // Renomeado antes do commit: linha gravada implica arquivo no lugar.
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
        self.with(|c| {
            if !exists(c, "SELECT 1 FROM attachments WHERE sha256 = ?1", [sha256])? {
                return Err(StoreError::NotFound.into());
            }
            Ok(attachments::read(&self.files, sha256)?)
        })
    }

    async fn message(&self, id: MessageId) -> Result<Message, StoreError> {
        self.with(|c| load_message(c, id))
    }

    async fn message_state(&self, id: MessageId) -> Result<MessageState, StoreError> {
        self.with(|c| {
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
        self.with(|c| {
            let waiting = word(&MessageState::Waiting)?;
            let id = c
                .query_row(
                    "SELECT m.id FROM messages m WHERE COALESCE((SELECT s.state FROM message_status s \
                     WHERE s.message_id = m.id ORDER BY s.at DESC, s.seq DESC LIMIT 1), ?1) = ?1 \
                     ORDER BY m.sent_at, m.rowid LIMIT 1",
                    [waiting],
                    |r| Ok(MessageId(r.get(0)?)),
                )
                .optional()?;
            id.map(|id| load_message(c, id)).transpose()
        })
    }

    async fn commit_batch(&self, b: &StructureBatch) -> Result<(), StoreError> {
        self.write(|c| {
            if !message_exists(c, b.message)? {
                return Err(StoreError::NotFound.into());
            }
            let allowed = match b.answers {
                // Lote comum não retrata: retratações só no complemento de uma resposta.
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
            if !allowed || foreign || taken {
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
            Ok(())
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
        self.with(|c| {
            let found: Option<EntityId> = c
                .query_row(
                    "SELECT id FROM entities WHERE kind = ?1 AND name_key = ?2",
                    params![word(&kind)?, name.to_lowercase()],
                    |r| Ok(EntityId(r.get(0)?)),
                )
                .optional()?;
            match found {
                Some(id) => load_entity(c, Merges::load(c)?.resolve(id)),
                None => Ok(None),
            }
        })
    }

    /// Sem as que foram fundidas em outra.
    async fn entities(&self, kind: EntityKind) -> Result<Vec<Entity>, StoreError> {
        self.with(|c| {
            let merges = Merges::load(c)?;
            let mut st =
                c.prepare("SELECT id, kind, name FROM entities WHERE kind = ?1 ORDER BY rowid")?;
            let all: Vec<Entity> = st
                .query_map([word(&kind)?], entity_row)?
                .collect::<Result<_, _>>()?;
            Ok(all
                .into_iter()
                .filter(|e| merges.resolve(e.id) == e.id)
                .collect())
        })
    }

    async fn entity(&self, id: EntityId) -> Result<Option<Entity>, StoreError> {
        self.with(|c| load_entity(c, id))
    }

    async fn merge_entities(
        &self,
        from: EntityId,
        into: EntityId,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        self.write(|c| {
            for id in [from, into] {
                if !exists(c, "SELECT 1 FROM entities WHERE id = ?1", [id.0])? {
                    return Err(StoreError::NotFound.into());
                }
            }
            // Ciclo: a cadeia a partir de `into` já chega em `from` (inclui from == into).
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
        self.with(|c| {
            let merges = Merges::load(c)?;
            let target = merges.resolve(e);
            let mut st = c.prepare("SELECT id FROM entities")?;
            let ids: Vec<Uuid> = st
                .query_map([], |r| r.get(0))?
                .collect::<Result<Vec<Uuid>, _>>()?
                .into_iter()
                .filter(|&id| merges.resolve(EntityId(id)) == target)
                .collect();
            if ids.is_empty() {
                return Ok(vec![]);
            }
            claims(
                c,
                &format!(
                    "WHERE EXISTS (SELECT 1 FROM claim_entities ce WHERE ce.claim_id = c.id \
                     AND ce.entity_id IN ({})) ORDER BY c.rowid",
                    placeholders(ids.len())
                ),
                params_from_iter(ids),
            )
        })
    }

    async fn claim(&self, id: ClaimId) -> Result<Option<Claim>, StoreError> {
        self.with(|c| Ok(claims(c, "WHERE c.id = ?1", [id.0])?.pop()))
    }

    async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError> {
        self.with(|c| claims(c, "WHERE c.message_id = ?1 ORDER BY c.rowid", [m.0]))
    }

    async fn relations_touching(&self, ids: &[ClaimId]) -> Result<Vec<Relation>, StoreError> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        self.with(|c| {
            let list = placeholders(ids.len());
            let mut st = c.prepare(&format!(
                "SELECT id, kind, from_claim, to_claim, message_id, created_at FROM relations \
                 WHERE from_claim IN ({list}) OR to_claim IN ({list}) ORDER BY rowid"
            ))?;
            let out = st
                .query_map(params_from_iter(ids.iter().map(|id| id.0)), |r| {
                    Ok(Relation {
                        id: RelationId(r.get(0)?),
                        kind: get_word::<RelationKind>(r, 1)?,
                        from: ClaimId(r.get(2)?),
                        to: ClaimId(r.get(3)?),
                        message: MessageId(r.get(4)?),
                        created_at: get_ts(r, 5)?,
                    })
                })?
                .collect::<Result<_, _>>()?;
            Ok(out)
        })
    }

    async fn retractions(&self) -> Result<Vec<Retraction>, StoreError> {
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT id, target_kind, target_id, at, author_provider, author_model \
                 FROM retractions ORDER BY rowid",
            )?;
            let out = st
                .query_map([], |r| {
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
                })?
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
            // Toda causa de NotFound antes de qualquer causa de Conflict.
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
            // Ids repetidos: a chave primária dá Conflict.
            insert_claim(c, new)?;
            insert_relation(c, self.device, relation)
        })
    }

    async fn search_text(&self, query: &str, limit: usize) -> Result<Vec<Claim>, StoreError> {
        let Some(expr) = match_expr(query) else {
            return Ok(vec![]);
        };
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        self.with(|c| {
            claims(
                c,
                "JOIN search s ON s.ref = c.id WHERE search MATCH ?1 ORDER BY c.rowid LIMIT ?2",
                params![expr, limit],
            )
        })
    }

    async fn question(&self, id: QuestionId) -> Result<Question, StoreError> {
        self.with(|c| {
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
        self.with(|c| {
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
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT q.id, q.message_id, q.text, q.options_json, r.question_id IS NOT NULL, \
                 r.answer, f.question_id IS NOT NULL FROM questions q \
                 LEFT JOIN question_resolutions r ON r.question_id = q.id \
                 LEFT JOIN question_followups f ON f.question_id = q.id \
                 WHERE q.message_id = ?1 ORDER BY q.rowid",
            )?;
            let out = st
                .query_map([m.0], |r| {
                    let resolved: bool = r.get(4)?;
                    let answer: Option<String> = r.get(5)?;
                    let followed_up: bool = r.get(6)?;
                    Ok(AskedQuestion {
                        question: question_row(r)?,
                        resolution: resolved.then_some(match answer {
                            Some(text) => Resolution::Answered { text, followed_up },
                            None => Resolution::Dismissed,
                        }),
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
        self.with(|c| {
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
        let orphans = self.write(|c| {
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
            // Em cascata: some também a retratação que mirava outra retratação apagada.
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
            for claim in &claims {
                c.execute("DELETE FROM search WHERE ref = ?1", [claim])?;
                c.execute("DELETE FROM claim_entities WHERE claim_id = ?1", [claim])?;
            }
            c.execute("DELETE FROM claims WHERE message_id = ?1", [id.0])?;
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
            Ok(orphans)
        })?;
        // Depois do commit: as linhas já sumiram; um arquivo que sobrar é inalcançável.
        let _ = self.remove_files(&orphans);
        Ok(orphans)
    }
}
