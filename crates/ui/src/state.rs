use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use ibid_core::card::Card;
use ibid_core::ids::MessageId;
use ibid_core::mentions::{MentionSource, Offers};
use ibid_core::usecases::NameError;
use ibid_core::usecases::SidebarRow;
use rune::{AppHandle, TextEdit, Tx};

use crate::compose::{AppBackend, DataDir, Env, OpenError, db_path, open};
use crate::compose_text::Trigger;
use crate::i18n::{Lang, lang_from_env};
use crate::load::PAGE;
use crate::view::composer::sync_popup;
use crate::worker::{Event, Job, JobError, Worker};

pub enum Screen {
    /// O banco não abriu: tela inteira, sem barra lateral.
    Fatal(OpenError),
    /// Numa caixa: o chat (com o campo de escrever) é grande perto do erro.
    Chat(Box<Chat>),
}

/// O chat: as mensagens carregadas, a barra lateral e o que a pessoa abriu.
pub struct Chat {
    /// Do mais antigo para o mais novo.
    pub cards: Vec<Card>,
    /// Há mensagens mais antigas que `cards[0]` no banco.
    pub more_above: bool,
    /// Tarefas e perguntas abertas em "Notas sem projeto".
    pub inbox_open: usize,
    pub projects: Vec<SidebarRow>,
    /// Cartões antigos abertos com um clique na linha compacta.
    pub expanded: HashSet<MessageId>,
    /// Mensagens longas mostradas inteiras ("Mostrar tudo").
    pub full_text: HashSet<MessageId>,
    /// Cartões com todos os itens à mostra ("Mostrar mais").
    pub all_items: HashSet<MessageId>,
    /// A hora de agora para "Hoje" e "Ontem": a da leitura, andando com o relógio dos quadros e
    /// trocada só quando muda o dia.
    pub now: DateTime<Utc>,
    /// O relógio dos quadros (segundos) quando `now` foi lido.
    pub now_at: f64,
    /// O relógio dos quadros no último `poll`: conta os segundos de "Organizando".
    pub clock: f64,
    /// O fuso da pessoa: horas e dias do fluxo.
    pub tz: FixedOffset,
    /// O fluxo está longe do fim: aparece "Ir para a última".
    pub far_from_bottom: bool,
    /// Chegou ao topo e pediu as mensagens anteriores; quem as busca é o trabalhador (etapa 6).
    pub loading_older: bool,
    /// O programa que organiza (`claude`…), quando se sabe: nomeia a falta de resposta.
    pub provider: Option<String>,
    /// Sem programa que organize: as notas ficam guardadas, "Na fila".
    pub queued: bool,
    /// As que o modelo está organizando, e quando (relógio dos quadros) começou.
    pub started: HashMap<MessageId, f64>,
    /// Quanto o modelo levou com as organizadas nesta sessão: o rodapé diz "· 4 s".
    pub took: HashMap<MessageId, Duration>,
    /// O campo de cada nota enviada e ainda não guardada, na ordem: volta ao campo se não deu.
    pub sending: Vec<TextEdit>,
    /// O campo de escrever: o texto, o cursor e as marcações escolhidas.
    pub field: TextEdit,
    /// A lista de `#` e `@` do `#` ou `@` que o cursor está escrevendo.
    pub popup: Option<PopupState>,
    /// O que a lista oferece: projetos, issues e PRs do cache e pessoas.
    pub source: MentionSource,
    /// O campo não conseguiu gravar; o texto continua nele.
    pub send_error: Option<SendError>,
    /// Muda a cada mudança no que o fluxo mostra: o fluxo só é montado de novo quando ela muda,
    /// não a cada tecla do campo.
    pub stream_rev: u64,
}

/// A lista aberta: para qual `#` ou `@`, o que ela oferece e qual opção está escolhida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupState {
    pub at: Trigger,
    pub offers: Offers,
    pub selected: usize,
    /// A consulta em que Escape a fechou: fica fechada até a consulta mudar.
    pub closed_at: Option<String>,
}

/// O que o campo não conseguiu gravar, e por quê. O texto para a pessoa fica em `i18n`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendError {
    /// A nota não foi guardada.
    Note,
    /// Guardada, mas a releitura falhou: o fluxo ainda não mostra a nota.
    Reload,
    /// "Criar o projeto" não criou.
    Project(NameError),
    /// "Criar a pessoa" não criou.
    Person(NameError),
    /// Outro trabalho não foi feito: o arquivo de notas não respondeu.
    Store,
    /// Um erro do próprio ibid interrompeu o trabalho.
    Internal,
}

