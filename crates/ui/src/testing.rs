//! Ajudas dos testes de tela: o app sem janela, a 1280×800. O ambiente é vazio: nenhum teste
//! chega ao banco real, nem a um modelo de verdade (sem `PATH`, nenhum programa é achado).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    /// Os endereços que a janela deste teste mandou abrir no navegador.
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// O `open_url` dos testes: anota o endereço e não abre nada.
pub fn record_url(url: &str) -> bool {
    OPENED.with(|o| o.borrow_mut().push(url.to_owned()));
    true
}

/// O que a janela deste teste mandou abrir no navegador até agora.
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
        panel: None,
    }
}

thread_local! {
    /// O que a janela deste teste pôs na área de transferência.
    static COPIED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// O `copy` dos testes: anota o texto e não toca a área de transferência real, que aceita na
/// hora (ou recusa, com `refuse_copies`).
pub fn record_copy(_: &mut rune::Tx, text: &str, _key: &str) -> Option<bool> {
    if REFUSE.get() {
        return Some(false);
    }
    COPIED.with(|c| c.borrow_mut().push(text.to_owned()));
    Some(true)
}

thread_local! {
    /// A área de transferência dos testes recusa as cópias.
    static REFUSE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Faz a área de transferência dos testes recusar (ou aceitar de novo) as cópias.
pub fn refuse_copies(yes: bool) {
    REFUSE.set(yes);
}

/// O que a janela deste teste copiou até agora.
pub fn copied() -> Vec<String> {
    COPIED.with(|c| c.borrow().clone())
}

/// O estado com este chat na tela.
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

/// Com a alça do app: "Tentar de novo" da tela de erro começa um trabalhador (sobre o banco
/// temporário do teste e o ambiente vazio).
pub fn rt_sized(state: State, size: (f32, f32), dark: bool) -> Runtime<State> {
    let mut rt =
        app(move |handle| State { handle, ..state }).headless_runtime(size, Env::new(dark, 1.0));
    rt.frame(0.0);
    // O que se mede no primeiro quadro (a altura da frase do rodapé) volta a desenhar a vista.
    rt.frame(0.0);
    rt
}

/// O elemento de chave `key` no último quadro.
pub fn el(rt: &Runtime<State>, key: &str) -> ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("sem elemento «{key}»"))
}

/// O texto de um elemento de texto, ou o do primeiro texto dentro dele (um botão), sem os
/// isolamentos bidirecionais que o Rune põe em volta das marcações.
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

pub fn click(rt: &mut Runtime<State>, key: &str) {
    rt.click(key);
    rt.frame(0.016);
}

/// A chave de uma peça de uma mensagem: `msg-<uuid>`.
pub fn key(prefix: &str, id: ibid_core::ids::MessageId) -> String {
    format!("{prefix}-{}", id.0)
}

/// O chat de `chat` numa janela de 1280×800, tema claro.
pub fn chat_rt(chat: crate::state::Chat) -> Runtime<State> {
    rt(chat_state(chat))
}

/// O chat dentro do estado.
pub fn chat_of(rt: &Runtime<State>) -> &crate::state::Chat {
    match &rt.state.screen {
        Screen::Fatal(e) => panic!("tela de erro: {e:?}"),
        _ => &rt.state.chat,
    }
}

/// Uma resposta do modelo de mentira.
pub enum Reply {
    Ok(String),
    Err(StructurerError),
    /// A chamada entra em pânico: um erro do próprio ibid no meio do trabalho.
    Panic,
}

