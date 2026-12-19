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
use crate::worker::{Event, Job, JobError, Seq, Worker};
use rune::QuitCleanup;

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
    /// A hora de agora para "Hoje" e "Ontem": a da leitura, trocada pela do relógio de parede
    /// quando muda o dia.
    pub now: DateTime<Utc>,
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
    /// O campo de cada nota enviada e ainda não guardada, com o número do pedido, na ordem:
    /// volta ao campo se não deu.
    pub sending: Vec<(Seq, TextEdit)>,
    /// Onde terminam, no começo do campo, as notas que voltaram (bytes): a próxima que voltar
    /// vem depois delas e antes do que se escreveu.
    pub restored: usize,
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
            clock: 0.0,
            tz: FixedOffset::east_opt(0).expect("UTC"),
            far_from_bottom: false,
            loading_older: false,
            provider: None,
            queued: false,
            started: HashMap::new(),
            took: HashMap::new(),
            sending: Vec::new(),
            restored: 0,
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
    /// A hora do relógio de parede, para "Hoje" e "Ontem" depois de suspender; `None` nas
    /// ferramentas e testes de tela, que ficam no dia do chat.
    pub now: Option<Box<dyn Fn() -> DateTime<Utc>>>,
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
        now: (!tooling).then(|| Box::new(Utc::now) as Box<dyn Fn() -> DateTime<Utc>>),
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
/// erro. Com a janela, começa o trabalhador e pede a ele o chat; sem as threads dele, a tela de
/// erro. A única leitura do banco na thread da janela: abrir o arquivo.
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
                match Worker::spawn(AppBackend::new(deps, &*s.env), report_to(h.clone())) {
                    Ok(worker) => {
                        let _ = worker.send(Job::Reload);
                        s.worker = Some(worker);
                    }
                    Err(e) => {
                        s.screen = Screen::Fatal(OpenError::Other {
                            path: s.db.clone().unwrap_or_default(),
                            detail: e.to_string(),
                        })
                    }
                }
            }
        }
        Err(e) => s.screen = Screen::Fatal(e),
    }
}

/// Ao fechar o app: o trabalhador grava as notas já enviadas, fora da thread da janela. O Rune
/// espera no máximo `QUIT_WAIT`.
pub fn close_worker(s: &mut State, cleanup: QuitCleanup, _: &mut Tx) {
    if let Some(w) = s.worker.take() {
        std::thread::spawn(move || {
            w.close();
            cleanup.finish();
        });
    }
}

