//! `ibid`: a linha de comando que liga o banco SQLite, o modelo e os casos de uso do núcleo.

mod messages;
mod model;

use chrono::{DateTime, Local, NaiveDate, Utc};
use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};
use ibid_core::host::{HostItem, HostItemKind, HostState, RepoRef};
use ibid_core::ids::{ClaimId, EntityId, MessageId, QuestionId};
use ibid_core::model::{Claim, EntityKind, INBOX_NAME, Message, MessageState, RelationKind};
use ibid_core::ports::{Clock, CodeHost, HostError, Repos, Store, StoreError};
use ibid_core::project_view::load_project;
use ibid_core::state::{Standing, standing};
use ibid_core::usecases::{self, RepoError, StructureOutcome};
use ibid_github::GhHost;
use ibid_providers::{ProviderKind, detect, models};
use ibid_store_sqlite::SqliteStore;
use model::Model;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "ibid", about = "Notas que se organizam sozinhas")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Cria projetos
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },
    /// Salva uma nota e a organiza
    Note {
        /// O texto da nota; use #projeto e @pessoa para marcar. Para um texto que seja
        /// exatamente --help ou -h, escreva `--` antes: ibid note -- --help
        #[arg(allow_hyphen_values = true, value_name = "TEXTO")]
        text: Option<String>,
        /// Imagem para anexar (png, jpg, gif ou webp); pode repetir
        #[arg(long = "image", value_name = "ARQUIVO")]
        images: Vec<PathBuf>,
    },
    /// Lista as notas mais recentes, com o código de cada uma
    Log {
        /// Quantas notas mostrar (padrão: 20)
        #[arg(short = 'n', value_name = "N", default_value_t = 20, hide_default_value = true, value_parser = clap::value_parser!(u32).range(1..))]
        count: u32,
        /// Mostra o código inteiro de cada nota (use se um código curto for ambíguo)
        #[arg(long)]
        full: bool,
    },
    /// Tenta organizar de novo uma nota que ficou esperando
    Retry {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
    },
    /// Desfaz o que uma nota produziu
    Undo {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
    },
    /// Refaz o que uma nota produziu
    Redo {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
    },
    /// Responde a pergunta que o modelo fez
    Answer {
        /// Código da pergunta (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        question: String,
        /// A resposta
        #[arg(allow_hyphen_values = true, value_name = "RESPOSTA")]
        text: String,
    },
    /// Descarta a pergunta que o modelo fez
    Dismiss {
        /// Código da pergunta (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        question: String,
    },
    /// Mostra os itens vigentes de um projeto
    Show {
        /// Nome do projeto, ou "Notas sem projeto"
        #[arg(value_name = "PROJETO")]
        project: String,
    },
    /// Procura itens por texto
    Search {
        /// O que procurar
        #[arg(value_name = "TEXTO")]
        text: String,
        /// Inclui itens substituídos, concluídos e desfeitos
        #[arg(long)]
        all: bool,
    },
    /// Apaga uma nota e o que veio dela, para sempre
    Purge {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
        /// Confirma que a nota deve ser apagada
        #[arg(long)]
        yes: bool,
    },
    /// Mostra os provedores de modelo e se dá para usá-los
    Providers,
    /// Mostra ou muda a configuração
    Config {
        #[command(subcommand)]
        what: Option<ConfigKey>,
    },
    /// Lê issues e PRs do GitHub pelo programa gh (o ibid nunca escreve no GitHub)
    Github {
        #[command(subcommand)]
        action: Option<GithubAction>,
    },
}

#[derive(Subcommand)]
enum GithubAction {
    /// Lista os repositórios a que a sua conta tem acesso
    Repos,
    /// Cria um projeto com o nome do repositório, liga e lê as issues e os PRs dele
    Import {
        /// O repositório, como acme/site
        #[arg(value_name = "DONO/REPO")]
        repo: String,
    },
    /// Liga um repositório a um projeto que já existe e lê as issues e os PRs dele
    Link {
        /// Nome do projeto
        #[arg(value_name = "PROJETO")]
        project: String,
        /// O repositório, como acme/site
        #[arg(value_name = "DONO/REPO")]
        repo: String,
    },
    /// Desliga um repositório de um projeto; as notas e os itens ficam
    Unlink {
        /// Nome do projeto
        #[arg(value_name = "PROJETO")]
        project: String,
        /// O repositório, como acme/site
        #[arg(value_name = "DONO/REPO")]
        repo: String,
    },
    /// Lê de novo as issues e os PRs dos repositórios ligados
    Read {
        /// Lê só os repositórios deste projeto
        #[arg(value_name = "PROJETO")]
        project: Option<String>,
    },
}

#[derive(Subcommand)]
enum ProjectAction {
    /// Cria um projeto
    Add {
        /// Nome do projeto
        #[arg(value_name = "NOME")]
        name: String,
    },
}

#[derive(Subcommand)]
enum ConfigKey {
    /// Escolhe o provedor de modelo (claude)
    Provider {
        /// Nome do provedor
        #[arg(value_name = "PROVEDOR")]
        value: String,
    },
    /// Escolhe o modelo do provedor (sonnet, haiku ou opus)
    Model {
        /// Nome do modelo
        #[arg(value_name = "MODELO")]
        value: String,
    },
    /// Troca as orientações do prompt (o formato da resposta não muda)
    Prompt {
        /// O novo texto das orientações
        #[arg(
            allow_hyphen_values = true,
            conflicts_with = "reset",
            value_name = "TEXTO"
        )]
        value: Option<String>,
        /// Volta às orientações do ibid
        #[arg(long)]
        reset: bool,
    },
}

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
    fn local_date(&self, at: DateTime<Utc>) -> NaiveDate {
        at.with_timezone(&Local).date_naive()
    }
}

