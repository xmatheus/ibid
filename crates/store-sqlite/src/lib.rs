//! Adaptador SQLite das portas `Store` e `Repos`. Só INSERT, exceto em `purge_message` e no
//! cache do GitHub (`host_item`, `host_read`), que é sobrescrito.

mod attachments;
mod codec;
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

/// Versão 1; as migrações seguintes vêm depois dele.
const SCHEMA: &str = include_str!("schema.sql");
/// 1 → 2: ligações projeto↔repositório e cache do GitHub.
const GITHUB: &str = include_str!("migrations/002_github.sql");
const SCHEMA_VERSION: i64 = 2;
/// Espera por uma trava de outra conexão.
const BUSY: Duration = Duration::from_secs(5);
/// Checkpoint feito no caminho de uma escrita: não segura a store esperando um leitor.
const QUICK: Duration = Duration::from_millis(100);
/// Intervalo mínimo entre tentativas de um checkpoint devido: cada uma custa até `QUICK`.
const RETRY: Duration = Duration::from_secs(1);

pub struct SqliteStore {
    conn: Mutex<Connection>,
    device: DeviceId,
    files: PathBuf,
    /// Pasta temporária de `in_memory`: apagada no drop.
    owns_files: bool,
    /// Um purge não conseguiu zerar o -wal (havia leitor): quando foi a última tentativa.
    /// Só é lido e escrito com a conexão travada.
    checkpoint_owed: Mutex<Option<Instant>>,
}

impl SqliteStore {
    /// Abre ou cria o banco; os anexos ficam em `<db>.files/`, ao lado.
    pub fn open(db: &Path) -> Result<Self, StoreError> {
        refuse_foreign_file(db)?;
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

    fn setup(mut conn: Connection, files: PathBuf, in_memory: bool) -> R<Self> {
        conn.busy_timeout(BUSY)?;
        // Primeira leitura: arquivo que não é banco falha aqui, antes de qualquer escrita.
        // Numa consulta só (um instante): versão e quantos objetos (tabelas, views, índices) o
        // arquivo já tem.
        let (version, objects): (i64, i64) = conn.query_row(
            "SELECT (SELECT user_version FROM pragma_user_version), \
             (SELECT count(*) FROM sqlite_master)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if version > SCHEMA_VERSION {
            return Err(newer(version).into());
        }
        // Banco de outro programa (versão 0, mas com algum objeto): o esquema nosso não vai nele.
        if version == 0 && objects > 0 {
            return Err(StoreError::NotADatabase.into());
        }
        conn.pragma_update(None, "foreign_keys", true)?;
        // Apagado vira zeros no arquivo, não espaço livre com o conteúdo antigo.
        conn.pragma_update(None, "secure_delete", true)?;
        let mode = wal(&conn)?;
        if !in_memory && !mode.eq_ignore_ascii_case("wal") {
            return Err(
                StoreError::Backend(format!("journal_mode ficou {mode:?}, não wal")).into(),
            );
        }
        // Duas aberturas ao mesmo tempo: só uma cria ou migra o esquema; a outra relê a versão
        // e segue. Esquema, migrações e versão nova numa transação só.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found = user_version(&tx)?;
        match found {
            0 => {
                tx.execute_batch(SCHEMA)?;
                tx.execute(
                    "INSERT INTO device (id) VALUES (?1)",
                    [DeviceId::new(Utc::now()).0],
                )?;
                tx.execute_batch(GITHUB)?;
            }
            1 => tx.execute_batch(GITHUB)?,
            SCHEMA_VERSION => {}
            v => return Err(newer(v).into()),
        }
        if found != SCHEMA_VERSION {
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        tx.commit()?;
        let device = DeviceId(conn.query_row("SELECT id FROM device", [], |r| r.get(0))?);
        std::fs::create_dir_all(&files)?;
        // Sob a trava de escrita: nenhuma gravação de anexo está no meio do caminho.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        attachments::sweep(&files, |name| {
            exists(&tx, "SELECT 1 FROM attachments WHERE sha256 = ?1", [name]).map_err(|E(e)| e)
        })?;
        tx.commit()?;
        // Restos de um purge anterior (checkpoint que ficou devendo) saem do -wal aqui; com um
        // leitor de outra conexão, não espera: fica devendo para as próximas escritas.
        let owed = (!checkpoint(&conn, QUICK)).then(Instant::now);
        Ok(Self {
            conn: Mutex::new(conn),
            device,
            files,
            owns_files: in_memory,
            checkpoint_owed: Mutex::new(owed),
        })
    }

    /// Quanto esperar por uma trava de outra conexão antes de falhar (5 s ao abrir). Os testes
    /// que simulam um banco travado encurtam.
    pub fn set_busy_timeout(&self, wait: Duration) -> Result<(), StoreError> {
        self.with(|c| Ok(c.busy_timeout(wait)?))
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn with<T>(&self, f: impl FnOnce(&mut Connection) -> R<T>) -> Result<T, StoreError> {
        f(&mut self.conn()).map_err(|E(e)| e)
    }

    /// Leitura em várias consultas, numa transação: vê um estado só.
    fn read<T>(&self, f: impl FnOnce(&Connection) -> R<T>) -> Result<T, StoreError> {
        self.with(|c| {
            let tx = c.transaction()?;
            let out = f(&tx)?;
            tx.commit()?;
            Ok(out)
        })
    }

    /// Uma transação: grava só se `f` termina sem erro. Depois, paga um checkpoint devido.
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

    /// Tenta zerar o -wal sem esperar muito; se não deu, fica devendo para a próxima escrita.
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

/// Liga o WAL. A troca de modo devolve "busy" na hora, sem o busy_timeout: tenta de novo
/// com espera crescente até o mesmo prazo. Já em WAL, nem tenta.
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

/// `wal_checkpoint(TRUNCATE)` com espera de no máximo `timeout`. true se o -wal ficou vazio.
/// Com um leitor ativo o SQLite não trunca: devolve busy = 1 na linha, não erro.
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

/// Arquivo que existe, não está vazio e não começa com o cabeçalho do SQLite não é nosso:
/// o SQLite o reescreveria ao abrir, então a recusa vem antes de qualquer abertura.
fn refuse_foreign_file(db: &Path) -> Result<(), StoreError> {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(db) else {
        return Ok(()); // não existe (ou não abre): o SQLite decide e reporta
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
