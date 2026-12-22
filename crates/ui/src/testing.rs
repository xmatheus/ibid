//! Helpers for the screen tests: the app without a window, at 1280×800. The environment is empty:
//! no test reaches the real database, nor a real model (with no `PATH`, no program is found).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use ibid_core::host::{HostItem, ItemRef, RepoRef};
use ibid_core::ports::{Cancel, CodeHost, HostError, Repos, Store, Structurer, StructurerError};
use ibid_core::testing::{FakeHost, FixedClock};
use rune::{ElementInfo, Env, Runtime};

use crate::worker::{Backend, Worker};
use ibid_providers::Installed;

use crate::app::{SIZE, app};
use crate::i18n::Lang;
use crate::state::{Chat, Screen, State};

thread_local! {
    /// The addresses this test's window asked to open in the browser.
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The tests' `open_url`: records the address and opens nothing.
pub fn record_url(url: &str) -> bool {
    OPENED.with(|o| o.borrow_mut().push(url.to_owned()));
    true
}

/// What this test's window asked to open in the browser so far.
pub fn opened() -> Vec<String> {
    OPENED.with(|o| o.borrow().clone())
}

pub fn state(screen: Screen) -> State {
    State {
        screen,
        chat: Chat::default(),
        lang: Lang::Pt,
        db: None,
        open_folder: |_| true,
        open_url: record_url,
        folder_failed: false,
        env: Box::new(|_| None),
        data_dir: || None,
        handle: None,
        worker: None,
        retry_at: None,
        page_asks: Default::default(),
        host_at: None,
        now: None,
        settings: Default::default(),
        copy: record_copy,
        copied: None,
        palette: None,
        recent: Vec::new(),
        finds: Default::default(),
        picker: None,
        moved: None,
        new_project: None,
        new_project_asks: Default::default(),
        colors: Default::default(),
        projects: Default::default(),
        completing: Default::default(),
        panel: None,
        viewer: None,
    }
}

thread_local! {
    /// What this test's window put on the clipboard.
    static COPIED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The tests' `copy`: records the text and does not touch the real clipboard, which accepts at once
/// (or refuses, with `refuse_copies`).
pub fn record_copy(_: &mut rune::Tx, text: &str, _key: &str) -> Option<bool> {
    if REFUSE.get() {
        return Some(false);
    }
    COPIED.with(|c| c.borrow_mut().push(text.to_owned()));
    Some(true)
}

thread_local! {
    /// The tests' clipboard refuses the copies.
    static REFUSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Makes the tests' clipboard refuse (or accept again) the copies.
pub fn refuse_copies(yes: bool) {
    REFUSE.set(yes);
}

/// What this test's window copied so far.
pub fn copied() -> Vec<String> {
    COPIED.with(|c| c.borrow().clone())
}

/// The state with this chat on screen.
pub fn chat_state(chat: Chat) -> State {
    State {
        chat,
        ..state(Screen::Chat)
    }
}

pub fn rt(state: State) -> Runtime<State> {
    rt_in(state, false)
}

pub fn rt_in(state: State, dark: bool) -> Runtime<State> {
    rt_sized(state, SIZE, dark)
}

/// With the app handle: "Tentar de novo" on the error screen starts a worker (over the test's
/// temporary database and the empty environment).
pub fn rt_sized(state: State, size: (f32, f32), dark: bool) -> Runtime<State> {
    let mut rt =
        app(move |handle| State { handle, ..state }).headless_runtime(size, Env::new(dark, 1.0));
    rt.frame(0.0);
    // What is measured in the first frame (the height of the footer sentence) makes the view draw
    // again.
    rt.frame(0.0);
    rt
}

/// The labels the screen reader hears as checked (radios, toggles), in tree order.
pub fn checked(rt: &Runtime<State>) -> Vec<String> {
    rt.accessibility_tree()
        .nodes
        .iter()
        .filter(|(_, n)| format!("{:?}", n.toggled()) == "Some(True)")
        .filter_map(|(_, n)| n.label().map(str::to_owned))
        .collect()
}

/// The element with key `key` in the last frame.
pub fn el(rt: &Runtime<State>, key: &str) -> ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element «{key}»"))
}

/// The text of a text element, or that of the first text inside it (a button), without the
/// bidirectional isolates Rune puts around the markings.
pub fn text_of(rt: &Runtime<State>, key: &str) -> String {
    let at = el(rt, key);
    let text = at.text.clone().or_else(|| {
        rt.elements()
            .into_iter()
            .find(|e| e.path.starts_with(&at.path) && e.path != at.path && e.text.is_some())
            .and_then(|e| e.text)
    });
    text.unwrap_or_default()
        .replace(['\u{2068}', '\u{2069}'], "")
}

/// The pointer gets there before it presses, as a mouse does: what shows on hover is shown.
pub fn click(rt: &mut Runtime<State>, key: &str) {
    if let Some((x, y)) = rt.find(key) {
        rt.pointer_move(x, y);
        rt.frame(0.016);
    }
    rt.click(key);
    rt.frame(0.016);
}

/// The key of a piece of a message: `msg-<uuid>`.
pub fn key(prefix: &str, id: ibid_core::ids::MessageId) -> String {
    format!("{prefix}-{}", id.0)
}

/// The chat of `chat` in a 1280×800 window, light theme.
pub fn chat_rt(chat: crate::state::Chat) -> Runtime<State> {
    rt(chat_state(chat))
}

/// The chat inside the state.
pub fn chat_of(rt: &Runtime<State>) -> &crate::state::Chat {
    match &rt.state.screen {
        Screen::Fatal(e) => panic!("error screen: {e:?}"),
        _ => &rt.state.chat,
    }
}

/// An answer of the fake model.
pub enum Reply {
    Ok(String),
    Err(StructurerError),
    /// The call panics: an error of the ibid itself in the middle of the work.
    Panic,
}

/// Fake model that waits for each answer on the channel: the call stays stopped until the test
/// sends. Claims to be Claude Code's Sonnet. With no one sending, it answers "indisponível". Like
/// the real program, an answer that has already arrived beats `cancel`; while waiting, `cancel`
/// cuts it off.
#[derive(Clone)]
pub struct Scripted {
    /// The flag the worker gave when it found the model.
    pub cancel: Cancel,
    /// A fake program (script in a temporary directory of the test): the call runs it through the
    /// real adapter, with the same flag, instead of waiting on the channel.
    pub program: Option<std::path::PathBuf>,
    replies: Arc<Mutex<Receiver<Reply>>>,
    calls: Arc<AtomicUsize>,
    /// The prompts received, in order.
    pub prompts: Arc<Mutex<Vec<String>>>,
    /// The model it claims to be: the one saved in the settings when it was found (`sonnet` with
    /// none).
    pub model: String,
}

impl Scripted {
    pub fn new() -> (Self, Sender<Reply>, Arc<AtomicUsize>) {
        let (tx, rx) = channel();
        let calls = Arc::new(AtomicUsize::new(0));
        let me = Self {
            cancel: Cancel::default(),
            program: None,
            replies: Arc::new(Mutex::new(rx)),
            calls: calls.clone(),
            prompts: Arc::default(),
            model: "sonnet".into(),
        };
        (me, tx, calls)
    }
}

impl Structurer for Scripted {
    async fn complete(&self, prompt: &str, images: &[Vec<u8>]) -> Result<String, StructurerError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.prompts
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(prompt.to_owned());
        if let Some(p) = &self.program {
            let kind = ibid_providers::ProviderKind::Claude;
            let cli = ibid_providers::CliStructurer::with_program(kind, p, &self.model)
                .with_cancel(self.cancel.clone());
            return cli.complete(prompt, images).await;
        }
        let replies = self.replies.lock().unwrap_or_else(|e| e.into_inner());
        let next = loop {
            match replies.recv_timeout(Duration::from_millis(2)) {
                Ok(r) => break Ok(r),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if self.cancel.cancelled() => {
                    return Err(StructurerError::Cancelled);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break Err(()),
            }
        };
        match next {
            Ok(Reply::Ok(text)) => Ok(text),
            Ok(Reply::Err(e)) => Err(e),
            Ok(Reply::Panic) => panic!("test model panicked"),
            Err(()) => Err(StructurerError::Unavailable),
        }
    }
    fn identity(&self) -> (String, String) {
        ("claude".into(), self.model.clone())
    }
    fn accepts_images(&self) -> bool {
        false
    }
}

/// The tests' worker: a database shared with the test, a stopped clock and, if any, the fake model.
pub struct TestBackend<S> {
    pub store: Arc<S>,
    /// Shared: the test moves with the worker's clock.
    pub clock: Arc<FixedClock>,
    /// Found on each search while it is here; without it, the search says there is no model
    /// (uninstalled). The test keeps a clone to "configure" the model with the app open.
    pub model: Arc<Mutex<Option<Scripted>>>,
    /// The model search waits for a signal here before answering: a slow `--version`.
    pub gate: Option<Mutex<Receiver<()>>>,
    /// There is a provider in the settings (with no model found, the notes stay "Na fila").
    pub configured: bool,
    /// The fake GitHub; `None`: no `gh`.
    pub host: Option<TestHost>,
    /// The model programs the search finds (no real `--version`).
    pub installed: Vec<Installed>,
    /// The program search waits for a signal here before answering.
    pub detect_gate: Option<Mutex<Receiver<()>>>,
    /// The program search panics (a broken detection).
    pub detect_panics: bool,
    /// The size of the notes file.
    pub db_bytes: Option<u64>,
    /// Like the app: the program comes from what is saved in the settings, and with no saved
    /// program the search finds no model at all.
    pub from_store: bool,
    /// Like the real `--version`: with the flag up, the search is cut off and finds nothing.
    pub version_obeys_flag: bool,
    /// How many model searches have finished.
    pub searches: Arc<std::sync::atomic::AtomicUsize>,
}

/// Counts a search when it finishes, by any path.
struct Counted<'a>(&'a std::sync::atomic::AtomicUsize);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The core's `FakeHost`, shared with the test (which reads the calls); with `gate`, each
/// repository read waits for a signal: a slow `gh`.
#[derive(Clone)]
pub struct TestHost {
    pub fake: Arc<FakeHost>,
    pub gate: Option<Arc<Mutex<Receiver<()>>>>,
    /// With it, each read of a single item waits for a signal.
    pub item_gate: Option<Arc<Mutex<Receiver<()>>>>,
    /// The read panics: an error of the ibid itself in the middle of it.
    pub broken: bool,
    /// The read of this repository panics (the others do not).
    pub break_on: Option<RepoRef>,
    /// A fake `gh` (script in a temporary directory of the test, found by explicit path): the reads
    /// go to it through the real adapter, with the worker's flag, after being recorded in `fake`.
    pub gh: Option<ibid_github::GhHost>,
}

impl TestHost {
    pub fn new(fake: FakeHost) -> Self {
        Self {
            fake: Arc::new(fake),
            gate: None,
            item_gate: None,
            broken: false,
            break_on: None,
            gh: None,
        }
    }
}

impl CodeHost for TestHost {
    async fn accounts(&self) -> Result<Vec<ibid_core::host::HostAccount>, HostError> {
        self.fake.accounts().await
    }
    fn account(&self) -> Option<&str> {
        self.fake.account()
    }
    fn as_account(&self, login: Option<&str>) -> Self {
        Self {
            fake: Arc::new(self.fake.as_account(login)),
            ..self.clone()
        }
    }
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.fake.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        assert!(!self.broken, "test read panicked");
        assert!(
            self.break_on.as_ref() != Some(repo),
            "test read panicked on this repository"
        );
        let calls = self.fake.open_items(repo).await;
        if let Some(gate) = &self.gate {
            let _ = gate.lock().unwrap_or_else(|e| e.into_inner()).recv();
        }
        match &self.gh {
            Some(gh) => gh.open_items(repo).await,
            None => calls,
        }
    }
    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        let calls = self.fake.changed_items(repo, since).await;
        match &self.gh {
            Some(gh) => gh.changed_items(repo, since).await,
            None => calls,
        }
    }
    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError> {
        let calls = self.fake.open_count(repo).await;
        match &self.gh {
            Some(gh) => gh.open_count(repo).await,
            None => calls,
        }
    }
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        let fake = self.fake.item(at).await;
        if let Some(gate) = &self.item_gate {
            let _ = gate.lock().unwrap_or_else(|e| e.into_inner()).recv();
        }
        match &self.gh {
            Some(gh) => gh.item(at).await,
            None => fake,
        }
    }
}