type Res<T> = Result<T, String>;

// ---- saída ----

/// Toda saída passa por aqui. Cano fechado: o programa termina sem barulho (a menos que
/// `tolerate_closed`, para quem já gravou o que importa e ainda tem trabalho a fazer);
/// qualquer outro erro de escrita vira uma frase em stderr e código 1.
fn write_out(text: &str, tolerate_closed: bool) {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => {
            if !tolerate_closed {
                std::process::exit(0);
            }
        }
        Err(_) => {
            eprintln!("{}", messages::WRITE_FAILED);
            std::process::exit(1);
        }
    }
}

fn emit(line: &str) {
    write_out(&format!("{line}\n"), false);
}

macro_rules! say {
    ($($a:tt)*) => { emit(&format!($($a)*)) };
}

fn store_err(e: StoreError) -> String {
    messages::store(&e)
}

// ---- linha de comando em português ----

const HELP_ROOT: &str = "{about}\n\nUso: {usage}\n\nComandos:\n{subcommands}\n\nOpções:\n{options}";
const HELP_LEAF: &str =
    "{about}\n\nUso: {usage}\n\nArgumentos:\n{positionals}\n\nOpções:\n{options}";
const HELP_PLAIN: &str = "{about}\n\nUso: {usage}\n\nOpções:\n{options}";

/// `ibid note [OPÇÕES] [TEXTO]`: o clap só sabe escrever "[OPTIONS]" e "<COMMAND>", então a linha de uso é montada aqui.
fn usage_of(cmd: &clap::Command, path: &str) -> String {
    let mut u = format!("{path} [OPÇÕES]");
    for a in cmd.get_positionals() {
        let name = a
            .get_value_names()
            .and_then(|v| v.first())
            .map_or_else(|| a.get_id().to_string(), |v| v.to_string());
        if a.is_required_set() {
            u += &format!(" <{name}>");
        } else {
            u += &format!(" [{name}]");
        }
    }
    if cmd.has_subcommands() {
        u += if cmd.is_subcommand_required_set() {
            " <COMANDO>"
        } else {
            " [COMANDO]"
        };
    }
    u
}

fn localize(cmd: clap::Command, path: &str) -> clap::Command {
    let template = if cmd.has_subcommands() {
        HELP_ROOT
    } else if cmd.get_positionals().next().is_some() {
        HELP_LEAF
    } else {
        HELP_PLAIN
    };
    let usage = usage_of(&cmd, path);
    let subs: Vec<clap::Command> = cmd
        .get_subcommands()
        .cloned()
        .map(|c| {
            let p = format!("{path} {}", c.get_name());
            localize(c, &p)
        })
        .collect();
    cmd.disable_help_flag(true)
        .disable_help_subcommand(true)
        .subcommand_value_name("COMANDO")
        .subcommand_help_heading("Comandos")
        .override_usage(usage)
        .help_template(template)
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .action(ArgAction::Help)
                .help(messages::HELP_FLAG),
        )
        .mut_subcommands(|c| {
            subs.iter()
                .find(|s| s.get_name() == c.get_name())
                .cloned()
                .unwrap_or(c)
        })
}

fn parse() -> Cli {
    let cmd = localize(Cli::command(), "ibid");
    let parsed = cmd
        .try_get_matches()
        .and_then(|m| Cli::from_arg_matches(&m));
    match parsed {
        Ok(c) => c,
        Err(e) if !e.use_stderr() => {
            write_out(&e.render().to_string(), false);
            std::process::exit(0)
        }
        Err(_) => {
            eprintln!("{}", messages::USAGE);
            std::process::exit(2)
        }
    }
}

// ---- banco ----

fn db_path() -> Res<PathBuf> {
    if let Some(p) = std::env::var_os("IBID_DB").filter(|p| !p.is_empty()) {
        return Ok(p.into());
    }
    let dir = dirs::data_dir()
        .ok_or_else(|| messages::NO_DATA_DIR.to_owned())?
        .join("ibid");
    std::fs::create_dir_all(&dir).map_err(|_| messages::db_dir(&dir.display().to_string()))?;
    Ok(dir.join("ibid.db"))
}

fn open(path: &Path) -> Res<SqliteStore> {
    let shown = path.display().to_string();
    SqliteStore::open(path).map_err(|e| match e {
        StoreError::NewerVersion { .. } => messages::NEWER_DB.to_owned(),
        StoreError::NotADatabase => messages::not_a_db(&shown),
        _ => messages::db_open(&shown),
    })
}

fn main() -> ExitCode {
    let cli = parse();
    let result = db_path().and_then(|p| {
        let store = open(&p)?;
        pollster::block_on(run(&store, cli.command))
    });
    match result {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::from(1)
        }
    }
}

