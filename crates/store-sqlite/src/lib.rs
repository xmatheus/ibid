//! SQLite adapter for the `Store` and `Repos` ports. INSERT only, except in `purge_message` and
//! in the GitHub cache (`host_item`, `host_read`), which is overwritten.

mod attachments;
mod codec;
mod colors;
mod merges;
mod repos;
mod rows;
mod store;

use crate::codec::*;
use crate::rows::exists;
use chrono::Utc;
use ibid_core::ids::DeviceId;
use ibid_core::ports::StoreError;
use rusqlite::{Connection, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Version 1; the following migrations come after it.
const SCHEMA: &str = include_str!("schema.sql");
/// 1 → 2: project↔repository links and the GitHub cache.
const GITHUB: &str = include_str!("migrations/002_github.sql");
/// 2 → 3: the colour of each project's icon.
const COLORS: &str = include_str!("migrations/003_project_colors.sql");
/// Version 4.
const NAMES: &str = include_str!("migrations/004_project_names.sql");
/// Version 5.
const EXCLUSIONS: &str = include_str!("migrations/005_project_exclusions.sql");
/// Version 6.
const CAPS: &str = include_str!("migrations/006_host_caps.sql");
/// Version 7; the words of the titles already cached are written by `repos::fill_title_words`.
const BOUNDED: &str = include_str!("migrations/007_bounded_reads.sql");
/// Version 8.
const OPEN_ITEMS: &str = include_str!("migrations/008_open_items.sql");
/// Version 9.
const REPO_ACCOUNTS: &str = include_str!("migrations/009_repo_accounts.sql");
const SCHEMA_VERSION: i64 = 9;
/// Wait for a lock held by another connection.
const BUSY: Duration = Duration::from_secs(5);
/// Checkpoint done on the path of a write: does not hold the store waiting for a reader.
const QUICK: Duration = Duration::from_millis(100);
/// Minimum interval between attempts at an owed checkpoint: each one costs up to `QUICK`.
const RETRY: Duration = Duration::from_secs(1);

pub struct SqliteStore {
    conn: Mutex<Connection>,
    device: DeviceId,
    files: PathBuf,
    /// Temporary folder of `in_memory`: deleted on drop.
    owns_files: bool,
    /// A purge could not zero the -wal (there was a reader): when the last attempt was.
    /// Only read and written with the connection locked.
    checkpoint_owed: Mutex<Option<Instant>>,
}

impl SqliteStore {
    /// Opens or creates the database; attachments live in `<db>.files/`, next to it.
    pub fn open(db: &Path) -> Result<Self, StoreError> {
        refuse_foreign_file(db)?;
        let mut files = db.as_os_str().to_owned();
        files.push(".files");
        let conn = Connection::open(db).map_err(|e| E::from(e).0)?;
        Self::setup(conn, files.into(), false).map_err(|E(e)| e)
    }

    /// In-memory database; attachments in a temporary folder deleted on drop.
    pub fn in_memory() -> Result<Self, StoreError> {
        let files = std::env::temp_dir().join(attachments::unique("ibid-anexos"));
        let conn = Connection::open_in_memory().map_err(|e| E::from(e).0)?;
        Self::setup(conn, files, true).map_err(|E(e)| e)
    }

    fn setup(mut conn: Connection, files: PathBuf, in_memory: bool) -> R<Self> {
        conn.busy_timeout(BUSY)?;
        // The reads keep their statements prepared between calls.
        conn.set_prepared_statement_cache_capacity(64);
        // First read: a file that is not a database fails here, before any write.
        // In a single query (one instant): the version and how many objects (tables, views,
        // indexes) the file already has.
        let (version, objects): (i64, i64) = conn.query_row(
            "SELECT (SELECT user_version FROM pragma_user_version), \
             (SELECT count(*) FROM sqlite_master)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if version > SCHEMA_VERSION {
            return Err(newer(version).into());
        }
        // Database from another program (version 0, but with some object): our schema does not
        // go in it.
        if version == 0 && objects > 0 {
            return Err(StoreError::NotADatabase.into());
        }
        conn.pragma_update(None, "foreign_keys", true)?;
        // Deleted data becomes zeros in the file, not free space holding the old content.
        conn.pragma_update(None, "secure_delete", true)?;
        let mode = wal(&conn)?;
        if !in_memory && !mode.eq_ignore_ascii_case("wal") {
            return Err(
                StoreError::Backend(format!("journal_mode stayed {mode:?}, not wal")).into(),
            );
        }
        // Two opens at the same time: only one creates or migrates the schema; the other rereads
        // the version and moves on. Schema, migrations and the new version in a single transaction.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found = user_version(&tx)?;
        if found > SCHEMA_VERSION {
            return Err(newer(found).into());
        }
        if found == 0 {
            tx.execute_batch(SCHEMA)?;
            tx.execute(
                "INSERT INTO device (id) VALUES (?1)",
                [DeviceId::new(Utc::now()).0],
            )?;
        }
        // Each version's migration, in order, from the one after the file's.
        for (version, sql) in [
            (2, GITHUB),
            (3, COLORS),
            (4, NAMES),
            (5, EXCLUSIONS),
            (6, CAPS),
            (7, BOUNDED),
            (8, OPEN_ITEMS),
            (9, REPO_ACCOUNTS),
        ] {
            if found < version {
                tx.execute_batch(sql)?;
            }
        }
        if found < 7 {
            repos::fill_title_words(&tx)?;
        }
        if found != SCHEMA_VERSION {
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;
        let device = DeviceId(conn.query_row("SELECT id FROM device", [], |r| r.get(0))?);
        std::fs::create_dir_all(&files)?;
        // Under the write lock: no attachment write is halfway through.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        attachments::sweep(&files, |name| {
            exists(&tx, "SELECT 1 FROM attachments WHERE sha256 = ?1", [name]).map_err(|E(e)| e)
        })?;
        tx.commit()?;
        // Leftovers of a previous purge (an owed checkpoint) leave the -wal here; with a reader
        // on another connection, it does not wait: it stays owed for the next writes.
        let owed = (!checkpoint(&conn, QUICK)).then(Instant::now);
        Ok(Self {
            conn: Mutex::new(conn),
            device,
            files,
            owns_files: in_memory,
            checkpoint_owed: Mutex::new(owed),
        })
    }

    /// Where an attachment's bytes sit on disk, for a program that hands them on (`ibid read`).
    pub fn attachment_file(&self, sha256: &str) -> Result<PathBuf, StoreError> {
        attachments::path(&self.files, sha256)
    }

    /// How long to wait for a lock held by another connection before failing (5 s on open). Tests
    /// that simulate a locked database shorten it.
    pub fn set_busy_timeout(&self, wait: Duration) -> Result<(), StoreError> {
        self.with(|c| Ok(c.busy_timeout(wait)?))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with<T>(&self, f: impl FnOnce(&mut Connection) -> R<T>) -> Result<T, StoreError> {
        f(&mut self.conn()).map_err(|E(e)| e)
    }

    /// Read across several queries, in one transaction: sees a single state.
    fn read<T>(&self, f: impl FnOnce(&Connection) -> R<T>) -> Result<T, StoreError> {
        self.with(|c| {
            let tx = c.transaction()?;
            let out = f(&tx)?;
            tx.commit()?;
            Ok(out)
        })
    }

    /// One transaction: writes only if `f` finishes without error. Then pays an owed checkpoint.
    fn write<T>(&self, f: impl FnOnce(&Connection) -> R<T>) -> Result<T, StoreError> {
        self.with(|c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let out = f(&tx)?;
            tx.commit()?;
            if self.owed().is_some_and(|last| last.elapsed() >= RETRY) {
                self.settle_wal(c);
            }
            Ok(out)
        })
    }

    /// Tries to zero the -wal without waiting long; if it did not work, stays owed for the next
    /// write.
    fn settle_wal(&self, c: &Connection) {
        let owed = (!checkpoint(c, QUICK)).then(Instant::now);
        *self
            .checkpoint_owed
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = owed;
    }

    fn owed(&self) -> Option<Instant> {
        *self
            .checkpoint_owed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}

/// Turns on the WAL. The mode switch returns "busy" right away, without the busy_timeout: retries
/// with growing waits up to the same deadline. Already in WAL, it does not even try.
fn wal(c: &Connection) -> R<String> {
    let mode: String = c.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    if mode.eq_ignore_ascii_case("wal") {
        return Ok(mode);
    }
    let deadline = Instant::now() + BUSY;
    let mut pause = Duration::from_millis(1);
    loop {
        match c.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0)) {
            Err(e) if busy(&e) && Instant::now() < deadline => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(50));
            }
            other => return Ok(other?),
        }
    }
}

