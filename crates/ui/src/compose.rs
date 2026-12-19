//! Raiz de composição: onde o banco é encontrado e aberto, e o relógio do sistema.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Local, NaiveDate, Utc};
use ibid_core::ports::{Clock, StoreError};
use ibid_store_sqlite::SqliteStore;

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate {
        at.with_timezone(&Local).date_naive()
    }
}

pub struct Deps {
    pub store: Arc<SqliteStore>,
    pub clock: SystemClock,
}

/// Por que o banco não abriu. O texto para a pessoa fica em `i18n`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// Sem `IBID_DB` e sem pasta de dados (ou sem como criá-la).
    NoDataDir,
    /// Gravado por uma versão mais nova do ibid.
    Newer,
    /// O arquivo existe e não é um banco do ibid.
    NotADatabase { path: PathBuf, detail: String },
    /// Qualquer outra falha do SQLite ao abrir.
    Other { path: PathBuf, detail: String },
}

/// Como a CLI: `IBID_DB` quando não vazio, senão `<pasta de dados>/ibid/ibid.db`.
pub fn db_path(env: impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, OpenError> {
    if let Some(p) = env("IBID_DB").filter(|p| !p.is_empty()) {
        return Ok(p.into());
    }
    let dir = dirs::data_dir().ok_or(OpenError::NoDataDir)?.join("ibid");
    std::fs::create_dir_all(&dir).map_err(|_| OpenError::NoDataDir)?;
    Ok(dir.join("ibid.db"))
}

pub fn open(path: &Path) -> Result<Deps, OpenError> {
    let store = SqliteStore::open(path).map_err(|e| match e {
        StoreError::NewerVersion { .. } => OpenError::Newer,
        StoreError::NotADatabase => OpenError::NotADatabase {
            path: path.into(),
            detail: e.to_string(),
        },
        StoreError::Backend(detail) => OpenError::Other {
            path: path.into(),
            detail,
        },
        other => OpenError::Other {
            path: path.into(),
            detail: other.to_string(),
        },
    })?;
    Ok(Deps {
        store: Arc::new(store),
        clock: SystemClock,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ibid_db_names_the_file() {
        let p = db_path(|k| (k == "IBID_DB").then(|| "/tmp/ação/notas.db".into())).unwrap();
        assert_eq!(p, PathBuf::from("/tmp/ação/notas.db"));
    }

    #[test]
    fn open_maps_each_store_error() {
        let dir = tempfile::tempdir().unwrap();
        let foreign = dir.path().join("não é banco.db");
        std::fs::write(&foreign, "migração em andamento, não é só texto").unwrap();
        assert_eq!(
            open(&foreign).err(),
            Some(OpenError::NotADatabase {
                path: foreign.clone(),
                detail: "not a database".into()
            })
        );
        let missing_dir = dir.path().join("sem-pasta").join("ibid.db");
        assert!(
            matches!(open(&missing_dir).err(), Some(OpenError::Other { path, .. }) if path == missing_dir)
        );
        let fresh = dir.path().join("ibid.db");
        assert!(open(&fresh).is_ok());
    }
}
