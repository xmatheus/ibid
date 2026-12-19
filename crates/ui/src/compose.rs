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

/// Onde fica a pasta de dados do sistema: `dirs::data_dir` na janela, como na CLI, para as duas
/// nunca escolherem bancos diferentes; os testes trocam por uma pasta temporária ou nenhuma.
pub type DataDir = fn() -> Option<PathBuf>;

/// Como a CLI: `IBID_DB` quando não vazio, senão `<pasta de dados>/ibid/ibid.db`.
pub fn db_path(env: &Env, data_dir: DataDir) -> Result<PathBuf, OpenError> {
    if let Some(p) = env("IBID_DB").filter(|p| !p.is_empty()) {
        return Ok(p.into());
    }
    let dir = data_dir().ok_or(OpenError::NoDataDir)?.join("ibid");
    std::fs::create_dir_all(&dir).map_err(|e| OpenError::Other {
        path: dir.clone(),
        detail: e.to_string(),
    })?;
    Ok(dir.join("ibid.db"))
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

    fn no_dir() -> Option<PathBuf> {
        None
    }

    #[test]
    fn ibid_db_names_the_file() {
        let p = db_path(
            &|k| (k == "IBID_DB").then(|| "/tmp/ação/notas.db".into()),
            no_dir,
        )
        .unwrap();
        assert_eq!(p, PathBuf::from("/tmp/ação/notas.db"));
    }

    thread_local! {
        static DATA: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    }

    fn data() -> Option<PathBuf> {
        DATA.with(|d| d.borrow().clone())
    }

    #[test]
    fn an_empty_ibid_db_falls_back_to_the_system_data_folder() {
        let home = tempfile::tempdir().unwrap();
        DATA.with(|d| *d.borrow_mut() = Some(home.path().join("dados de migração")));
        let env = |k: &str| (k == "IBID_DB").then(OsString::new);
        let p = db_path(&env, data).unwrap();
        assert_eq!(p, home.path().join("dados de migração/ibid/ibid.db"));
        assert!(home.path().join("dados de migração/ibid").is_dir());
    }

    #[test]
    fn the_window_uses_the_same_data_folder_function_as_the_cli() {
        // A CLI usa `dirs::data_dir`; `main.rs` passa a mesma função (sem chamá-la aqui: o teste
        // não lê o ambiente real).
        let _: DataDir = dirs::data_dir;
        assert!(include_str!("main.rs").contains("dirs::data_dir"));
        assert!(include_str!("../../cli/src/main.rs").contains("dirs::data_dir()"));
    }

    #[test]
    fn without_a_data_folder_there_is_no_path() {
        assert_eq!(db_path(&|_| None, no_dir), Err(OpenError::NoDataDir));
    }

    #[test]
    fn a_data_folder_that_cannot_be_created_is_reported_with_its_path() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("migração.txt");
        std::fs::write(&file, "não é pasta").unwrap();
        let data_dir = file.join("dados");
        DATA.with(|d| *d.borrow_mut() = Some(data_dir.clone()));
        let err = db_path(&|_| None, data).unwrap_err();
        assert!(
            matches!(&err, OpenError::Other { path, detail } if *path == data_dir.join("ibid") && !detail.is_empty()),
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