fn busy(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

/// `wal_checkpoint(TRUNCATE)` waiting at most `timeout`. true if the -wal ended up empty.
/// With an active reader SQLite does not truncate: it returns busy = 1 in the row, not an error.
fn checkpoint(c: &Connection, timeout: Duration) -> bool {
    let done = c.busy_timeout(timeout).is_ok()
        && c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
            r.get::<_, i64>(0)
        })
        .is_ok_and(|busy| busy == 0);
    let _ = c.busy_timeout(BUSY);
    done
}

fn user_version(c: &Connection) -> R<i64> {
    Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

fn newer(version: i64) -> StoreError {
    StoreError::NewerVersion {
        found: u32::try_from(version).unwrap_or(u32::MAX),
        supported: SCHEMA_VERSION as u32,
    }
}

/// A file that exists, is not empty and does not start with the SQLite header is not ours:
/// SQLite would rewrite it on open, so the refusal comes before any open.
fn refuse_foreign_file(db: &Path) -> Result<(), StoreError> {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(db) else {
        return Ok(()); // does not exist (or does not open): SQLite decides and reports
    };
    let mut head = Vec::with_capacity(16);
    f.by_ref()
        .take(16)
        .read_to_end(&mut head)
        .map_err(|e| StoreError::Backend(e.to_string()))?;
    if head.is_empty() || head == b"SQLite format 3\0" {
        Ok(())
    } else {
        Err(StoreError::NotADatabase)
    }
}

impl Drop for SqliteStore {
    fn drop(&mut self) {
        if self.owns_files {
            let _ = std::fs::remove_dir_all(&self.files);
        }
    }
}
