//! Composition root: where the database is found and opened, the system clock, the model that
//! organizes and the `gh` that reads GitHub (read only).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveDate, Utc};
use ibid_core::ports::{Cancel, Clock, StoreError};
use ibid_core::usecases as settings;
use ibid_github::GhHost;
use ibid_providers::{
    CliStructurer, Detected, Installed, Model, ProviderKind, default_model,
    detect_kind_in_cancellable, installed_in, kind_named, list_models,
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
    /// The notes file: the settings show its size.
    pub path: PathBuf,
    /// `<notes file>.lock` beside it, locked for the life of the window; the OS releases it when
    /// the process ends. The command line does not take it.
    pub lock: std::fs::File,
}

/// Why the database did not open. The text for the person lives in `i18n`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// No `IBID_DB` and no data folder.
    NoDataDir,
    /// Written by a newer version of ibid.
    Newer,
    /// The file exists and is not an ibid database; `detail` is empty when there is no technical
    /// line.
    NotADatabase { path: PathBuf, detail: String },
    /// Any other failure while opening, or the database folder could not be created.
    Other { path: PathBuf, detail: String },
    /// Another window holds `<notes file>.lock` beside this database.
    AlreadyOpen,
}

/// How an environment variable is read; tests pass one that does not touch the real environment.
pub type Env = dyn Fn(&str) -> Option<OsString>;

/// Where the system data folder is: `dirs::data_dir` in the window, as in the CLI, so the two never
/// pick different databases; tests swap it for a temporary folder or none.
pub type DataDir = fn() -> Option<PathBuf>;

/// As in the CLI: `IBID_DB` when not empty, else `<data folder>/ibid/ibid.db`.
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
    // First the lock: a second window neither reads nor migrates the notes the first one holds.
    let mut lock_name = path.file_name().unwrap_or_default().to_os_string();
    lock_name.push(".lock");
    let lock_path = path.with_file_name(lock_name);
    let other = |e: std::io::Error| OpenError::Other {
        path: lock_path.clone(),
        detail: e.to_string(),
    };
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(other)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Err(OpenError::AlreadyOpen),
        Err(std::fs::TryLockError::Error(e)) => return Err(other(e)),
    }
    let store = SqliteStore::open(path).map_err(|e| match e {
        StoreError::NewerVersion { .. } => OpenError::Newer,
        // The core enum's text is not a technical line worth showing: no detail.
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
        lock,
    })
}

/// What the worker uses in the app: the open database and the model from the `provider` and `model`
/// settings, looked up in `PATH`, as in the CLI.
pub struct AppBackend {
    deps: Deps,
    vars: ModelVars,
    /// The programs that answered `--version`, and when: the first run, the settings list and the
    /// organizer asking at the same start share one run of each. Held while a program runs, so a
    /// second asker waits for that answer instead of running it again.
    answered: Mutex<Vec<(Detected, Instant)>>,
    /// The models each program offers, and when it said so (`models_of`).
    listed: Mutex<Vec<(ProviderKind, Vec<String>, Instant)>>,
}

/// How long an answer to `--version` is shared between the automatic searches; «Verificar de novo»
/// drops the shared answers (`forget_versions`) and runs each program again.
const SHARED_FOR: Duration = Duration::from_secs(60);