/// Quanto o fechar espera as notas serem gravadas: a espera do banco ocupado (5 s) e uma folga.
pub const QUIT_WAIT: Duration = Duration::from_secs(6);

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
            c.tz = fresh.tz;
            c.source = fresh.source;
            c.stream_rev = c.stream_rev.wrapping_add(1);
            sync_popup(c, None);
        }
        Event::Captured(seq, card) => {
            c.sending.retain(|(s, _)| *s != seq);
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
            c.started.remove(&id);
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
        Event::Model(p) => {
            c.queued = p.is_none();
            c.provider = p;
            c.stream_rev = c.stream_rev.wrapping_add(1);
        }
        Event::Done(_) => c.send_error = None,
        Event::Failed(seq, e) => failed(c, seq, e),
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

/// Só o pedido que falhou muda: a nota dele volta ao campo, inteira e com as marcações.
fn failed(c: &mut Chat, seq: Option<Seq>, e: JobError) {
    if let Some(at) = seq.and_then(|seq| c.sending.iter().position(|(s, _)| *s == seq)) {
        let (_, note) = c.sending.remove(at);
        if e != JobError::NotShown {
            crate::view::composer::put_back(c, &note);
        }
    }
    c.send_error = match e {
        JobError::Note => Some(SendError::Note),
        JobError::NotShown => Some(SendError::Reload),
        JobError::Project(n) => Some(SendError::Project(n)),
        JobError::Person(n) => Some(SendError::Person(n)),
        JobError::Older => {
            c.loading_older = false;
            None
        }
        JobError::Undo(_) | JobError::Store(_) => Some(SendError::Store),
        JobError::Panicked => Some(SendError::Internal),
    };
    if seq.is_none() {
        // Quem organiza parou: a contagem pararia num número que não anda mais.
        c.started.clear();
        c.stream_rev = c.stream_rev.wrapping_add(1);
    }
}

/// A cada quadro (e quando pede para acordar): os segundos de "Organizando", o dia de "Hoje"
/// pelo relógio de parede (que anda também com o computador dormindo) e, a cada `RETRY_EVERY`,
/// as que ficaram sem resposta do modelo. `t`: o relógio dos quadros, em segundos.
pub fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let State {
        screen,
        worker,
        retry_at,
        now,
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
    if let Some(now) = now {
        let wall = now();
        let local = wall.with_timezone(&c.tz);
        if local.date_naive() != c.now.with_timezone(&c.tz).date_naive() {
            c.now = wall;
            changed = true;
        }
        let midnight = local
            .date_naive()
            .succ_opt()
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .and_then(|m| m.and_local_timezone(c.tz).single());
        if let Some(m) = midnight {
            tx.wake_at_wall_time(m.with_timezone(&Utc).into());
        }
    }
    let mut next: Option<f64> = None;
    if let Some(w) = worker {
        let at = *retry_at.get_or_insert(t + RETRY_EVERY);
        if t >= at {
            let _ = w.send(Job::RetryStalled);
            *retry_at = Some(t + RETRY_EVERY);
        }
        next = retry_at.map(|at| at - t);
    }
    for at in c.started.values() {
        let tick = 1.0 - (t - at).rem_euclid(1.0);
        next = Some(next.map_or(tick, |n| n.min(tick)));
    }
    if let Some(next) = next {
        tx.wake_after(Duration::from_secs_f64(next.max(0.001)));
    }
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

    mod window_side {
        use std::cell::Cell;
        use std::rc::Rc;

        use chrono::{DateTime, Utc};
        use rune::{Key, KeyEvent, Mods, Runtime, TextEdit};

        use crate::sample::Notes;
        use crate::state::{Chat, Screen, SendError, State, apply};
        use crate::testing::{chat_of, chat_rt, key, state, text_of};
        use crate::worker::{Event, Job, JobError, Worker};

        fn note(text: &str, pill: &str) -> TextEdit {
            let mut f = TextEdit::new("").rich();
            f.insert(text);
            f.insert_pill(pill, pill);
            f
        }

        fn tell(rt: &mut Runtime<State>, ev: Event) {
            rt.update(move |s, tx| apply(s, tx, ev));
            rt.frame(0.016);
        }

        fn pills(f: &TextEdit) -> Vec<String> {
            f.pills()
                .map(|(r, id)| format!("{id}@{}", r.start))
                .collect()
        }

        #[test]
        fn failed_sends_come_back_whole_in_order_with_their_pills_before_what_was_typed() {
            let mut chat = Chat {
                sending: vec![
                    (1, note("primeira nota ", "#notas")),
                    (2, note("segunda nota ", "@João")),
                ],
                ..Chat::default()
            };
            chat.field.insert("depois");
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            let c = chat_of(&rt);
            assert_eq!(
                c.field.text,
                "primeira nota #notas\nsegunda nota @João\ndepois"
            );
            assert_eq!(pills(&c.field), ["#notas@14", "@João@34"]);
            assert!(c.sending.is_empty());
            assert_eq!(c.send_error, Some(SendError::Note));
        }

        #[test]
        fn two_failed_sends_into_an_empty_field_read_first_then_second() {
            let chat = Chat {
                sending: vec![
                    (1, note("primeira nota ", "#notas")),
                    (2, note("segunda nota ", "@João")),
                ],
                ..Chat::default()
            };
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Note));
            tell(&mut rt, Event::Failed(Some(2), JobError::Note));
            let c = chat_of(&rt);
            assert_eq!(c.field.text, "primeira nota #notas\nsegunda nota @João");
            assert_eq!(pills(&c.field), ["#notas@14", "@João@34"]);
        }

        #[test]
        fn a_panicked_send_restores_its_own_text_and_the_next_captured_matches_its_stash() {
            let notes = Notes::new();
            notes.note("segunda nota: migração", None);
            let card = notes.chat().cards.pop().unwrap();
            let mut chat = notes.chat();
            chat.cards.clear();
            chat.sending = vec![
                (1, note("primeira nota ", "#notas")),
                (2, note("segunda nota: migração", "@João")),
            ];
            let mut rt = chat_rt(chat);
            tell(&mut rt, Event::Failed(Some(1), JobError::Panicked));
            assert_eq!(chat_of(&rt).field.text, "primeira nota #notas");
            assert_eq!(chat_of(&rt).sending.len(), 1);
            assert_eq!(chat_of(&rt).sending[0].0, 2);
            tell(&mut rt, Event::Captured(2, card));
            let c = chat_of(&rt);
            assert!(c.sending.is_empty());
            assert_eq!(c.field.text, "primeira nota #notas", "o campo não muda");
        }

        #[test]
        fn a_send_to_a_worker_that_is_gone_keeps_the_text_and_says_so() {
            let (worker, inbox) = Worker::idle();
            drop(inbox);
            let mut rt = crate::testing::rt(State {
                worker: Some(worker),
                ..state(Screen::Chat(Box::default()))
            });
            for c in "nota que fica".chars() {
                rt.key(KeyEvent {
                    key: Key::Text(c.to_string()),
                    mods: Mods::default(),
                });
            }
            rt.key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            rt.frame(0.016);
            let c = chat_of(&rt);
            assert_eq!(c.field.text, "nota que fica");
            assert!(c.sending.is_empty());
            assert_eq!(c.send_error, Some(SendError::Note));
        }

        #[test]
        fn a_failed_short_job_keeps_the_counters_and_the_next_success_clears_the_error() {
            let notes = Notes::new();
            let a = notes.note("organizando: ação", None);
            let b = notes.note("outra: migração", None);
            let mut chat = notes.chat();
            chat.started.insert(a, 0.0);
            let mut rt = chat_rt(chat);
            tell(
                &mut rt,
                Event::Failed(
                    Some(7),
                    JobError::Project(ibid_core::usecases::NameError::Taken),
                ),
            );
            assert!(chat_of(&rt).started.contains_key(&a), "a contagem segue");
            assert!(chat_of(&rt).send_error.is_some());
            tell(&mut rt, Event::Done(8));
            assert_eq!(
                chat_of(&rt).send_error,
                None,
                "o próximo que deu limpa a linha"
            );
            tell(&mut rt, Event::Removed(a));
            assert!(chat_of(&rt).started.is_empty(), "apagada, sem contagem");
            rt.update(move |s, _| {
                if let Screen::Chat(c) = &mut s.screen {
                    c.started.insert(b, 0.0);
                }
            });
            tell(
                &mut rt,
                Event::Failed(
                    None,
                    JobError::Store(ibid_core::ports::StoreError::NotFound),
                ),
            );
            assert!(chat_of(&rt).started.is_empty(), "quem organiza parou");
        }

        #[test]
        fn stalled_ones_are_asked_at_sixty_seconds_and_not_at_fifty_nine() {
            let (worker, inbox) = Worker::idle();
            let mut rt = crate::testing::rt(State {
                worker: Some(worker),
                ..state(Screen::Chat(Box::default()))
            });
            let start = rt.state.retry_at.expect("marcado no primeiro quadro") - 60.0;
            let asked = |inbox: &std::sync::mpsc::Receiver<_>| {
                inbox
                    .try_iter()
                    .filter(|(_, j)| *j == Job::RetryStalled)
                    .count()
            };
            rt.frame(59.0 - start);
            assert_eq!(asked(&inbox), 0, "aos 59 s, nada");
            rt.frame(1.0);
            assert_eq!(asked(&inbox), 1, "aos 60 s, uma vez");
        }

        #[test]
        fn today_moves_to_yesterday_by_the_wall_clock_after_midnight() {
            let notes = Notes::new();
            // 23h59m58s em Brasília.
            notes.at("2026-12-19T02:59:00Z");
            let id = notes.note("fim do dia: migração revista", None);
            notes.at("2026-12-19T02:59:58Z");
            let wall: Rc<Cell<DateTime<Utc>>> =
                Rc::new(Cell::new("2026-12-19T02:59:58Z".parse().unwrap()));
            let w = wall.clone();
            let mut rt = crate::testing::rt(State {
                now: Some(Box::new(move || w.get())),
                ..state(Screen::Chat(Box::new(notes.chat())))
            });
            assert!(text_of(&rt, "day-2026-12-18").starts_with("Hoje"));
            // O computador dormiu: o relógio dos quadros mal andou, o de parede passou da meia-noite.
            wall.set("2026-12-19T09:00:00Z".parse().unwrap());
            rt.frame(0.016);
            rt.frame(0.016);
            assert!(
                text_of(&rt, "day-2026-12-18").starts_with("Ontem"),
                "{}",
                text_of(&rt, "day-2026-12-18")
            );
            assert!(rt.find(&key("msg", id)).is_some());
        }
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
            let backend = TestBackend::new(
                notes.shared(),
                FixedClock::at(&notes.clock().now().to_rfc3339()),
                Some(model),
            );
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
            rt.frame(6.0);
            rt.frame(0.016);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Organizando · 9 s");
            rt.frame(1.0);
            assert_eq!(text_of(&rt, &key("waiting", a)), "Ainda organizando · 10 s");
            rt.frame(2.0);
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
        fn closing_the_app_writes_the_note_just_sent_and_lets_go_of_the_worker() {
            let notes = Notes::new();
            let store = notes.shared();
            let (mut rt, _model, _) = window(&notes);
            typ(&mut rt, "enviada ao fechar: migração");
            enter(&mut rt);
            rt.request_quit(rune::QuitReason::User);
            let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while rt.quit_cleanup_status() == rune::QuitCleanupStatus::Waiting {
                assert!(std::time::Instant::now() < limit, "o fechar não terminou");
                rt.frame(0.016);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            assert_eq!(rt.quit_cleanup_status(), rune::QuitCleanupStatus::Completed);
            assert!(rt.state.worker.is_none());
            let texts: Vec<String> =
                pollster::block_on(ibid_core::ports::Store::messages_before(&*store, None, 10))
                    .unwrap()
                    .into_iter()
                    .map(|m| m.text)
                    .collect();
            assert!(
                texts.contains(&"enviada ao fechar: migração".to_string()),
                "{texts:?}"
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
            let backend = TestBackend::<MemStore>::new(
                notes.shared(),
                FixedClock::at(&notes.clock().now().to_rfc3339()),
                None,
            );
            let mut rt = worker_rt(notes.chat(), backend);
            let _ = rt.state.worker.as_ref().unwrap().send(Job::Reload);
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
            // Os 59 s sem pedido estão em `stalled_ones_are_asked_at_sixty_seconds_and_not_at_fifty_nine`.
            rt.frame(61.0);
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
                    crate::worker::Event::Failed(Some(1), crate::worker::JobError::Older),
                )
            });
            rt.frame(0.016);
            assert!(!chat_of(&rt).loading_older);
        }
    }
}
