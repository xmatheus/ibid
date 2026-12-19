//! Raiz de composição: onde o banco é encontrado e aberto, o relógio do sistema, o modelo que
//! organiza e o `gh` que lê o GitHub (só lê).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::{DateTime, Local, NaiveDate, Utc};
use ibid_core::ports::{Cancel, Clock, Store, StoreError};
use ibid_core::usecases as settings;
use ibid_github::GhHost;
use ibid_providers::{
    CliStructurer, DEFAULT_MODEL, Installed, Model, detect_kind_in_cancellable, installed_in,
    kind_named,
};
use ibid_store_sqlite::SqliteStore;
use pollster::block_on;

use crate::worker::Backend;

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
    /// O arquivo de notas: os ajustes mostram o tamanho dele.
    pub path: PathBuf,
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
        path: path.into(),
    })
}

/// O que o trabalhador usa no app: o banco aberto e o modelo das configurações `provider` e
/// `model`, procurado no `PATH`, como na CLI.
pub struct AppBackend {
    deps: Deps,
    vars: ModelVars,
}

/// O que do ambiente a escolha do modelo lê, copiado na thread da janela (o `Env` não sai dela).
struct ModelVars {
    path: Option<OsString>,
    /// `IBID_FAKE_RESPONSE` e `IBID_FAKE_ERROR`: só em build de depuração, como na CLI.
    fake_response: Option<OsString>,
    fake_error: Option<OsString>,
}

impl AppBackend {
    pub fn new(deps: Deps, env: &Env) -> Self {
        let debug = |k: &str| env(k).filter(|_| cfg!(debug_assertions));
        Self {
            deps,
            vars: ModelVars {
                path: env("PATH"),
                fake_response: debug("IBID_FAKE_RESPONSE"),
                fake_error: debug("IBID_FAKE_ERROR"),
            },
        }
    }
}

impl Backend for AppBackend {
    type Store = SqliteStore;
    type Model = Model;
    type Clock = SystemClock;
    type Host = GhHost;
    fn store(&self) -> &SqliteStore {
        &self.deps.store
    }
    fn clock(&self) -> &SystemClock {
        &self.deps.clock
    }
    /// Fora da thread da janela: procurar o programa roda `--version`. Lê a configuração de
    /// novo a cada procura.
    fn find_model(&self, cancel: &Cancel) -> Option<Model> {
        load_model(&*self.deps.store, &self.vars, cancel).map(|m| m.with_cancel(cancel.clone()))
    }
    fn configured_provider(&self) -> Option<String> {
        let vars = &self.vars;
        let setting = block_on(settings::provider(&*self.deps.store))
            .ok()
            .flatten();
        let kind = setting
            .and_then(|p| kind_named(&p))
            .map(|k| k.name().to_owned());
        // O modelo de mentira (depuração) sempre é achado: o nome não aparece.
        let fake = vars.fake_error.is_some() || vars.fake_response.is_some();
        kind.or_else(|| fake.then(|| "fake".into()))
    }
    /// O `gh` do `PATH` que a janela recebeu (não o do processo), procurado a cada leitura: instalar
    /// com a janela aberta vale na próxima.
    fn find_host(&self, cancel: &Cancel) -> Option<GhHost> {
        let dirs: Vec<PathBuf> = std::env::split_paths(self.vars.path.as_ref()?).collect();
        GhHost::find_in(&dirs).map(|h| h.with_cancel(cancel.clone()))
    }
    fn installed(&self) -> Vec<Installed> {
        let dirs: Vec<PathBuf> = self
            .vars
            .path
            .as_ref()
            .map(|p| std::env::split_paths(p).collect())
            .unwrap_or_default();
        installed_in(&dirs)
            .into_iter()
            .map(|mut i| {
                i.version = i.version.as_deref().and_then(one_line);
                i
            })
            .collect()
    }
    fn db_bytes(&self) -> Option<u64> {
        std::fs::metadata(&self.deps.path).ok().map(|m| m.len())
    }
}

/// A primeira linha não vazia do `--version`, sem espaços nas pontas.
fn one_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_owned)
}