/// What the model choice reads from the environment, copied on the window thread (`Env` does not
/// leave it).
struct ModelVars {
    path: Option<OsString>,
    /// `IBID_FAKE_RESPONSE` and `IBID_FAKE_ERROR`: only in a debug build, as in the CLI.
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
            answered: Mutex::default(),
            listed: Mutex::default(),
        }
    }

    /// Program `kind` in `dirs`, running its `--version` only if no answer from the same path is
    /// recent; only a program that answered is remembered (one missing is looked for again).
    fn detected(&self, dirs: &[PathBuf], kind: ProviderKind, cancel: &Cancel) -> Option<Detected> {
        let mut answered = self.answered.lock().unwrap_or_else(|e| e.into_inner());
        let first = dirs
            .iter()
            .map(|d| d.join(kind.program()))
            .find(|p| p.is_file());
        if let Some((d, _)) = answered.iter().find(|(d, at)| {
            d.kind == kind && Some(&d.path) == first.as_ref() && at.elapsed() < SHARED_FOR
        }) {
            return Some(d.clone());
        }
        let found = detect_kind_in_cancellable(dirs, kind, cancel)?;
        answered.retain(|(d, _)| d.kind != kind);
        answered.push((found.clone(), Instant::now()));
        Some(found)
    }

    /// The models of each program found, asked side by side (one or two seconds each) and shared
    /// like the versions. A program that did not say is asked again next time.
    fn models_of(
        &self,
        dirs: &[PathBuf],
        found: &[ProviderKind],
    ) -> Vec<(ProviderKind, Vec<String>)> {
        let mut listed = self.listed.lock().unwrap_or_else(|e| e.into_inner());
        listed.retain(|(k, _, at)| found.contains(k) && at.elapsed() < SHARED_FOR);
        let new: Vec<_> = std::thread::scope(|scope| {
            let asked: Vec<_> = found
                .iter()
                .filter(|k| !listed.iter().any(|(l, _, _)| l == *k))
                .filter_map(|&k| {
                    let at = dirs.iter().map(|d| d.join(k.program()));
                    let path = at.into_iter().find(|p| p.is_file())?;
                    Some(scope.spawn(move || Some((k, list_models(k, &path, &Cancel::default())?))))
                })
                .collect();
            asked
                .into_iter()
                .filter_map(|h| h.join().ok().flatten())
                .collect()
        });
        listed.extend(new.into_iter().map(|(k, m)| (k, m, Instant::now())));
        listed.iter().map(|(k, m, _)| (*k, m.clone())).collect()
    }

    fn dirs(&self) -> Vec<PathBuf> {
        self.vars
            .path
            .as_ref()
            .map(|p| std::env::split_paths(p).collect())
            .unwrap_or_default()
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
    /// Off the window thread: looking for the program runs `--version`. Reads the configuration
    /// again on every lookup.
    fn find_model(&self, cancel: &Cancel) -> Option<Model> {
        load_model(self, cancel).map(|m| m.with_cancel(cancel.clone()))
    }
    fn configured_provider(&self) -> Option<String> {
        let vars = &self.vars;
        let setting = block_on(settings::provider(&*self.deps.store))
            .ok()
            .flatten();
        let kind = setting
            .and_then(|p| kind_named(&p))
            .map(|k| k.name().to_owned());
        // The fake model (debug) is always found: the name does not show.
        let fake = vars.fake_error.is_some() || vars.fake_response.is_some();
        kind.or_else(|| fake.then(|| "fake".into()))
    }
    /// The `gh` from the `PATH` the window received (not the process's), looked up on every read:
    /// installing it with the window open takes effect on the next one.
    fn find_host(&self, cancel: &Cancel) -> Option<GhHost> {
        let dirs: Vec<PathBuf> = std::env::split_paths(self.vars.path.as_ref()?).collect();
        GhHost::find_in(&dirs).map(|h| h.with_cancel(cancel.clone()))
    }
    fn installed(&self) -> Vec<Installed> {
        let dirs = self.dirs();
        // The rows in order, without running anything (no folder); then each one here.
        let mut rows: Vec<Installed> = installed_in(&[])
            .into_iter()
            .map(|mut i| {
                i.found = dirs.iter().any(|d| d.join(i.kind.program()).is_file());
                i.version = i
                    .found
                    .then(|| self.detected(&dirs, i.kind, &Cancel::default()))
                    .flatten()
                    .and_then(|d| one_line(&d.version));
                i
            })
            .collect();
        let found: Vec<_> = rows.iter().filter(|i| i.found).map(|i| i.kind).collect();
        for (kind, models) in self.models_of(&dirs, &found) {
            if let Some(i) = rows.iter_mut().find(|i| i.kind == kind) {
                i.models = models;
            }
        }
        rows
    }
    fn forget_versions(&self) {
        self.listed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.answered
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
    fn db_bytes(&self) -> Option<u64> {
        std::fs::metadata(&self.deps.path).ok().map(|m| m.len())
    }
}

/// The first non-empty line of `--version`, without spaces at the ends.
fn one_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_owned)
}