impl<S> TestBackend<S> {
    pub fn new(store: Arc<S>, clock: FixedClock, model: Option<Scripted>) -> Self {
        Self {
            store,
            clock: Arc::new(clock),
            model: Arc::new(Mutex::new(model)),
            gate: None,
            configured: true,
            host: None,
            installed: Vec::new(),
            detect_gate: None,
            detect_panics: false,
            db_bytes: None,
            from_store: false,
            version_obeys_flag: false,
            searches: Arc::default(),
        }
    }
}

impl<S: Store + Repos + Send + Sync + 'static> Backend for TestBackend<S> {
    type Store = S;
    type Model = Scripted;
    type Clock = FixedClock;
    type Host = TestHost;
    fn store(&self) -> &S {
        &self.store
    }
    fn clock(&self) -> &FixedClock {
        &self.clock
    }
    fn find_model(&self, cancel: &Cancel) -> Option<Scripted> {
        if let Some(gate) = &self.gate {
            let _ = gate.lock().unwrap_or_else(|e| e.into_inner()).recv();
        }
        let _counted = Counted(&self.searches);
        if self.version_obeys_flag && cancel.cancelled() {
            return None;
        }
        if self.from_store && self.configured_provider().is_none() {
            return None;
        }
        let mut found = self
            .model
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        // Like the app: the model saved in the settings when the search happens.
        if let Some(m) = pollster::block_on(ibid_core::usecases::model(&*self.store))
            .ok()
            .flatten()
        {
            found.model = m;
        }
        found.cancel = cancel.clone();
        Some(found)
    }
    fn configured_provider(&self) -> Option<String> {
        if self.from_store {
            return pollster::block_on(ibid_core::usecases::provider(&*self.store))
                .ok()
                .flatten();
        }
        self.configured.then(|| "claude".into())
    }
    fn find_host(&self, cancel: &Cancel) -> Option<TestHost> {
        let mut host = self.host.clone()?;
        host.gh = host.gh.map(|g| g.with_cancel(cancel.clone()));
        Some(host)
    }
    fn installed(&self) -> Vec<Installed> {
        if let Some(gate) = &self.detect_gate {
            let _ = gate.lock().unwrap_or_else(|e| e.into_inner()).recv();
        }
        assert!(!self.detect_panics, "the program search broke");
        self.installed.clone()
    }
    fn db_bytes(&self) -> Option<u64> {
        self.db_bytes
    }
}