async fn run(s: &SqliteStore, cmd: Command) -> Res<u8> {
    match cmd {
        Command::Project {
            action: ProjectAction::Add { name },
        } => {
            let name = name.trim();
            if name.eq_ignore_ascii_case(messages::INBOX_LABEL) {
                return Err(messages::reserved_name(name));
            }
            usecases::create_project(s, &SystemClock, name)
                .await
                .map_err(|e| messages::name(&e, name))?;
            say!("{}", messages::project_added(name));
            Ok(0)
        }
        Command::Note { text, images } => note(s, text.as_deref(), &images).await,
        Command::Log { count, full } => log(s, count, full).await,
        Command::Retry { message } => retry(s, &message).await,
        Command::Undo { message } => {
            let id = find_message(s, &message).await?;
            usecases::undo_message(s, &SystemClock, id)
                .await
                .map_err(|e| messages::undo(&e, false))?;
            say!("{}", messages::UNDONE);
            Ok(0)
        }
        Command::Redo { message } => {
            let id = find_message(s, &message).await?;
            usecases::redo_message(s, &SystemClock, id)
                .await
                .map_err(|e| messages::undo(&e, true))?;
            say!("{}", messages::REDONE);
            Ok(0)
        }
        Command::Answer { question, text } => answer(s, &question, &text).await,
        Command::Dismiss { question } => {
            let q = find_question(s, &question).await?;
            usecases::dismiss(s, &SystemClock, q)
                .await
                .map_err(store_err)?;
            say!("{}", messages::DISMISSED);
            Ok(0)
        }
        Command::Show { project } => show(s, &project).await,
        Command::Search { text, all } => search(s, &text, all).await,
        Command::Purge { message, yes } => purge(s, &message, yes).await,
        Command::Providers => providers(s).await,
        Command::Config { what } => config(s, what).await,
        Command::Github { action } => github(s, action).await,
    }
}

// ---- códigos: os 8 últimos caracteres hexadecimais do UUID (os iniciais são o horário) ----

fn code_of(simple: &str) -> String {
    simple[simple.len().saturating_sub(8)..].to_owned()
}

fn mcode(id: MessageId) -> String {
    code_of(&id.0.simple().to_string())
}

fn qcode(id: QuestionId) -> String {
    code_of(&id.0.simple().to_string())
}

/// Aceita o id inteiro (com ou sem hífens) ou um final de pelo menos 8 caracteres hexadecimais.
fn pick<T: Copy>(items: &[(String, T)], given: &str, what: &str) -> Res<T> {
    let clean: String = given
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| *c != '-')
        .collect();
    if clean.len() < 8 {
        return Err(messages::code_too_short(given));
    }
    let hits: Vec<T> = items
        .iter()
        .filter(|(simple, _)| {
            clean.chars().all(|c| c.is_ascii_hexdigit()) && simple.ends_with(&clean)
        })
        .map(|(_, t)| *t)
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(messages::code_not_found(what, given)),
        _ => Err(messages::code_ambiguous(what, given)),
    }
}

async fn all_messages(s: &SqliteStore, limit: usize) -> Res<Vec<Message>> {
    s.messages(limit).await.map_err(store_err)
}

async fn find_message(s: &SqliteStore, given: &str) -> Res<MessageId> {
    let items: Vec<(String, MessageId)> = all_messages(s, usize::MAX)
        .await?
        .iter()
        .map(|m| (m.id.0.simple().to_string(), m.id))
        .collect();
    pick(&items, given, messages::NOTE_WORD)
}

async fn find_question(s: &SqliteStore, given: &str) -> Res<QuestionId> {
    let items: Vec<(String, QuestionId)> = s
        .open_questions()
        .await
        .map_err(store_err)?
        .iter()
        .map(|q| (q.id.0.simple().to_string(), q.id))
        .collect();
    pick(&items, given, messages::QUESTION_WORD)
}

/// O começo do texto, numa linha só.
fn start(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let flat = flat.trim();
    match flat.char_indices().nth(40) {
        Some((i, _)) => format!("{}…", flat[..i].trim_end()),
        None => flat.to_owned(),
    }
}

// ---- notas ----

fn mime_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn matches_type(mime: &str, b: &[u8]) -> bool {
    match mime {
        "image/png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => b.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/gif" => b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a"),
        _ => b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP",
    }
}

const MAX_IMAGE: u64 = 20 * 1024 * 1024;

/// Confere extensão, tamanho e conteúdo antes de ler tudo; o motivo sai em português.
fn read_image(path: &Path) -> Result<(String, Vec<u8>), &'static str> {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    let mime = mime_of(path).ok_or(messages::IMG_TYPE)?;
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        NotFound => messages::IMG_MISSING,
        PermissionDenied => messages::IMG_DENIED,
        _ => messages::IMG_UNREADABLE,
    })?;
    if meta.is_dir() {
        return Err(messages::IMG_DIR);
    }
    if meta.len() > MAX_IMAGE {
        return Err(messages::IMG_BIG);
    }
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        PermissionDenied => messages::IMG_DENIED,
        _ => messages::IMG_UNREADABLE,
    })?;
    if !matches_type(mime, &bytes) {
        return Err(messages::IMG_MISMATCH);
    }
    Ok((mime.to_owned(), bytes))
}

/// O que a organização imprime, guardado até a nota estar mesmo organizada: se quem lê a saída
/// fechou o cano, a nota não pode ter ficado esperando por causa disso.
#[derive(Default)]
struct Organized {
    /// Outras notas que estavam esperando e foram tratadas antes.
    others: Vec<String>,
    /// O que aconteceu com a nota pedida.
    target: Vec<String>,
    /// A nota pedida foi organizada, mas sem nenhum item.
    zero_items: bool,
    /// Motivo (em pt-BR), se a própria nota pedida falhou.
    failed: Option<String>,
}

impl Organized {
    fn print(&self, with_target: bool) {
        for l in self
            .others
            .iter()
            .chain(if with_target { &self.target[..] } else { &[] })
        {
            emit(l);
        }
    }
}

async fn organize_with(
    s: &SqliteStore,
    code: &str,
    model: Result<Model, String>,
    id: MessageId,
) -> Res<Organized> {
    match model {
        Ok(m) => organize(s, &m, id).await,
        Err(reason) => Ok(Organized {
            target: vec![messages::not_organized(&reason, code)],
            ..Organized::default()
        }),
    }
}