/// Modelo de mentira que espera cada resposta pelo canal: a chamada fica parada até o teste
/// mandar. Diz ser o Sonnet do Claude Code. Sem quem mande, responde "indisponível". Como o
/// programa de verdade, uma resposta que já chegou vence o `cancel`; esperando, o `cancel` corta.
#[derive(Clone)]
pub struct Scripted {
    /// A bandeira que o trabalhador deu ao achar o modelo.
    pub cancel: Cancel,
    /// Um programa falso (script num diretório temporário do teste): a chamada roda ele pelo
    /// adaptador de verdade, com a mesma bandeira, em vez de esperar o canal.
    pub program: Option<std::path::PathBuf>,
    replies: Arc<Mutex<Receiver<Reply>>>,
    calls: Arc<AtomicUsize>,
    /// Os prompts recebidos, em ordem.
    pub prompts: Arc<Mutex<Vec<String>>>,
    /// O modelo que diz ser: o guardado nos ajustes quando foi achado (`sonnet` sem nenhum).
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
            Ok(Reply::Panic) => panic!("modelo de teste em pânico"),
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

/// O trabalhador dos testes: um banco compartilhado com o teste, um relógio parado e, se houver,
/// o modelo de mentira.
pub struct TestBackend<S> {
    pub store: Arc<S>,
    /// Compartilhado: o teste anda com o relógio do trabalhador.
    pub clock: Arc<FixedClock>,
    /// Achado em cada procura enquanto estiver aqui; sem ele, a procura diz que não há modelo
    /// (desinstalado). O teste guarda um clone para "configurar" o modelo com o app aberto.
    pub model: Arc<Mutex<Option<Scripted>>>,
    /// A procura do modelo espera um sinal aqui antes de responder: um `--version` demorado.
    pub gate: Option<Mutex<Receiver<()>>>,
    /// Há provedor nas configurações (sem modelo achado, as notas ficam "Na fila").
    pub configured: bool,
    /// O GitHub de mentira; `None`: sem `gh`.
    pub host: Option<TestHost>,
    /// Os programas de modelo que a procura acha (nenhum `--version` de verdade).
    pub installed: Vec<Installed>,
    /// A procura dos programas espera um sinal aqui antes de responder.
    pub detect_gate: Option<Mutex<Receiver<()>>>,
    /// O tamanho do arquivo de notas.
    pub db_bytes: Option<u64>,
    /// Como o app: o programa vem do que está guardado nos ajustes, e sem programa guardado a
    /// procura não acha modelo nenhum.
    pub from_store: bool,
    /// Como o `--version` de verdade: com a bandeira de pé, a procura é cortada e não acha nada.
    pub version_obeys_flag: bool,
    /// Quantas procuras do modelo já terminaram.
    pub searches: Arc<std::sync::atomic::AtomicUsize>,
}

/// Conta uma procura quando ela termina, por qualquer caminho.
struct Counted<'a>(&'a std::sync::atomic::AtomicUsize);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// O `FakeHost` do core, compartilhado com o teste (que lê as chamadas); com `gate`, cada
/// leitura de repositório espera um sinal: um `gh` demorado.
#[derive(Clone)]
pub struct TestHost {
    pub fake: Arc<FakeHost>,
    pub gate: Option<Arc<Mutex<Receiver<()>>>>,
    /// A leitura entra em pânico: um erro do próprio ibid no meio dela.
    pub broken: bool,
    /// A leitura deste repositório entra em pânico (as outras não).
    pub break_on: Option<RepoRef>,
    /// Um `gh` falso (script num diretório temporário do teste, achado por caminho explícito):
    /// as leituras vão a ele pelo adaptador de verdade, com a bandeira do trabalhador, depois de
    /// anotadas no `fake`.
    pub gh: Option<ibid_github::GhHost>,
}

impl TestHost {
    pub fn new(fake: FakeHost) -> Self {
        Self {
            fake: Arc::new(fake),
            gate: None,
            broken: false,
            break_on: None,
            gh: None,
        }
    }
}

impl CodeHost for TestHost {
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.fake.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        assert!(!self.broken, "leitura de teste em pânico");
        assert!(
            self.break_on.as_ref() != Some(repo),
            "leitura de teste em pânico neste repositório"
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
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        let fake = self.fake.item(at).await;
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
        // Como o app: o modelo guardado nos ajustes quando a procura acontece.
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
        self.installed.clone()
    }
    fn db_bytes(&self) -> Option<u64> {
        self.db_bytes
    }
}