/// The chat in a 1280×800 window with a real worker over `backend`.
pub fn worker_rt<B: Backend>(chat: crate::state::Chat, backend: B) -> Runtime<State> {
    let mut rt = app(move |handle| {
        let handle = handle.expect("the app handle");
        let worker = Worker::spawn(backend, crate::events::report_to(handle.clone()))
            .expect("the worker threads");
        State {
            handle: Some(handle),
            worker: Some(worker),
            ..chat_state(chat)
        }
    })
    .headless_runtime(SIZE, Env::new(false, 1.0));
    rt.frame(0.0);
    rt
}

/// 16 ms frames until `done`, waiting for the worker (at most 5 real seconds).
pub fn settle(rt: &mut Runtime<State>, what: &str, done: impl Fn(&Runtime<State>) -> bool) {
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        rt.frame(0.016);
        if done(rt) {
            return;
        }
        assert!(Instant::now() < limit, "waited too long: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The notes chat with a real worker and the fake model; the worker's clock stops at the notes'
/// time.
pub fn with_model(notes: &crate::sample::Notes) -> (Runtime<State>, Sender<Reply>) {
    use ibid_core::ports::Clock;
    let (model, replies, _) = Scripted::new();
    let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
    let backend = TestBackend::new(notes.shared(), clock, Some(model));
    (worker_rt(notes.chat(), backend), replies)
}

/// Presses `key` with `mods` and draws a frame.
pub fn press(rt: &mut Runtime<State>, key: rune::Key, mods: rune::Mods) {
    rt.key(rune::KeyEvent { key, mods });
    rt.frame(0.016);
}

/// Types `s` key by key into whatever has focus.
pub fn typ(rt: &mut Runtime<State>, s: &str) {
    for c in s.chars() {
        press(rt, rune::Key::Text(c.to_string()), rune::Mods::default());
    }
}

pub const CTRL: rune::Mods = rune::Mods {
    ctrl: true,
    ..rune::Mods::NONE
};

/// Tab until `key` gets focus (at most 300 times).
pub fn tab_to(rt: &mut Runtime<State>, key: &str) {
    for _ in 0..300 {
        if rt
            .elements()
            .iter()
            .any(|e| e.key.as_deref() == Some(key) && e.focused)
        {
            return;
        }
        press(rt, rune::Key::Tab, rune::Mods::default());
    }
    panic!("Tab never reaches «{key}»");
}

/// The focus ring the frame drew around `key`: a 2 outline in the focus color, 2 outside the edge
/// (`.is-focus` of `components.css`).
pub fn drawn_ring(rt: &rune::Runtime<crate::state::State>, key: &str) -> bool {
    use crate::theme::size::{FOCUS_OFFSET, FOCUS_RING};
    drawn_ring_of(rt, key, FOCUS_RING, FOCUS_OFFSET)
}

/// Like `drawn_ring`, for a ring of `width` drawn `offset` outside `key`'s edge.
pub fn drawn_ring_of(
    rt: &rune::Runtime<crate::state::State>,
    key: &str,
    width: f32,
    offset: f32,
) -> bool {
    let [x, y, w, h] = rt.presented(key).unwrap().0;
    let out = width + offset;
    let hex = crate::theme::theme(false).focus.hex();
    let channel =
        |i: usize| f32::from(u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap()) / 255.0;
    let focus = [channel(0), channel(1), channel(2), channel(3)];
    rt.instances().iter().any(|i| {
        let r = i.rect;
        (r[0] - (x - out)).abs() < 1.0
            && (r[1] - (y - out)).abs() < 1.0
            && (r[3] - (h + 2.0 * out)).abs() < 1.0
            && (r[2] - (w + 2.0 * out)).abs() < 1.5
            && i.params[0] == width
            && i.border
                .iter()
                .zip(focus)
                .all(|(a, b)| (a - b).abs() < 0.01)
    })
}

/// A database in a temporary folder, which lives as long as the folder does.
pub struct Db {
    pub dir: tempfile::TempDir,
    pub store: Arc<ibid_store_sqlite::SqliteStore>,
    pub clock: FixedClock,
}

pub fn db() -> Db {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(
        ibid_store_sqlite::SqliteStore::open(&dir.path().join("ibid de teste.db")).unwrap(),
    );
    let clock = FixedClock::at("2026-12-18T14:02:00Z");
    Db { dir, store, clock }
}

/// The chat with a worker over `db`, with no model, and the field focused.
/// Waits for the worker's start-up report on the model program (found, or the health it
/// announces), so it cannot land among what a test then hears or counts.
pub fn started(mut rt: Runtime<State>) -> Runtime<State> {
    settle(&mut rt, "the start-up report", |rt| {
        let shell = &chat_of(rt).shell;
        shell.provider.is_some() || shell.health != crate::health::ProviderHealth::Ready
    });
    rt
}

pub fn on(db: &Db) -> Runtime<State> {
    let backend = TestBackend::new(
        db.store.clone(),
        FixedClock::at(&ibid_core::ports::Clock::now(&db.clock).to_rfc3339()),
        None,
    );
    let chat = crate::load::load_chat(&*db.store, &db.clock, crate::load::PAGE).unwrap();
    let mut rt = started(worker_rt(chat, backend));
    let (x, y) = rt.find("field").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.016);
    rt
}

/// A guide piece alone in a window with no app state: the `parts` and `button` tests.
pub mod probe {
    use rune::{App, AppSpec, Cx, El, ElementInfo, Env, Runtime, col};

    use crate::theme::{Theme, space, theme};

    /// A piece alone in the window, over the light theme; `presses` counts the presses.
    pub struct Probe {
        show: fn(&Theme) -> El,
        pub presses: u32,
    }

    fn view(s: &Probe, _: &mut Cx<Probe>) -> El {
        col()
            .w_full()
            .h_full()
            .padding(space::S16)
            .items_start()
            .child((s.show)(&theme(false)))
    }

    pub fn probe(show: fn(&Theme) -> El, at: (f32, f32)) -> Runtime<Probe> {
        let mut rt = App::new(AppSpec {
            fonts: crate::app::FONTS,
            families: (crate::app::SANS, crate::app::MONO),
            ..AppSpec::without_init("peças", at, view)
        })
        .init(move || Probe { show, presses: 0 })
        .headless_runtime(at, Env::new(false, 1.0));
        rt.frame(0.0);
        rt
    }

    pub fn el(rt: &Runtime<Probe>, key: &str) -> ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("no element «{key}»"))
    }

    pub fn inside(outer: [f32; 4], inner: [f32; 4]) -> bool {
        inner[0] >= outer[0] - 0.5
            && inner[1] >= outer[1] - 0.5
            && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
            && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
    }

    pub fn press(s: &mut Probe) {
        s.presses += 1;
    }
}