async fn note(s: &SqliteStore, text: Option<&str>, images: &[PathBuf]) -> Res<u8> {
    let mut files = Vec::new();
    for p in images {
        files
            .push(read_image(p).map_err(|why| messages::bad_image(&p.display().to_string(), why))?);
    }
    let id = usecases::capture(s, &SystemClock, text.unwrap_or(""), files)
        .await
        .map_err(|e| match e {
            usecases::CaptureError::Empty => messages::EMPTY_NOTE.to_owned(),
            usecases::CaptureError::Store(e) => store_err(e),
        })?;
    let code = mcode(id);
    // A primeira linha sai já: quem interromper durante a chamada do modelo sabe que a nota está
    // salva. Cano fechado aqui não impede de organizar; o resto só é escrito depois.
    write_out(&format!("{}\n", messages::note_saved(&code)), true);
    let done = organize_with(s, &code, model::load(s).await, id).await?;
    if done.zero_items {
        done.print(false);
        emit(&messages::zero_items(&code));
        return Ok(0);
    }
    done.print(true);
    if let Some(reason) = &done.failed {
        emit(&messages::organize_failed(reason, &code));
    }
    Ok(0)
}

async fn retry(s: &SqliteStore, given: &str) -> Res<u8> {
    let id = find_message(s, given).await?;
    let code = mcode(id);
    let state = s.message_state(id).await.map_err(store_err)?;
    match state {
        MessageState::AwaitingAnswer => return Err(messages::AWAITS_ANSWER.into()),
        // Organizada com zero itens ainda pode ser tentada de novo.
        MessageState::Structured if !usecases::retryable(s, id).await.map_err(store_err)? => {
            return Err(messages::ALREADY_ORGANIZED.into());
        }
        MessageState::Structured | MessageState::Waiting | MessageState::Unstructured(_) => {}
    }
    // Sem modelo, nada muda: o estado e o motivo da falha anterior continuam como estavam.
    let m = model::load(s)
        .await
        .map_err(|reason| messages::not_organized(&reason, &code))?;
    if state != MessageState::Waiting {
        usecases::retry(s, &SystemClock, id)
            .await
            .map_err(|e| match e {
                // Outra execução organizou entre a leitura do estado e agora.
                StoreError::Conflict => messages::ALREADY_ORGANIZED.to_owned(),
                e => store_err(e),
            })?;
    }
    let done = organize(s, &m, id).await?;
    done.print(false);
    match done.failed {
        Some(reason) => Err(messages::organize_failed(&reason, &code)),
        None => {
            if done.zero_items {
                emit(&messages::zero_items_after(&code));
            } else {
                for l in &done.target {
                    emit(l);
                }
            }
            Ok(0)
        }
    }
}

async fn answer(s: &SqliteStore, given: &str, text: &str) -> Res<u8> {
    let q = find_question(s, given).await?;
    let message = s.question(q).await.map_err(store_err)?.message;
    usecases::answer(s, &SystemClock, q, text)
        .await
        .map_err(store_err)?;
    let code = mcode(message);
    let done = organize_with(s, &code, model::load(s).await, message).await?;
    emit(messages::ANSWER_SAVED);
    done.print(true);
    if let Some(reason) = &done.failed {
        emit(&messages::organize_failed(reason, &code));
    }
    Ok(0)
}

/// Organiza as notas que esperam, da mais antiga até a `target`.
async fn organize(s: &SqliteStore, model: &Model, target: MessageId) -> Res<Organized> {
    let mut names = Names::default();
    let mut done = Organized::default();
    loop {
        match usecases::structure_next(s, model, &SystemClock)
            .await
            .map_err(store_err)?
        {
            StructureOutcome::Nothing => {
                // Outra execução pode ter organizado a nota pedida: mostra o que ficou gravado.
                let state = s.message_state(target).await.map_err(store_err)?;
                if matches!(
                    state,
                    MessageState::Structured | MessageState::AwaitingAnswer
                ) {
                    let head = messages::ORGANIZED.to_owned();
                    let (lines, empty) = stored_lines(s, &mut names, target, head).await?;
                    done.target = lines;
                    done.zero_items = empty;
                }
                return Ok(done);
            }
            StructureOutcome::Stored { message, .. } => {
                if message == target {
                    let (lines, empty) =
                        stored_lines(s, &mut names, message, messages::ORGANIZED.to_owned())
                            .await?;
                    done.target = lines;
                    done.zero_items = empty;
                    return Ok(done);
                }
                let m = s.message(message).await.map_err(store_err)?;
                let head = messages::organized_other(&start(&m.text));
                let (lines, _) = stored_lines(s, &mut names, message, head).await?;
                done.others.extend(lines);
            }
            StructureOutcome::Failed {
                message,
                why,
                detail,
            } => {
                let reason = messages::failure_reason(why, detail.as_ref());
                if message == target {
                    done.failed = Some(reason);
                    return Ok(done);
                }
                let m = s.message(message).await.map_err(store_err)?;
                done.others.push(messages::other_failed(
                    &start(&m.text),
                    &reason,
                    &mcode(message),
                ));
            }
        }
    }
}

/// Nomes dos projetos, buscados uma vez cada.
#[derive(Default)]
struct Names(HashMap<EntityId, Option<String>>);