/// O chat numa janela de 1280×800 com um trabalhador de verdade sobre `backend`.
pub fn worker_rt<B: Backend>(chat: crate::state::Chat, backend: B) -> Runtime<State> {
    let mut rt = app(move |handle| {
        let handle = handle.expect("a alça do app");
        let worker = Worker::spawn(backend, crate::events::report_to(handle.clone()))
            .expect("as threads do trabalhador");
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

/// Quadros de 16 ms até `done`, esperando o trabalhador (no máximo 5 s de verdade).
pub fn settle(rt: &mut Runtime<State>, what: &str, done: impl Fn(&Runtime<State>) -> bool) {
    let limit = Instant::now() + Duration::from_secs(5);
    loop {
        rt.frame(0.016);
        if done(rt) {
            return;
        }
        assert!(Instant::now() < limit, "esperou demais: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// O chat das notas com um trabalhador de verdade e o modelo de mentira; o relógio do
/// trabalhador para na hora das notas.
pub fn with_model(notes: &crate::sample::Notes) -> (Runtime<State>, Sender<Reply>) {
    use ibid_core::ports::Clock;
    let (model, replies, _) = Scripted::new();
    let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
    let backend = TestBackend::new(notes.shared(), clock, Some(model));
    (worker_rt(notes.chat(), backend), replies)
}

/// Aperta `key` com `mods` e desenha um quadro.
pub fn press(rt: &mut Runtime<State>, key: rune::Key, mods: rune::Mods) {
    rt.key(rune::KeyEvent { key, mods });
    rt.frame(0.016);
}

/// Escreve `s` tecla por tecla no que tem o foco.
pub fn typ(rt: &mut Runtime<State>, s: &str) {
    for c in s.chars() {
        press(rt, rune::Key::Text(c.to_string()), rune::Mods::default());
    }
}

pub const CTRL: rune::Mods = rune::Mods {
    ctrl: true,
    ..rune::Mods::NONE
};

/// Tab até `key` ficar com o foco (no máximo 300 vezes).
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
    panic!("o Tab não chega a «{key}»");
}

/// O anel de foco que o quadro desenhou em volta de `key`: um contorno de 2 na cor de foco,
/// 2 para fora da borda (`.is-focus` de `components.css`).
pub fn drawn_ring(rt: &rune::Runtime<crate::state::State>, key: &str) -> bool {
    let [x, y, w, h] = rt.presented(key).unwrap().0;
    let out = crate::theme::size::FOCUS_RING + crate::theme::size::FOCUS_OFFSET;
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
            && i.params[0] == crate::theme::size::FOCUS_RING
            && i.border
                .iter()
                .zip(focus)
                .all(|(a, b)| (a - b).abs() < 0.01)
    })
}

/// Um banco numa pasta temporária, que vive enquanto a pasta viver.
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

/// O chat com um trabalhador sobre `db`, sem modelo, e o campo em foco.
pub fn on(db: &Db) -> Runtime<State> {
    let backend = TestBackend::new(
        db.store.clone(),
        FixedClock::at(&ibid_core::ports::Clock::now(&db.clock).to_rfc3339()),
        None,
    );
    let chat = crate::load::load_chat(&*db.store, &db.clock, crate::load::PAGE).unwrap();
    let mut rt = worker_rt(chat, backend);
    let (x, y) = rt.find("field").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.016);
    rt
}

/// Uma peça da guia sozinha numa janela sem estado do app: os testes de `parts` e `button`.
pub mod probe {
    use rune::{App, AppSpec, Cx, El, ElementInfo, Env, Runtime, col};

    use crate::theme::{Theme, space, theme};

    /// Uma peça sozinha na janela, sobre o tema claro; `presses` conta os apertos.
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
            .unwrap_or_else(|| panic!("sem elemento «{key}»"))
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

/// Um banco de teste cuja busca por texto espera ser solta, ou entra em pânico: a thread de
/// buscar com uma busca lenta.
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

    /// `MemStore`, com `search_text` parada até o teste soltar (largar o `Sender` de `new`).
    pub(crate) struct SlowSearch {
        pub(crate) inner: Arc<MemStore>,
        gate: Mutex<Receiver<()>>,
        /// As consultas que chegaram à busca por texto, na ordem.
        pub(crate) asked: Mutex<Vec<String>>,
        pub(crate) calls: AtomicUsize,
        /// A próxima busca por texto entra em pânico.
        pub(crate) panic_next: AtomicBool,
        /// As gravações de retratação e de conclusão falham sem gravar nada.
        pub(crate) fail_writes: AtomicBool,
        /// A leitura dos itens de uma mensagem falha (o cartão não se monta).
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
                "busca de teste em pânico"
            );
            // Solta quando o teste larga o `Sender`: daí em diante, nenhuma espera.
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
            commit_batch(b: &StructureBatch) -> Result<(), StoreError>;
            add_entity(e: &Entity) -> Result<(), StoreError>;
            entity_by_name(kind: EntityKind, name: &str) -> Result<Option<Entity>, StoreError>;
            entities(kind: EntityKind) -> Result<Vec<Entity>, StoreError>;
            entity(id: EntityId) -> Result<Option<Entity>, StoreError>;
            merge_entities(from: EntityId, into: EntityId, at: DateTime<Utc>) -> Result<(), StoreError>;
            claims_of_entity(e: EntityId) -> Result<Vec<Claim>, StoreError>;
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
        }
    }

    impl Repos for SlowSearch {
        forward! {
            set_repo_link(project: EntityId, repo: &RepoRef, linked: bool, at: DateTime<Utc>) -> Result<(), StoreError>;
            repos_of_project(project: EntityId) -> Result<Vec<RepoRef>, StoreError>;
            linked_repos() -> Result<Vec<RepoRef>, StoreError>;
            put_host_items(items: &[HostItem]) -> Result<(), StoreError>;
            host_items(repo: &RepoRef) -> Result<Vec<HostItem>, StoreError>;
            host_item(at: &ItemRef) -> Result<Option<HostItem>, StoreError>;
            last_read(repo: &RepoRef) -> Result<Option<DateTime<Utc>>, StoreError>;
            set_last_read(repo: &RepoRef, at: DateTime<Utc>) -> Result<(), StoreError>;
        }
    }
}
pub(crate) use slow_search::SlowSearch;