/// Como a CLI escolhe: o erro ou a resposta de mentira (depuração), senão o provedor configurado,
/// se o programa dele está no `PATH`. Sem nada disso, nenhum.
/// `cancel` corta também o `--version` da procura (a janela fechando).
fn load_model<S: Store>(store: &S, vars: &ModelVars, cancel: &Cancel) -> Option<Model> {
    if let Some(text) = &vars.fake_error {
        return Some(Model::Failing(text.to_string_lossy().into_owned()));
    }
    if let Some(p) = &vars.fake_response {
        return Some(Model::File(p.into()));
    }
    let kind = kind_named(&block_on(settings::provider(store)).ok().flatten()?)?;
    let dirs: Vec<PathBuf> = std::env::split_paths(vars.path.as_ref()?).collect();
    let found = detect_kind_in_cancellable(&dirs, kind, cancel)?;
    let model = block_on(settings::model(store))
        .ok()
        .flatten()
        .unwrap_or_else(|| DEFAULT_MODEL.into());
    Some(Model::Cli(CliStructurer::from_detected(&found, &model)))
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

    /// O modelo que o app escolheria com este ambiente e esta configuração `provider`.
    fn model_with(env: &Env, provider: Option<&str>) -> Option<(String, String)> {
        use crate::worker::Backend;
        use ibid_core::ports::Structurer;
        let dir = tempfile::tempdir().unwrap();
        let deps = open(&dir.path().join("ibid de teste.db")).unwrap();
        if let Some(p) = provider {
            block_on(settings::save_provider(&*deps.store, &SystemClock, p)).unwrap();
        }
        let backend = AppBackend::new(deps, env);
        backend
            .find_model(&Default::default())
            .map(|m| m.identity())
    }

    #[test]
    fn without_a_path_no_model_program_is_found_even_when_configured() {
        assert_eq!(model_with(&|_| None, Some("claude")), None);
        assert_eq!(model_with(&|_| None, None), None);
    }

    #[test]
    fn the_program_is_looked_up_only_in_the_path_the_window_was_given() {
        let bin = tempfile::tempdir().unwrap();
        let fake = bin.path().join("claude");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho '9.9.9 (teste, não é o de verdade)'\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path: OsString = bin.path().into();
        let env = move |k: &str| (k == "PATH").then(|| path.clone());
        assert_eq!(
            model_with(&env, Some("claude")),
            Some(("claude".into(), DEFAULT_MODEL.into()))
        );
        assert_eq!(
            model_with(&env, None),
            None,
            "sem provedor configurado, nenhum"
        );
    }

    #[test]
    fn each_search_reads_the_provider_setting_again() {
        let bin = tempfile::tempdir().unwrap();
        let fake = bin.path().join("claude");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho '9.9.9 (teste, não é o de verdade)'\n",
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path: OsString = bin.path().into();
        let env = move |k: &str| (k == "PATH").then(|| path.clone());
        let dir = tempfile::tempdir().unwrap();
        let deps = open(&dir.path().join("ibid de migração.db")).unwrap();
        let store = deps.store.clone();
        let backend = AppBackend::new(deps, &env);
        assert!(
            backend.find_model(&Default::default()).is_none(),
            "sem provedor configurado"
        );
        block_on(settings::save_provider(&*store, &SystemClock, "claude")).unwrap();
        use ibid_core::ports::Structurer;
        assert_eq!(
            backend
                .find_model(&Default::default())
                .map(|m| m.identity()),
            Some(("claude".into(), DEFAULT_MODEL.into())),
            "configurado com o app aberto, achado sem reabrir"
        );
    }

    #[test]
    fn a_debug_build_takes_the_fake_answer_from_the_given_environment() {
        let env =
            |k: &str| (k == "IBID_FAKE_RESPONSE").then(|| "/tmp/resposta-de-migração.json".into());
        let got = model_with(&env, None);
        if cfg!(debug_assertions) {
            assert_eq!(got, Some(("fake".into(), "fake".into())));
        } else {
            assert_eq!(got, None);
        }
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

    #[test]
    fn the_gh_is_looked_up_only_in_the_given_path_and_only_read_with_get() {
        use crate::worker::Backend;
        use ibid_core::ports::Repos;
        assert!(
            AppBackend::new(
                open(&tempfile::tempdir().unwrap().path().join("a.db")).unwrap(),
                &|_| None
            )
            .find_host(&Default::default())
            .is_none(),
            "sem PATH, nenhum gh"
        );
        let bin = tempfile::tempdir().unwrap();
        let log = bin.path().join("chamadas do gh.txt");
        let fake = bin.path().join("gh");
        std::fs::write(
            &fake,
            format!("#!/bin/sh\necho \"$@\" >> '{}'\necho '[]'\n", log.display()),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path: OsString = bin.path().into();
        let env = move |k: &str| (k == "PATH").then(|| path.clone());
        let dir = tempfile::tempdir().unwrap();
        let deps = open(&dir.path().join("ibid de migração.db")).unwrap();
        let store = deps.store.clone();
        let project = block_on(ibid_core::usecases::create_project(
            &*store,
            &SystemClock,
            "site-institucional-da-cooperativa-2027",
        ))
        .unwrap();
        let repo = "cooperativa-sul/site-institucional-da-cooperativa-2027"
            .parse()
            .unwrap();
        block_on(ibid_core::usecases::link_repo(
            &*store,
            &SystemClock,
            project,
            &repo,
        ))
        .unwrap();
        let backend = AppBackend::new(deps, &env);
        let gh = backend
            .find_host(&Default::default())
            .expect("o gh de mentira");
        let report = block_on(ibid_core::usecases::read_host(
            &*store,
            &gh,
            &SystemClock,
            None,
        ))
        .unwrap();
        assert!(report.failed.is_empty(), "{report:?}");
        assert!(block_on(store.last_read(&repo)).unwrap().is_some());
        assert_eq!(
            std::fs::read_to_string(&log).unwrap(),
            "api --paginate repos/cooperativa-sul/site-institucional-da-cooperativa-2027/issues?state=open&per_page=100\n"
        );
    }
}