impl Names {
    async fn projects(&mut self, s: &SqliteStore, c: &Claim) -> Res<String> {
        let mut out: Vec<String> = Vec::new();
        for id in &c.entities {
            if !self.0.contains_key(id) {
                let e = s.entity(*id).await.map_err(store_err)?;
                let name = e.filter(|e| e.kind == EntityKind::Project).map(|e| {
                    if e.name.eq_ignore_ascii_case(INBOX_NAME) {
                        messages::INBOX_LABEL.to_owned()
                    } else {
                        e.name
                    }
                });
                self.0.insert(*id, name);
            }
            if let Some(Some(n)) = self.0.get(id) {
                out.push(n.clone());
            }
        }
        Ok(out.join(", "))
    }

    /// `decisão · notas · texto (prazo …)`.
    async fn line(&mut self, s: &SqliteStore, c: &Claim) -> Res<String> {
        let mut out = format!(
            "{} · {} · {}",
            messages::kind(c.kind),
            self.projects(s, c).await?,
            c.text
        );
        if let Some(d) = c.due {
            out += &format!(" ({} {d})", messages::DUE);
        }
        Ok(out)
    }
}

/// As linhas que contam o que saiu de uma nota, e se ela ficou sem nenhum item nem pergunta.
async fn stored_lines(
    s: &SqliteStore,
    names: &mut Names,
    message: MessageId,
    head: String,
) -> Res<(Vec<String>, bool)> {
    let mut out = vec![head];
    let claims = s.claims_of_message(message).await.map_err(store_err)?;
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = s.relations_touching(&ids).await.map_err(store_err)?;
    let retractions = s.retractions().await.map_err(store_err)?;
    let st = standing(&claims, &relations, &retractions);
    // Itens desfeitos (por exemplo os pendentes que a resposta completou) não aparecem.
    let live: Vec<&Claim> = claims
        .iter()
        .filter(|c| matches!(st[&c.id], Standing::Current | Standing::Pending(_)))
        .collect();
    let asked = s.questions_of_message(message).await.map_err(store_err)?;
    let open = asked.iter().find(|a| a.resolution.is_none());
    let empty = live.is_empty() && open.is_none();
    if live.is_empty() {
        out.push(format!("  {}", messages::NOTHING_FOUND));
    }
    for c in live {
        let mut replaced = false;
        for r in relations
            .iter()
            .filter(|r| r.kind == RelationKind::Supersedes && r.from == c.id)
        {
            if let Some(old) = s.claim(r.to).await.map_err(store_err)? {
                out.push(format!("  - {}", names.line(s, &old).await?));
                replaced = true;
            }
        }
        let pending = if matches!(st[&c.id], Standing::Pending(_)) {
            format!(" ({})", messages::PENDING)
        } else {
            String::new()
        };
        out.push(format!(
            "  {}{}{pending}",
            if replaced { "+ " } else { "" },
            names.line(s, c).await?
        ));
    }
    if let Some(a) = open {
        out.push(messages::open_question(&a.question.text));
        for o in &a.question.options {
            out.push(format!("  · {o}"));
        }
        out.push(messages::answer_hint(&qcode(a.question.id)));
    }
    Ok((out, empty))
}

// ---- consultas ----

async fn log(s: &SqliteStore, count: u32, full: bool) -> Res<u8> {
    let list = all_messages(s, count as usize).await?;
    if list.is_empty() {
        say!("{}", messages::NO_NOTES);
    }
    for m in list {
        let state = match s.message_state(m.id).await.map_err(store_err)? {
            MessageState::Structured => messages::STATE_DONE.to_owned(),
            MessageState::Waiting => messages::STATE_WAITING.to_owned(),
            MessageState::Unstructured(why) => messages::state_failed(why),
            MessageState::AwaitingAnswer => {
                let asked = s.questions_of_message(m.id).await.map_err(store_err)?;
                match asked.iter().find(|a| a.resolution.is_none()) {
                    Some(a) => messages::state_awaiting(&a.question.text, &qcode(a.question.id)),
                    None => messages::STATE_AWAITING_PLAIN.to_owned(),
                }
            }
        };
        let when = m.sent_at.with_timezone(&Local).format("%d/%m/%Y %H:%M");
        let code = if full {
            m.id.0.hyphenated().to_string()
        } else {
            mcode(m.id)
        };
        let text = match start(&m.text).as_str() {
            "" => messages::NO_TEXT_IMAGE.to_owned(),
            t => format!("«{t}»"),
        };
        say!("{code}  {when}  {text}  {state}");
    }
    Ok(0)
}

async fn show(s: &SqliteStore, project: &str) -> Res<u8> {
    let name = project.trim();
    let inbox =
        name.eq_ignore_ascii_case(INBOX_NAME) || name.eq_ignore_ascii_case(messages::INBOX_LABEL);
    let shown = if inbox { messages::INBOX_LABEL } else { name };
    let lookup = if inbox { INBOX_NAME } else { name };
    let entity = s
        .entity_by_name(EntityKind::Project, lookup)
        .await
        .map_err(store_err)?;
    let Some(entity) = entity else {
        if inbox {
            say!("{}", messages::project_empty(shown));
            return Ok(0);
        }
        return Err(messages::unknown_project(name));
    };
    let v = load_project(s, entity.id).await.map_err(store_err)?;
    say!("{shown}");
    let groups = [
        &v.decisions,
        &v.open_tasks,
        &v.open_questions,
        &v.facts,
        &v.ideas,
    ];
    if groups.iter().all(|g| g.is_empty()) {
        say!("{}", messages::project_empty(shown));
    }
    let mut names = Names::default();
    for (title, claims) in messages::SECTIONS.iter().zip(groups) {
        if claims.is_empty() {
            continue;
        }
        say!("\n{title}");
        for c in claims {
            say!("  {}", shown_line(s, &mut names, c, &v.stale).await?);
        }
    }
    let repos = s.repos_of_project(entity.id).await.map_err(store_err)?;
    if repos.is_empty() {
        return Ok(0);
    }
    say!("\n{}", messages::HOST_SECTION);
    let mut unread = false;
    for repo in &repos {
        if s.last_read(repo).await.map_err(store_err)?.is_none() {
            say!("  {}", messages::never_read(repo, shown));
            unread = true;
        }
    }
    if v.host_items.is_empty() && !unread {
        say!("  {}", messages::NO_OPEN_HOST);
    }
    for h in &v.host_items {
        let i = &h.item;
        say!("  {} · {} · {}", i.at, messages::host_kind(i.kind), i.title);
        for c in &h.citing {
            say!("    {}", shown_line(s, &mut names, c, &v.stale).await?);
        }
    }
    Ok(0)
}