impl Default for Chat {
    fn default() -> Self {
        Self {
            cards: Vec::new(),
            more_above: false,
            inbox_open: 0,
            projects: Vec::new(),
            expanded: HashSet::new(),
            full_text: HashSet::new(),
            all_items: HashSet::new(),
            now: DateTime::UNIX_EPOCH,
            now_at: 0.0,
            clock: 0.0,
            tz: FixedOffset::east_opt(0).expect("UTC"),
            far_from_bottom: false,
            loading_older: false,
            provider: None,
            queued: false,
            started: HashMap::new(),
            took: HashMap::new(),
            sending: Vec::new(),
            // Board 02: o campo já está em foco quando o chat abre.
            field: {
                let mut f = TextEdit::new("").rich();
                f.focused = true;
                f
            },
            popup: None,
            source: MentionSource::default(),
            send_error: None,
            stream_rev: 0,
        }
    }
}

pub struct State {
    pub screen: Screen,
    pub lang: Lang,
    /// O arquivo do banco, quando se sabe qual é: "Tentar de novo" reabre este, "Abrir a pasta"
    /// abre a pasta dele.
    pub db: Option<PathBuf>,
    /// Abre uma pasta no gerenciador de arquivos e diz se conseguiu começar; os testes trocam
    /// por um que só anota.
    pub open_folder: fn(&Path) -> bool,
    /// A última tentativa de abrir a pasta não começou: a tela mostra onde ela fica.
    pub folder_failed: bool,
    /// Leitura do ambiente (`IBID_DB`, `HOME`…); os testes trocam por uma que não toca o real.
    pub env: Box<Env>,
    /// A pasta de dados do sistema (`dirs::data_dir`); os testes trocam por uma temporária ou nenhuma.
    pub data_dir: DataDir,
    pub handle: Option<AppHandle<State>>,
    /// Quem guarda e organiza, fora da thread da janela; `None` sem banco (cenas e testes de tela).
    pub worker: Option<Worker>,
    /// Quando (relógio dos quadros) pedir de novo as que ficaram sem resposta do modelo.
    pub retry_at: Option<f64>,
}

/// Depois de tantos segundos, "Organizando" vira "Ainda organizando".
pub const STILL_AFTER: f64 = 10.0;
/// De quanto em quanto tempo as que ficaram sem resposta do modelo são tentadas de novo.
pub const RETRY_EVERY: f64 = 60.0;

/// O estado do começo. Com uma opção de ferramenta do Rune (`--snap`, `--scene`, `--tree`…) não
/// abre banco nenhum nem começa o trabalhador: as cenas montam a tela que querem.
pub fn start(
    tooling: bool,
    env: Box<Env>,
    data_dir: DataDir,
    open_folder: fn(&Path) -> bool,
    handle: Option<AppHandle<State>>,
) -> State {
    let lang = lang_from_env(|k| env(k).and_then(|v| v.into_string().ok()));
    let mut s = State {
        screen: Screen::Chat(Box::default()),
        lang,
        db: None,
        open_folder,
        folder_failed: false,
        env,
        data_dir,
        handle,
        worker: None,
        retry_at: None,
    };
    if !tooling {
        open_chat(&mut s);
    }
    s
}

/// O gerenciador de arquivos do sistema; uma thread espera por ele para não deixar zumbi.
pub fn system_open_folder(dir: &Path) -> bool {
    match std::process::Command::new("xdg-open").arg(dir).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

/// Abre o banco `s.db` (ou o que `db_path` indicar, guardando-o em `s.db`) e mostra o chat ou o
/// erro. Com a janela, começa o trabalhador e pede a ele o chat. A única leitura do banco na
/// thread da janela: abrir o arquivo.
pub fn open_chat(s: &mut State) {
    let path = match &s.db {
        Some(p) => Ok(p.clone()),
        None => db_path(&*s.env, s.data_dir),
    };
    let opened = path.and_then(|p| {
        let opened = open(&p);
        s.db = Some(p);
        opened
    });
    match opened {
        Ok(deps) => {
            s.screen = Screen::Chat(Box::default());
            if let Some(h) = &s.handle {
                let worker = Worker::spawn(AppBackend::new(deps, &*s.env), report_to(h.clone()));
                worker.send(Job::Reload);
                s.worker = Some(worker);
            }
        }
        Err(e) => s.screen = Screen::Fatal(e),
    }
}

/// O que o trabalhador conta vira mudança no estado, na thread da janela.
pub fn report_to(handle: AppHandle<State>) -> impl Fn(Event) + Send + Sync + 'static {
    move |ev| handle.update(move |s, tx| apply(s, tx, ev))
}