/// As the CLI chooses: the error or the fake response (debug), else the configured provider, if its
/// program is in `PATH`. With none of these, none. `cancel` also cuts the lookup's `--version` (the
/// window closing).
fn load_model(backend: &AppBackend, cancel: &Cancel) -> Option<Model> {
    let (store, vars) = (&*backend.deps.store, &backend.vars);
    if let Some(text) = &vars.fake_error {
        return Some(Model::Failing(text.to_string_lossy().into_owned()));
    }
    if let Some(p) = &vars.fake_response {
        return Some(Model::File(p.into()));
    }
    let kind = kind_named(&block_on(settings::provider(store)).ok().flatten()?)?;
    vars.path.as_ref()?;
    let found = backend.detected(&backend.dirs(), kind, cancel)?;
    let model = block_on(settings::model(store))
        .ok()
        .flatten()
        .unwrap_or_else(|| default_model(kind).into());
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

    /// The model the app would choose with this environment and this `provider` setting.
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
            Some(("claude".into(), ibid_providers::DEFAULT_MODEL.into()))
        );
        assert_eq!(model_with(&env, None), None, "no provider configured, none");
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
            "no provider configured"
        );
        block_on(settings::save_provider(&*store, &SystemClock, "claude")).unwrap();
        use ibid_core::ports::Structurer;
        assert_eq!(
            backend
                .find_model(&Default::default())
                .map(|m| m.identity()),
            Some(("claude".into(), ibid_providers::DEFAULT_MODEL.into())),
            "configured with the app open, found without reopening"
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
        // The lock beside it is made first, so its path names the missing folder.
        let missing_dir = dir.path().join("sem-pasta").join("ibid.db");
        let lock = dir.path().join("sem-pasta").join("ibid.db.lock");
        assert!(
            matches!(open(&missing_dir).err(), Some(OpenError::Other { path, .. }) if path == lock)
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
            "no PATH, no gh"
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
        let gh = backend.find_host(&Default::default()).expect("the fake gh");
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
            "api repos/cooperativa-sul/site-institucional-da-cooperativa-2027/issues?state=open&sort=updated&direction=desc&per_page=100&page=1\n"
        );
    }

    /// One start with nothing saved: the first run, the settings opened at once and the organizer
    /// each want the programs; each fake program answers `--version` once, not once per asker.
    #[test]
    fn a_start_runs_each_program_once() {
        use crate::worker::{Event, Job, Worker};
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        let log = bin.path().join("chamadas de migração.log");
        for name in ["claude", "opencode", "cursor-agent"] {
            let fake = bin.path().join(name);
            std::fs::write(
                &fake,
                format!(
                    "#!/bin/sh\necho \"{name} $*\" >> '{}'\necho '9.9.9 (teste)'\n",
                    log.display()
                ),
            )
            .unwrap();
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let deps = open(&dir.path().join("ibid de teste.db")).unwrap();
        let path: OsString = bin.path().into();
        let backend = AppBackend::new(deps, &move |k: &str| (k == "PATH").then(|| path.clone()));
        let (tx, events) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let worker = Worker::spawn(backend, move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        })
        .unwrap();
        worker.send(Job::FirstRun).unwrap();
        worker.send(Job::Detect).unwrap();
        let (mut listed, mut found) = (false, false);
        while !(listed && found) {
            match events.recv_timeout(std::time::Duration::from_secs(10)) {
                Ok(Event::Installed(_)) => listed = true,
                Ok(Event::Model(Some(_))) => found = true,
                Ok(_) => {}
                Err(e) => panic!("the start did not finish: {e}"),
            }
        }
        // Each one's version once and, of the two whose models depend on the account, their list.
        let ran = std::fs::read_to_string(&log).unwrap();
        let mut ran: Vec<&str> = ran.lines().collect();
        ran.sort_unstable();
        ran.dedup_by(|a, b| a == b && a.contains("models"));
        assert_eq!(
            ran,
            [
                "claude --version",
                "cursor-agent --version",
                "cursor-agent models",
                "opencode --version",
                "opencode models --standalone",
            ]
        );
    }

    /// «Verificar de novo» really runs `--version` again inside the 60 s the answers are shared; the
    /// automatic searches keep sharing them.
    #[test]
    fn looking_again_runs_the_programs_again_and_the_automatic_search_does_not() {
        use crate::worker::{Event, Job, Worker};
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        let log = bin.path().join("chamadas de migração.log");
        let fake = bin.path().join("claude");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho \"claude $*\" >> '{}'\necho '9.9.9 (teste)'\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let deps = open(&dir.path().join("ibid de teste.db")).unwrap();
        let path: OsString = bin.path().into();
        let backend = AppBackend::new(deps, &move |k: &str| (k == "PATH").then(|| path.clone()));
        let (tx, events) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let worker = Worker::spawn(backend, move |ev| {
            let _ = tx.lock().unwrap().send(ev);
        })
        .unwrap();
        let listed = |job: Job| {
            worker.send(job).unwrap();
            loop {
                match events.recv_timeout(std::time::Duration::from_secs(10)) {
                    Ok(Event::Installed(_)) => return,
                    Ok(_) => {}
                    Err(e) => panic!("the search did not finish: {e}"),
                }
            }
        };
        let runs = || std::fs::read_to_string(&log).unwrap().lines().count();
        listed(Job::Detect);
        assert_eq!(runs(), 1);
        listed(Job::Detect);
        assert_eq!(runs(), 1, "the automatic search shares the answer");
        listed(Job::DetectAgain);
        assert_eq!(runs(), 2, "a press runs the program again");
        worker.close();
    }

    /// One window per notes file: a second `open` of the same database finds the lock taken; once
    /// the first is dropped (the window closed), it opens.
    #[test]
    fn a_second_window_on_the_same_notes_is_already_open() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("ibid de migração.db");
        let first = open(&db).unwrap();
        assert!(dir.path().join("ibid de migração.db.lock").exists());
        assert_eq!(open(&db).err(), Some(OpenError::AlreadyOpen));
        let other = open(&dir.path().join("água viva.db"));
        assert!(other.is_ok(), "another notes file in the same folder opens");
        drop(first);
        assert!(open(&db).is_ok());
    }

    /// The lock is taken before the database is touched: with another window on it, even a file
    /// that would not open says «already open», and nothing is read or migrated.
    #[test]
    fn the_lock_comes_before_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("notas.db");
        std::fs::write(&db, "não é só um banco").unwrap();
        let held = std::fs::File::create(dir.path().join("notas.db.lock")).unwrap();
        held.try_lock().unwrap();
        assert_eq!(open(&db).err(), Some(OpenError::AlreadyOpen));
        assert_eq!(std::fs::read_to_string(&db).unwrap(), "não é só um banco");
    }

    /// A lock that fails for another reason says that reason, on the lock's path.
    #[test]
    fn a_lock_that_cannot_be_made_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("notas.db");
        std::fs::create_dir(dir.path().join("notas.db.lock")).unwrap();
        match open(&db).err() {
            Some(OpenError::Other { path, detail }) => {
                assert_eq!(path, dir.path().join("notas.db.lock"));
                assert!(!detail.is_empty());
            }
            e => panic!("expected the lock's own error, got {e:?}"),
        }
    }
}