/// A linha de um item na visão do projeto, com as marcas de "possivelmente vencido" e o código da nota.
async fn shown_line(
    s: &SqliteStore,
    names: &mut Names,
    c: &Claim,
    stale: &[(ClaimId, HostItem)],
) -> Res<String> {
    let mut out = names.line(s, c).await?;
    let mine: Vec<&HostItem> = stale
        .iter()
        .filter(|(id, _)| *id == c.id)
        .map(|(_, i)| i)
        .collect();
    if !mine.is_empty() {
        out += &format!(" [{}]", messages::stale_tags(&mine));
    }
    Ok(format!("{out}  {}", messages::item_note(&mcode(c.message))))
}

const SEARCH_LIMIT: usize = 50;

async fn search(s: &SqliteStore, text: &str, all: bool) -> Res<u8> {
    let hits = usecases::search(s, text, all, SEARCH_LIMIT + 1)
        .await
        .map_err(store_err)?;
    if hits.is_empty() {
        say!("{}", messages::no_hits(text));
    }
    let mut names = Names::default();
    for h in hits.iter().take(SEARCH_LIMIT) {
        let mark = if h.standing == Standing::Current {
            String::new()
        } else {
            format!(" [{}]", messages::standing(h.standing))
        };
        say!(
            "  {}{mark}  {}",
            names.line(s, &h.claim).await?,
            messages::item_note(&mcode(h.claim.message))
        );
    }
    if hits.len() > SEARCH_LIMIT {
        say!("{}", messages::cut_at(SEARCH_LIMIT));
    }
    Ok(0)
}

async fn purge(s: &SqliteStore, given: &str, yes: bool) -> Res<u8> {
    let id = find_message(s, given).await?;
    let items = s.claims_of_message(id).await.map_err(store_err)?.len();
    let begin = start(&s.message(id).await.map_err(store_err)?.text);
    if !yes {
        say!("{}", messages::purge_preview(&begin, items));
        return Ok(3);
    }
    // Os arquivos órfãos que a Store devolve já foram apagados por ela: aqui é só informação.
    usecases::purge(s, &SystemClock, id)
        .await
        .map_err(store_err)?;
    say!("{}", messages::purged(&begin, items));
    Ok(0)
}

// ---- provedores e configuração ----

async fn providers(s: &SqliteStore) -> Res<u8> {
    let found = detect();
    for kind in [
        ProviderKind::Claude,
        ProviderKind::OpenCode,
        ProviderKind::Cursor,
    ] {
        if kind.unsupported_reason().is_some() {
            say!("{}", messages::provider_unsupported(kind.program()));
        } else if let Some(d) = found.iter().find(|d| d.kind == kind) {
            say!(
                "{}",
                messages::provider_found(kind.name(), &d.version, &d.path.display().to_string())
            );
        } else {
            say!("{}", messages::provider_missing(kind.program()));
        }
    }
    match s.setting("provider").await.map_err(store_err)? {
        Some(p) => say!(
            "{}",
            messages::configured(&p, &model::configured_model(s).await?)
        ),
        None => say!("{}", messages::NOT_CONFIGURED),
    }
    Ok(0)
}

async fn config(s: &SqliteStore, what: Option<ConfigKey>) -> Res<u8> {
    let Some(what) = what else {
        let provider = s.setting("provider").await.map_err(store_err)?;
        let prompt = s.setting("default_prompt").await.map_err(store_err)?;
        say!("{}", messages::config_provider(provider.as_deref()));
        say!(
            "{}",
            messages::config_model(&model::configured_model(s).await?)
        );
        // Texto vazio guardado = as orientações do ibid (é assim que `--reset` as restaura).
        say!(
            "{}",
            messages::config_prompt(prompt.is_some_and(|p| !p.trim().is_empty()))
        );
        return Ok(0);
    };
    let (key, value, said) = match what {
        ConfigKey::Provider { value } => {
            let kind =
                model::kind_named(&value).ok_or_else(|| messages::unknown_provider(&value))?;
            if kind.unsupported_reason().is_some() {
                return Err(messages::refused_provider(kind.program()));
            }
            (
                "provider",
                kind.name().to_owned(),
                messages::provider_saved(kind.name()),
            )
        }
        ConfigKey::Model { value } => {
            let name = s.setting("provider").await.map_err(store_err)?;
            let kind = name
                .as_deref()
                .and_then(model::kind_named)
                .unwrap_or(ProviderKind::Claude);
            let valid = models(kind).unwrap_or_default();
            if !valid.contains(&value) {
                return Err(messages::unknown_model(&value, kind.name(), &valid));
            }
            let said = messages::model_saved(&value);
            ("model", value, said)
        }
        ConfigKey::Prompt { reset: true, .. } => (
            "default_prompt",
            String::new(),
            messages::PROMPT_RESET.to_owned(),
        ),
        ConfigKey::Prompt { value: None, .. } => return Err(messages::PROMPT_NEEDS_VALUE.into()),
        ConfigKey::Prompt { value: Some(v), .. } if v.trim().is_empty() => {
            return Err(messages::PROMPT_EMPTY.into());
        }
        ConfigKey::Prompt { value: Some(v), .. } => {
            ("default_prompt", v, messages::PROMPT_SAVED.to_owned())
        }
    };
    s.set_setting(key, &value, SystemClock.now())
        .await
        .map_err(store_err)?;
    say!("{said}");
    Ok(0)
}