/// Aplica o que o trabalhador contou.
pub fn apply(s: &mut State, tx: &mut Tx, ev: Event) {
    if let Event::Older(older) = ev {
        crate::view::stream::apply_older(s, tx, older, PAGE);
        return;
    }
    let Screen::Chat(c) = &mut s.screen else {
        return;
    };
    match ev {
        Event::Loaded(fresh) => {
            let fresh = *fresh;
            c.cards = fresh.cards;
            c.more_above = fresh.more_above;
            c.inbox_open = fresh.inbox_open;
            c.projects = fresh.projects;
            c.now = fresh.now;
            c.now_at = c.clock;
            c.tz = fresh.tz;
            c.provider = fresh.provider;
            c.queued = fresh.queued;
            c.source = fresh.source;
            c.stream_rev = c.stream_rev.wrapping_add(1);
            sync_popup(c, None);
        }
        Event::Captured(card) => {
            if !c.sending.is_empty() {
                c.sending.remove(0);
            }
            upsert(c, card);
            tx.scroll_to_bottom("stream");
        }
        Event::Started(id) => {
            c.started.insert(id, c.clock);
            c.stream_rev = c.stream_rev.wrapping_add(1);
        }
        Event::Finished(card, took) => {
            c.started.remove(&card.message.id);
            c.took.insert(card.message.id, took);
            upsert(c, card);
        }
        Event::Changed(card) => upsert(c, card),
        Event::Removed(id) => {
            c.cards.retain(|k| k.message.id != id);
            c.stream_rev = c.stream_rev.wrapping_add(1);
        }
        Event::Older(_) => {}
        Event::Sidebar(inbox, rows) => {
            c.inbox_open = inbox;
            c.projects = rows;
        }
        Event::Source(src) => {
            c.source = src;
            sync_popup(c, None);
        }
        Event::Created(offer) => crate::view::popup::created(c, &offer),
        Event::Failed(e) => failed(c, e),
    }
}

/// Põe o cartão no lugar do de mesma mensagem, ou no fim.
fn upsert(c: &mut Chat, card: Card) {
    match c.cards.iter_mut().find(|k| k.message.id == card.message.id) {
        Some(k) => *k = card,
        None => c.cards.push(card),
    }
    c.stream_rev = c.stream_rev.wrapping_add(1);
}

fn failed(c: &mut Chat, e: JobError) {
    c.send_error = match e {
        JobError::Note => {
            // A nota volta ao campo; o que se escreveu desde o envio vem depois dela.
            if !c.sending.is_empty() {
                let mut back = c.sending.remove(0);
                back.focused = c.field.focused;
                let typed = std::mem::take(&mut c.field.text);
                if !typed.is_empty() {
                    let end = back.text.len();
                    back.set_caret(end);
                    back.insert(&typed);
                }
                c.field = back;
            }
            Some(SendError::Note)
        }
        JobError::NotShown => {
            if !c.sending.is_empty() {
                c.sending.remove(0);
            }
            Some(SendError::Reload)
        }
        JobError::Project(n) => Some(SendError::Project(n)),
        JobError::Person(n) => Some(SendError::Person(n)),
        JobError::Older => {
            c.loading_older = false;
            None
        }
        JobError::Undo(_) => Some(SendError::Store),
        // Pode ter vindo de quem organiza: a contagem pararia num número que não anda mais.
        JobError::Store(_) => {
            c.started.clear();
            c.stream_rev = c.stream_rev.wrapping_add(1);
            Some(SendError::Store)
        }
        JobError::Panicked => {
            c.started.clear();
            c.stream_rev = c.stream_rev.wrapping_add(1);
            Some(SendError::Internal)
        }
    };
}

