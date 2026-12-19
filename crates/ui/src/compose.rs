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
    /// Sem `IBID_DB` e sem pasta de dados.
    NoDataDir,
    /// Gravado por uma versão mais nova do ibid.
    Newer,
    /// O arquivo existe e não é um banco do ibid; `detail` vazio quando não há linha técnica.
    NotADatabase { path: PathBuf, detail: String },
    /// Qualquer outra falha ao abrir, ou a pasta do banco que não pôde ser criada.
    Other { path: PathBuf, detail: String },
}

/// Como lê uma variável de ambiente; os testes passam uma que não toca o ambiente real.
pub type Env = dyn Fn(&str) -> Option<OsString>;

/// Como a CLI: `IBID_DB` quando não vazio, senão `<pasta de dados>/ibid/ibid.db`.
pub fn db_path(env: &Env) -> Result<PathBuf, OpenError> {
    if let Some(p) = env("IBID_DB").filter(|p| !p.is_empty()) {
        return Ok(p.into());
    }
    let dir = data_dir(env).ok_or(OpenError::NoDataDir)?.join("ibid");
    std::fs::create_dir_all(&dir).map_err(|e| OpenError::Other {
        path: dir.clone(),
        detail: e.to_string(),
    })?;
    Ok(dir.join("ibid.db"))
}

/// A pasta de dados do XDG: `XDG_DATA_HOME` absoluto, senão `$HOME/.local/share`.
// shortcut: só a regra do Linux (como `dirs` faz lá); macOS e Windows quando houver build para eles.
fn data_dir(env: &Env) -> Option<PathBuf> {
    let absolute = |k: &str| env(k).map(PathBuf::from).filter(|p| p.is_absolute());
    absolute("XDG_DATA_HOME").or_else(|| absolute("HOME").map(|h| h.join(".local/share")))
}

pub fn open(path: &Path) -> Result<Deps, OpenError> {
    let store = SqliteStore::open(path).map_err(|e| match e {
        StoreError::NewerVersion { .. } => OpenError::Newer,
        // O texto do enum do core não é uma linha técnica para mostrar: sem detalhe.
        StoreError::NotADatabase => OpenError::NotADatabase {
            path: path.into(),
            detail: String::new(),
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
        let p = db_path(&|k| (k == "IBID_DB").then(|| "/tmp/ação/notas.db".into())).unwrap();
        assert_eq!(p, PathBuf::from("/tmp/ação/notas.db"));
    }

    #[test]
    fn an_empty_ibid_db_falls_back_to_the_xdg_data_folder() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path().to_path_buf();
        let env = move |k: &str| match k {
            "IBID_DB" => Some(OsString::new()),
            "HOME" => Some(h.clone().into()),
            _ => None,
        };
        let p = db_path(&env).unwrap();
        assert_eq!(p, home.path().join(".local/share/ibid/ibid.db"));
        assert!(home.path().join(".local/share/ibid").is_dir());
    }

    #[test]
    fn without_a_data_folder_there_is_no_path() {
        assert_eq!(db_path(&|_| None), Err(OpenError::NoDataDir));
    }

    #[test]
    fn a_data_folder_that_cannot_be_created_is_reported_with_its_path() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("migração.txt");
        std::fs::write(&file, "não é pasta").unwrap();
        let data = file.join("dados");
        let d = data.clone();
        let err = db_path(&move |k| (k == "XDG_DATA_HOME").then(|| d.clone().into())).unwrap_err();
        assert!(
            matches!(&err, OpenError::Other { path, detail } if *path == data.join("ibid") && !detail.is_empty()),
            "{err:?}"
        );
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
                detail: String::new()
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