// ---- GitHub (só leitura, pelo gh) ----

fn find_gh() -> Option<GhHost> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    GhHost::find_in(&std::env::split_paths(&path).collect::<Vec<_>>())
}

fn need_gh(gh: Option<GhHost>) -> Res<GhHost> {
    gh.ok_or_else(|| messages::NO_GH.to_owned())
}

/// `dono/repo` da linha de comando; inválido é erro de uso (frase no stderr, código 2).
fn repo_arg(given: &str) -> Option<RepoRef> {
    let repo = given.trim().parse().ok();
    if repo.is_none() {
        eprintln!("{}", messages::bad_repo(given));
    }
    repo
}

/// Um projeto que pode ter repositórios ligados (as Notas sem projeto não podem): id e nome.
async fn repo_project(s: &SqliteStore, given: &str) -> Res<(EntityId, String)> {
    let name = given.trim();
    if name.eq_ignore_ascii_case(INBOX_NAME) || name.eq_ignore_ascii_case(messages::INBOX_LABEL) {
        return Err(messages::INBOX_NO_REPOS.into());
    }
    let e = s
        .entity_by_name(EntityKind::Project, name)
        .await
        .map_err(store_err)?
        .ok_or_else(|| messages::unknown_project(name))?;
    Ok((e.id, e.name))
}

fn repo_err(e: RepoError) -> String {
    match e {
        RepoError::Store(e) => store_err(e),
        // O projeto sumiu entre a busca pelo nome e a gravação.
        RepoError::NotAProject | RepoError::NameTaken => store_err(StoreError::NotFound),
    }
}

async fn github(s: &SqliteStore, action: Option<GithubAction>) -> Res<u8> {
    let gh = find_gh();
    let Some(action) = action else {
        return github_status(s, gh.as_ref()).await;
    };
    match action {
        GithubAction::Repos => {
            let list = need_gh(gh)?
                .repos()
                .await
                .map_err(|e| messages::repos_failed(&e))?;
            let linked = s.linked_repos().await.map_err(store_err)?;
            if list.is_empty() {
                say!("{}", messages::NO_REPOS);
            }
            for r in list {
                if linked.contains(&r) {
                    say!("  {r} {}", messages::LINKED_MARK);
                } else {
                    say!("  {r}");
                }
            }
            Ok(0)
        }
        GithubAction::Import { repo } => {
            let Some(repo) = repo_arg(&repo) else {
                return Ok(2);
            };
            let taken = || messages::import_taken(repo.name(), &repo);
            if s.entity_by_name(EntityKind::Project, repo.name())
                .await
                .map_err(store_err)?
                .is_some()
            {
                return Err(taken());
            }
            let gh = need_gh(gh)?;
            // Lê antes de criar: um nome errado não deixa projeto para trás.
            if let Err(e) = gh.open_items(&repo).await {
                eprintln!(
                    "{}",
                    messages::read_failed(&repo, &e, messages::Asked::Import)
                );
                return Ok(1);
            }
            let id = usecases::import_repo(s, &SystemClock, &repo)
                .await
                .map_err(|e| match e {
                    RepoError::NameTaken => taken(),
                    e => repo_err(e),
                })?;
            say!("{}", messages::imported(repo.name(), &repo));
            // Segunda leitura: read_host grava o cache e a data, e acha o que fechou.
            let asked = messages::Asked::Link {
                project: repo.name(),
                typed: &repo,
            };
            read_and_report(s, &gh, Some(id), asked).await
        }
        GithubAction::Link { project, repo } => {
            let Some(repo) = repo_arg(&repo) else {
                return Ok(2);
            };
            let (id, name) = repo_project(s, &project).await?;
            let had = s.repos_of_project(id).await.map_err(store_err)?;
            if had.contains(&repo) {
                say!("{}", messages::already_linked(&repo, &name));
            } else {
                usecases::link_repo(s, &SystemClock, id, &repo)
                    .await
                    .map_err(repo_err)?;
                say!("{}", messages::linked(&repo, &name));
            }
            let asked = messages::Asked::Link {
                project: &name,
                typed: &repo,
            };
            read_and_report(s, &need_gh(gh)?, Some(id), asked).await
        }
        GithubAction::Unlink { project, repo } => {
            let Some(repo) = repo_arg(&repo) else {
                return Ok(2);
            };
            let (id, name) = repo_project(s, &project).await?;
            if !s
                .repos_of_project(id)
                .await
                .map_err(store_err)?
                .contains(&repo)
            {
                return Err(messages::not_linked(&repo, &name));
            }
            usecases::unlink_repo(s, &SystemClock, id, &repo)
                .await
                .map_err(repo_err)?;
            say!("{}", messages::unlinked(&repo, &name));
            Ok(0)
        }
        GithubAction::Read { project } => {
            // O nome vem antes: read_host com um id que não é projeto devolve um relatório vazio.
            let project = match project {
                Some(p) => Some(repo_project(s, &p).await?),
                None => None,
            };
            let gh = need_gh(gh)?;
            let repos = match &project {
                Some((id, _)) => s.repos_of_project(*id).await,
                None => s.linked_repos().await,
            }
            .map_err(store_err)?;
            if repos.is_empty() {
                match &project {
                    Some((_, name)) => say!("{}", messages::project_without_repos(name)),
                    None => say!("{}", messages::NO_LINKED),
                }
                return Ok(0);
            }
            let asked = messages::Asked::Read(project.as_ref().map(|(_, n)| n.as_str()));
            read_and_report(s, &gh, project.as_ref().map(|(id, _)| *id), asked).await
        }
    }
}