/// A cada quadro (e quando pede para acordar): os segundos de "Organizando", o dia de "Hoje"
/// depois da meia-noite e, a cada `RETRY_EVERY`, as que ficaram sem resposta do modelo.
/// `t`: o relógio dos quadros, em segundos (virtual sem janela).
pub fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let State {
        screen,
        worker,
        retry_at,
        ..
    } = s;
    let Screen::Chat(c) = screen else {
        return false;
    };
    let mut changed = false;
    let ticked = c
        .started
        .values()
        .any(|at| (c.clock - at).floor() != (t - at).floor());
    c.clock = t;
    if ticked {
        c.stream_rev = c.stream_rev.wrapping_add(1);
        changed = true;
    }
    let wall = c.now + chrono::Duration::milliseconds(((t - c.now_at) * 1000.0) as i64);
    let local = wall.with_timezone(&c.tz);
    if local.date_naive() != c.now.with_timezone(&c.tz).date_naive() {
        c.now = wall;
        c.now_at = t;
        changed = true;
    }
    let midnight = local
        .date_naive()
        .succ_opt()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|m| (m - local.naive_local()).num_milliseconds() as f64 / 1000.0)
        .unwrap_or(RETRY_EVERY);
    let mut next = midnight;
    if let Some(w) = worker {
        let at = *retry_at.get_or_insert(t + RETRY_EVERY);
        if t >= at {
            w.send(Job::RetryStalled);
            *retry_at = Some(t + RETRY_EVERY);
        }
        next = next.min(retry_at.unwrap_or(t) - t);
    }
    for at in c.started.values() {
        next = next.min(1.0 - (t - at).rem_euclid(1.0));
    }
    tx.wake_after(Duration::from_secs_f64(next.max(0.001)));
    changed
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn tooling_opens_no_database_and_reads_no_database_variable() {
        let asked = Rc::new(RefCell::new(Vec::<String>::new()));
        let a = asked.clone();
        let s = start(
            true,
            Box::new(move |k| {
                a.borrow_mut().push(k.to_owned());
                (k == "LANG").then(|| "pt_BR.UTF-8".into())
            }),
            || panic!("com ferramenta não procura a pasta de dados"),
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat(_)));
        assert!(s.worker.is_none(), "nem trabalhador");
        assert!(s.db.is_none());
        assert_eq!(s.lang, Lang::Pt);
        let asked = asked.borrow();
        assert!(
            !asked
                .iter()
                .any(|k| ["IBID_DB", "HOME", "XDG_DATA_HOME"].contains(&k.as_str())),
            "{asked:?}"
        );
    }

    #[test]
    fn a_normal_start_opens_the_database_the_environment_names() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("notas de migração.db");
        let d = db.clone();
        let s = start(
            false,
            Box::new(move |k| (k == "IBID_DB").then(|| d.clone().into())),
            || None,
            |_| true,
            None,
        );
        assert!(matches!(&s.screen, Screen::Chat(_)));
        assert_eq!(s.db.as_deref(), Some(db.as_path()));
        assert!(db.exists(), "o banco foi aberto e criado");
    }

    mod with_the_worker {
        use std::sync::atomic::Ordering;
        use std::sync::mpsc::Sender;

        use ibid_core::ids::MessageId;
        use ibid_core::model::{MessageState, StructureFailure};
        use ibid_core::ports::{Clock, StructurerError};
        use ibid_core::testing::{FixedClock, MemStore};
        use rune::{Key, KeyEvent, Mods, Runtime};

        use crate::sample::{Notes, item, reply};
        use crate::state::State;
        use crate::testing::{
            Reply, Scripted, TestBackend, chat_of, click, key, settle, text_of, worker_rt,
        };
        use crate::worker::Job;

        /// O chat das notas com um trabalhador e o modelo de mentira; o campo em foco.
        fn window(notes: &Notes) -> (Runtime<State>, Sender<Reply>, Scripted2) {
            let (model, replies, calls) = Scripted::new();
            let backend = TestBackend {
                store: notes.shared(),
                clock: FixedClock::at(&notes.clock().now().to_rfc3339()),
                model: Some(model),
            };
            let mut rt = worker_rt(notes.chat(), backend);
            let (x, y) = rt.find("field").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            (rt, replies, calls)
        }

        type Scripted2 = std::sync::Arc<std::sync::atomic::AtomicUsize>;

        fn typ(rt: &mut Runtime<State>, s: &str) {
            for c in s.chars() {
                rt.key(KeyEvent {
                    key: Key::Text(c.to_string()),
                    mods: Mods::default(),
                });
                rt.frame(0.016);
            }
        }

        fn enter(rt: &mut Runtime<State>) {
            rt.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            rt.frame(0.016);
        }

        fn id_of(rt: &Runtime<State>, text: &str) -> Option<MessageId> {
            chat_of(rt)
                .cards
                .iter()
                .find(|c| c.message.text == text)
                .map(|c| c.message.id)
        }

        fn task(text: &str) -> Reply {
            Reply::Ok(reply(&[item("task", text, &["notas"])], &[], None))
        }

        /// Uma nota organizada com um item: o cartão aberto do fim do fluxo.
        fn organized() -> (Notes, MessageId) {
            let notes = Notes::new();
            notes.project("notas");
            let id = notes.note(
                "ideia: tema escuro #notas",
                Some(Ok(reply(
                    &[item("idea", "Tema escuro", &["notas"])],
                    &[],
                    None,
                ))),
            );
            (notes, id)
        }

        #[test]
        fn a_sent_note_shows_at_once_with_the_spinner_and_typing_goes_on_while_the_model_works() {
            let (notes, old) = organized();
            let (mut rt, model, calls) = window(&notes);
            typ(&mut rt, "migração do banco");
            enter(&mut rt);
            settle(&mut rt, "a nota no fluxo", |rt| {
                id_of(rt, "migração do banco").is_some()
            });
            let a = id_of(&rt, "migração do banco").unwrap();
            assert!(rt.find(&key("spin", a)).is_some(), "com o anel");
            settle(&mut rt, "o modelo chamado", |_| {
                calls.load(Ordering::SeqCst) == 1
            });

            // O modelo não respondeu: a escrita continua e a segunda nota é guardada.
            let thirty = "migração não é só trocar banco";
            assert_eq!(thirty.chars().count(), 30);
            typ(&mut rt, thirty);
            assert_eq!(chat_of(&rt).field.text, thirty);
            enter(&mut rt);
            settle(&mut rt, "a segunda nota no fluxo", |rt| {
                id_of(rt, thirty).is_some()
            });
            let b = id_of(&rt, thirty).unwrap();
            assert!(rt.find(&key("spin", b)).is_some());
            assert!(
                rt.find(&key("result", old)).is_some(),
                "o antigo ainda aberto"
            );

            model.send(task("Rever a migração do banco")).unwrap();
            settle(&mut rt, "a primeira organizada", |rt| {
                rt.find(&key("result", a)).is_some()
            });
            assert!(rt.find(&key("result", old)).is_none(), "o antigo fechou");
            assert!(rt.find(&key("summary", old)).is_some(), "na linha compacta");
            assert!(
                rt.find(&key("spin", b)).is_some(),
                "a segunda ainda esperando"
            );
        }

        #[test]
        fn organizing_counts_seconds_and_says_still_after_ten_and_the_footer_says_how_long() {
            let (notes, old) = organized();
            let (mut rt, model, _) = window(&notes);
            typ(&mut rt, "o cache do build quebrou de novo");
            enter(&mut rt);
            settle(&mut rt, "começou a organizar", |rt| {
                !chat_of(rt).started.is_empty()
            });
            let a = id_of(&rt, "o cache do build quebrou de novo").unwrap();
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 0 s");
            rt.frame(3.0);
            rt.frame(0.016);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 3 s");
            rt.frame(9.0);
            rt.frame(0.016);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Ainda organizando · 12 s");
            model.send(task("Limpar o cache do build")).unwrap();
            settle(&mut rt, "organizada", |rt| {
                rt.find(&key("result", a)).is_some()
            });
            let via = text_of(&rt, &key("via", a));
            assert!(
                via.starts_with("Sonnet via Claude Code · ") && via.ends_with(" s"),
                "{via}"
            );
            rt.update(move |s, _| {
                if let crate::state::Screen::Chat(c) = &mut s.screen {
                    c.expanded.insert(old);
                    c.stream_rev += 1;
                }
            });
            rt.frame(0.016);
            assert_eq!(
                text_of(&rt, &key("via", old)),
                "Sonnet via Claude Code",
                "organizada antes desta sessão: sem os segundos"
            );
        }

        #[test]
        fn try_again_on_a_failed_message_shows_the_spinner_again() {
            let (notes, _) = organized();
            let failed = notes.note(
                "deploy na Fly falhou",
                Some(Err(StructurerError::Failed("resposta cortada".into()))),
            );
            let (mut rt, model, _) = window(&notes);
            assert!(rt.find(&key("spin", failed)).is_none());
            click(&mut rt, &key("retry", failed));
            settle(&mut rt, "o anel de novo", |rt| {
                rt.find(&key("spin", failed)).is_some()
            });
            assert!(rt.find(&key("failed", failed)).is_none());
            model.send(task("Ver o healthcheck do deploy")).unwrap();
            settle(&mut rt, "organizada", |rt| {
                rt.find(&key("result", failed)).is_some()
            });
        }

        #[test]
        fn without_a_model_a_sent_note_waits_queued_without_the_spinner() {
            let notes = Notes::new();
            let backend = TestBackend::<MemStore> {
                store: notes.shared(),
                clock: FixedClock::at(&notes.clock().now().to_rfc3339()),
                model: None,
            };
            let mut rt = worker_rt(notes.chat(), backend);
            rt.state.worker.as_ref().unwrap().send(Job::Reload);
            settle(&mut rt, "lido", |rt| chat_of(rt).queued);
            typ(&mut rt, "sem modelo: ação");
            enter(&mut rt);
            settle(&mut rt, "guardada", |rt| {
                id_of(rt, "sem modelo: ação").is_some()
            });
            let a = id_of(&rt, "sem modelo: ação").unwrap();
            assert_eq!(text_of(&rt, &key("waiting", a)), "Na fila");
            assert!(rt.find(&key("spin", a)).is_none());
        }

        #[test]
        fn stalled_messages_are_asked_again_every_sixty_seconds_of_the_window() {
            let notes = Notes::new();
            let stalled = notes.note("sem resposta: ação", Some(Err(StructurerError::Timeout)));
            let (mut rt, model, calls) = window(&notes);
            for _ in 0..3 {
                model.send(Reply::Err(StructurerError::Timeout)).unwrap();
            }
            // Ao começar, uma vez.
            settle(&mut rt, "a primeira tentativa", |_| {
                calls.load(Ordering::SeqCst) == 1
            });
            settle(&mut rt, "de volta a não organizada", |rt| {
                chat_of(rt).cards.iter().any(|c| {
                    c.message.id == stalled
                        && c.state == MessageState::Unstructured(StructureFailure::Timeout)
                }) && chat_of(rt).started.is_empty()
            });
            rt.frame(30.0);
            std::thread::sleep(std::time::Duration::from_millis(50));
            rt.frame(0.016);
            assert_eq!(calls.load(Ordering::SeqCst), 1, "antes dos 60 s, nada");
            rt.frame(31.0);
            settle(&mut rt, "a segunda tentativa", |_| {
                calls.load(Ordering::SeqCst) == 2
            });
        }

        #[test]
        fn reaching_the_top_loads_older_ones_through_the_worker() {
            let notes = Notes::new();
            for i in 0..60 {
                notes.note(&format!("nota {i}: ação"), Some(Ok(reply(&[], &[], None))));
            }
            let (mut rt, _model, _) = window(&notes);
            assert_eq!(chat_of(&rt).cards.len(), 50);
            rt.update(|_, tx| tx.scroll_to_instant("stream", 0.0, 0.0));
            rt.frame(0.016);
            settle(&mut rt, "as anteriores", |rt| chat_of(rt).cards.len() == 60);
            assert!(!chat_of(&rt).loading_older);
            assert!(!chat_of(&rt).more_above);
        }

        #[test]
        fn older_ones_that_fail_to_load_let_the_top_ask_again() {
            let notes = Notes::new();
            let mut rt = crate::testing::chat_rt(crate::state::Chat {
                loading_older: true,
                ..notes.chat()
            });
            rt.update(|s, tx| {
                crate::state::apply(
                    s,
                    tx,
                    crate::worker::Event::Failed(crate::worker::JobError::Older),
                )
            });
            rt.frame(0.016);
            assert!(!chat_of(&rt).loading_older);
        }

        #[test]
        fn today_moves_to_yesterday_after_midnight() {
            let notes = Notes::new();
            // 23h59m58s em Brasília.
            notes.at("2026-12-19T02:59:00Z");
            let id = notes.note("fim do dia: migração revista", None);
            notes.at("2026-12-19T02:59:58Z");
            let mut rt = crate::testing::chat_rt(notes.chat());
            assert!(text_of(&rt, "day-2026-12-18").starts_with("Hoje"));
            rt.frame(3.0);
            rt.frame(0.016);
            assert!(
                text_of(&rt, "day-2026-12-18").starts_with("Ontem"),
                "{}",
                text_of(&rt, "day-2026-12-18")
            );
            assert!(rt.find(&key("msg", id)).is_some());
        }
    }
}