/// A test database whose text search waits to be released, or panics: the search thread with a slow
/// search.
mod slow_search {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex};

    use chrono::{DateTime, Utc};
    use ibid_core::host::{HostItem, ItemRef, RepoRef};
    use ibid_core::ids::{ClaimId, DeviceId, EntityId, MessageId, QuestionId};
    use ibid_core::model::{
        AttachmentRef, Claim, Entity, EntityKind, Message, MessageState, Question, Relation,
        Retraction,
    };
    use ibid_core::ports::{AskedQuestion, Repos, SearchMode, Store, StoreError, StructureBatch};
    use ibid_core::testing::MemStore;

    /// `MemStore`, with `search_text` held until the test releases it (drop the `Sender` from
    /// `new`).
    pub(crate) struct SlowSearch {
        pub(crate) inner: Arc<MemStore>,
        gate: Mutex<Receiver<()>>,
        /// The queries that reached the text search, in order.
        pub(crate) asked: Mutex<Vec<String>>,
        pub(crate) calls: AtomicUsize,
        /// The next text search panics.
        pub(crate) panic_next: AtomicBool,
        /// The retraction and conclusion writes fail without writing anything.
        pub(crate) fail_writes: AtomicBool,
        /// The read of a message's items fails (the card is not built).
        pub(crate) fail_reads: AtomicBool,
    }

    impl SlowSearch {
        pub(crate) fn new(inner: Arc<MemStore>) -> (Arc<Self>, Sender<()>) {
            let (release, gate) = channel();
            let me = Self {
                inner,
                gate: Mutex::new(gate),
                asked: Mutex::default(),
                calls: AtomicUsize::new(0),
                panic_next: AtomicBool::new(false),
                fail_writes: AtomicBool::new(false),
                fail_reads: AtomicBool::new(false),
            };
            (Arc::new(me), release)
        }
    }

    macro_rules! forward {
        ($($name:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => {
            $(async fn $name(&self, $($a: $t),*) -> $r {
                self.inner.$name($($a),*).await
            })*
        };
    }

    impl Store for SlowSearch {
        fn device(&self) -> DeviceId {
            self.inner.device()
        }
        async fn set_project_color(
            &self,
            project: EntityId,
            color: ibid_core::model::ProjectColor,
            at: DateTime<Utc>,
        ) -> Result<(), StoreError> {
            if self.fail_writes.load(Ordering::SeqCst) {
                return Err(StoreError::Backend("banco de teste fora do ar".into()));
            }
            self.inner.set_project_color(project, color, at).await
        }
        async fn search_text(
            &self,
            query: &str,
            mode: SearchMode,
            limit: usize,
        ) -> Result<Vec<Claim>, StoreError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.asked
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(query.to_owned());
            assert!(
                !self.panic_next.swap(false, Ordering::SeqCst),
                "test search panicked"
            );
            // Released when the test drops the `Sender`: from then on, no waiting.
            let _ = self.gate.lock().unwrap_or_else(|e| e.into_inner()).recv();
            self.inner.search_text(query, mode, limit).await
        }
        async fn add_retractions(&self, rs: &[Retraction]) -> Result<(), StoreError> {
            if self.fail_writes.load(Ordering::SeqCst) {
                return Err(StoreError::Backend("banco de teste fora do ar".into()));
            }
            self.inner.add_retractions(rs).await
        }
        async fn claims_of_message(&self, m: MessageId) -> Result<Vec<Claim>, StoreError> {
            if self.fail_reads.load(Ordering::SeqCst) {
                return Err(StoreError::Backend("banco de teste fora do ar".into()));
            }
            self.inner.claims_of_message(m).await
        }
        async fn conclude_claim(&self, relation: &Relation) -> Result<(), StoreError> {
            if self.fail_writes.load(Ordering::SeqCst) {
                return Err(StoreError::Backend("banco de teste fora do ar".into()));
            }
            self.inner.conclude_claim(relation).await
        }
        forward! {
            add_message(m: &Message, attachments: &[(AttachmentRef, Vec<u8>)]) -> Result<(), StoreError>;
            attachment(sha256: &str) -> Result<Vec<u8>, StoreError>;
            message(id: MessageId) -> Result<Message, StoreError>;
            message_state(id: MessageId) -> Result<MessageState, StoreError>;
            set_message_state(id: MessageId, s: MessageState, at: DateTime<Utc>) -> Result<(), StoreError>;
            oldest_waiting() -> Result<Option<Message>, StoreError>;
            messages_before(before: Option<MessageId>, limit: usize) -> Result<Vec<Message>, StoreError>;
            messages_from(from: ibid_core::ports::Since, limit: usize) -> Result<Vec<Message>, StoreError>;
            notes_per_day(offset: chrono::FixedOffset) -> Result<Vec<ibid_core::history::DayCount>, StoreError>;
            commit_batch(b: &StructureBatch) -> Result<(), StoreError>;
            add_entity(e: &Entity) -> Result<(), StoreError>;
            entity_by_name(kind: EntityKind, name: &str) -> Result<Option<Entity>, StoreError>;
            entities(kind: EntityKind) -> Result<Vec<Entity>, StoreError>;
            entity(id: EntityId) -> Result<Option<Entity>, StoreError>;
            survivor(id: EntityId) -> Result<Option<EntityId>, StoreError>;
            merge_entities(from: EntityId, into: EntityId, at: DateTime<Utc>) -> Result<(), StoreError>;
            claims_of_entity(e: EntityId) -> Result<Vec<Claim>, StoreError>;
            claims_of_entity_before(e: EntityId, before: DateTime<Utc>, skip: usize, limit: usize) -> Result<Vec<Claim>, StoreError>;
            retractions_touching(claims: &[ClaimId], relations: &[ibid_core::ids::RelationId]) -> Result<Vec<Retraction>, StoreError>;
            claim(id: ClaimId) -> Result<Option<Claim>, StoreError>;
            relations_touching(claims: &[ClaimId]) -> Result<Vec<Relation>, StoreError>;
            retractions() -> Result<Vec<Retraction>, StoreError>;
            supersede_claim(new: &Claim, relation: &Relation) -> Result<(), StoreError>;
            question(id: QuestionId) -> Result<Question, StoreError>;
            open_questions() -> Result<Vec<Question>, StoreError>;
            questions_of_message(m: MessageId) -> Result<Vec<AskedQuestion>, StoreError>;
            resolve_question(id: QuestionId, answer: Option<&str>, retractions: &[Retraction], next: MessageState, at: DateTime<Utc>) -> Result<(), StoreError>;
            setting(key: &str) -> Result<Option<String>, StoreError>;
            set_setting(key: &str, value: &str, at: DateTime<Utc>) -> Result<(), StoreError>;
            purge_message(id: MessageId, at: DateTime<Utc>) -> Result<Vec<String>, StoreError>;
            project_colors() -> Result<std::collections::HashMap<EntityId, ibid_core::model::ProjectColor>, StoreError>;
            rename_project(project: EntityId, name: &str, at: DateTime<Utc>) -> Result<(), StoreError>;
            set_project_excluded(project: EntityId, excluded: bool, retractions: &[Retraction], at: DateTime<Utc>) -> Result<(), StoreError>;
            excluded_projects() -> Result<Vec<(Entity, DateTime<Utc>)>, StoreError>;
        }
    }

    impl Repos for SlowSearch {
        forward! {
            set_repo_link(project: EntityId, repo: &RepoRef, linked: bool, at: DateTime<Utc>) -> Result<(), StoreError>;
            repos_of_project(project: EntityId) -> Result<Vec<RepoRef>, StoreError>;
            linked_repos() -> Result<Vec<RepoRef>, StoreError>;
            set_repo_account(repo: &RepoRef, login: Option<&str>, at: DateTime<Utc>) -> Result<(), StoreError>;
            repo_account(repo: &RepoRef) -> Result<Option<String>, StoreError>;
            put_host_items(items: &[HostItem]) -> Result<(), StoreError>;
            host_items(repo: &RepoRef) -> Result<Vec<HostItem>, StoreError>;
            host_items_sharing(repos: &[RepoRef], words: &std::collections::HashSet<String>, limit: usize) -> Result<(Vec<HostItem>, ibid_core::host::TitleStats), StoreError>;
            host_item(at: &ItemRef) -> Result<Option<HostItem>, StoreError>;
            forget_host_items(items: &[ItemRef]) -> Result<(), StoreError>;
            last_read(repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError>;
            set_last_read(repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError>;
            read_cap(repo: &RepoRef) -> Result<Option<ibid_core::host::Capped>, StoreError>;
            set_read_cap(repo: &RepoRef, cap: Option<ibid_core::host::Capped>) -> Result<(), StoreError>;
        }
    }
}
pub(crate) use slow_search::SlowSearch;