/// `ibid github`: o gh, o login e os repositórios ligados. Sai com 0 mesmo sem gh: é só um retrato.
async fn github_status(s: &SqliteStore, gh: Option<&GhHost>) -> Res<u8> {
    match gh.map(GhHost::logged_in) {
        None => say!("{}", messages::NO_GH),
        Some(Ok(true)) => say!("{}", messages::GH_READY),
        Some(Ok(false)) => say!("{}", messages::GH_UNCONFIRMED),
        // Unavailable aqui: o programa não pôde ser rodado (o login dá Ok(false)).
        Some(Err(HostError::Unavailable | HostError::Failed(_))) => {
            say!("{}", messages::GH_CANNOT_RUN)
        }
        Some(Err(e)) => say!("{}", messages::gh_status_failed(&e)),
    }
    // `entities` já deixa de fora os projetos fundidos: uma linha por (projeto, repositório).
    let mut projects = s.entities(EntityKind::Project).await.map_err(store_err)?;
    projects.sort_by_cached_key(|p| sort_key(&p.name));
    let mut lines = Vec::new();
    for p in &projects {
        for repo in s.repos_of_project(p.id).await.map_err(store_err)? {
            let last = s.last_read(&repo).await.map_err(store_err)?;
            let when = last.map(|t| t.with_timezone(&Local).format("%d/%m/%Y %H:%M").to_string());
            lines.push(messages::linked_line(&repo, &p.name, when.as_deref()));
        }
    }
    if lines.is_empty() {
        say!("{}", messages::NO_LINKED);
        return Ok(0);
    }
    say!("\n{}", messages::LINKED_HEAD);
    for l in lines {
        say!("{l}");
    }
    Ok(0)
}

/// Chave de ordem de nomes: sem caixa e sem os acentos comuns do português.
// shortcut: só acentos pré-compostos; trocar por normalização Unicode se vier nome decomposto.
fn sort_key(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Lê e conta o que leu; um repositório que falhou vai para o stderr e o código sai 1.
async fn read_and_report(
    s: &SqliteStore,
    gh: &GhHost,
    project: Option<EntityId>,
    asked: messages::Asked<'_>,
) -> Res<u8> {
    let report = usecases::read_host(s, gh, &SystemClock, project)
        .await
        .map_err(store_err)?;
    for (repo, _) in &report.read {
        // O relatório só tem o total; issues e PRs separados vêm do cache que acabou de ser gravado.
        let open: Vec<HostItem> = s
            .host_items(repo)
            .await
            .map_err(store_err)?
            .into_iter()
            .filter(|i| i.state == HostState::Open)
            .collect();
        let prs = open
            .iter()
            .filter(|i| i.kind == HostItemKind::PullRequest)
            .count();
        say!("{}", messages::read_counts(repo, open.len() - prs, prs));
    }
    if !report.closed.is_empty() {
        say!("{}", messages::closed_since(&report.closed));
    }
    for (repo, e) in &report.failed {
        eprintln!("{}", messages::read_failed(repo, e, asked));
    }
    Ok(u8::from(!report.failed.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_ignoring_accents_and_case() {
        let mut names = vec!["Zeta", "ação", "Água viva", "abacate", "Banco"];
        names.sort_by_cached_key(|n| sort_key(n));
        assert_eq!(names, ["abacate", "ação", "Água viva", "Banco", "Zeta"]);
    }

    #[test]
    fn pick_takes_full_ids_and_suffixes_and_refuses_ambiguity() {
        let a = "01a28ba19765744a8c1d2e3f4a5b6c7d".to_owned();
        let b = "01a28ba19769744a8c1d2e3f9a9a9a9a".to_owned();
        let items = [(a.clone(), 1), (b.clone(), 2)];
        assert_eq!(pick(&items, "4a5b6c7d", "nota"), Ok(1));
        assert_eq!(pick(&items, "4A5B6C7D", "nota"), Ok(1));
        assert_eq!(
            pick(&items, "01a28ba1-9769-744a-8c1d-2e3f9a9a9a9a", "nota"),
            Ok(2)
        );
        assert_eq!(pick(&items, &b, "nota"), Ok(2));
        assert!(
            pick(&items, "4a5b6c", "nota")
                .unwrap_err()
                .contains("8 caracteres")
        );
        assert!(
            pick(&items, "deadbeef", "nota")
                .unwrap_err()
                .contains("Não encontrei")
        );
        assert!(
            pick(&items, "zzzzzzzz", "nota")
                .unwrap_err()
                .contains("Não encontrei")
        );
        let same = [(a.clone(), 1), (format!("ff{}", &a[2..]), 2)];
        assert!(
            pick(&same, "4a5b6c7d", "nota")
                .unwrap_err()
                .contains("Mais de uma nota")
        );
        assert_eq!(code_of(&a), "4a5b6c7d");
    }
}
