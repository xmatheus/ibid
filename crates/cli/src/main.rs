//! `ibid`: the command line that wires the SQLite database, the model and the core use cases.

mod messages;
mod model;

use chrono::{DateTime, Local, NaiveDate, Utc};
use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};
use ibid_core::card::{Card, CardLine};
use ibid_core::host::{HostItem, HostItemKind, HostState, RepoRef};
use ibid_core::ids::{ClaimId, EntityId, MessageId, QuestionId};
use ibid_core::image::{ImageError, MAX_IMAGE, image_mime};
use ibid_core::model::{Claim, EntityKind, INBOX_NAME, Message, MessageState};
use ibid_core::ports::Cancel;
use ibid_core::ports::{Clock, CodeHost, HostError, Repos, Store, StoreError};
use ibid_core::project_view::load_project;
use ibid_core::state::Standing;
use ibid_core::usecases::{
    self, GuidanceError, ImportError, RepoError, StructureOutcome, card_of, timeline,
};
use ibid_github::GhHost;
use ibid_providers::{
    ChoiceError, ProviderKind, default_model, detect, list_models, model_choice, provider_choice,
};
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
    /// Mostra uma nota inteira: o texto, onde estão as imagens e os itens que vieram dela
    Read {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
    },
    /// Tenta organizar de novo uma nota que ficou esperando
    Retry {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
    },
    /// Exclui uma nota e o que veio dela (volta com `ibid restore`)
    #[command(alias = "undo")]
    Delete {
        /// Código da nota (8 caracteres)
        #[arg(value_name = "CÓDIGO")]
        message: String,
    },
    /// Restaura uma nota excluída
    #[command(alias = "redo")]
    Restore {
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
        /// Inclui itens substituídos, concluídos e excluídos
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
    /// Muda o nome de um projeto (as notas antigas continuam nele)
    Rename {
        /// Nome atual do projeto
        #[arg(value_name = "NOME")]
        old: String,
        /// Novo nome
        #[arg(value_name = "NOVO")]
        new: String,
    },
}

#[derive(Subcommand)]
enum ConfigKey {
    /// Escolhe o provedor de modelo (claude, opencode, cursor ou antigravity)
    Provider {
        /// Nome do provedor
        #[arg(value_name = "PROVEDOR")]
        value: String,
    },
    /// Escolhe o modelo do provedor (haiku, sonnet ou opus)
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

// ---- output ----

/// All output goes through here. Closed pipe: the program exits quietly (unless
/// `tolerate_closed`, for callers that already saved what matters and still have work to do);
/// any other write error becomes one sentence on stderr and exit code 1.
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

// ---- command line in Portuguese ----

const HELP_ROOT: &str = "{about}\n\nUso: {usage}\n\nComandos:\n{subcommands}\n\nOpções:\n{options}";
const HELP_LEAF: &str =
    "{about}\n\nUso: {usage}\n\nArgumentos:\n{positionals}\n\nOpções:\n{options}";
const HELP_PLAIN: &str = "{about}\n\nUso: {usage}\n\nOpções:\n{options}";

/// `ibid note [OPÇÕES] [TEXTO]`: clap only knows how to write "[OPTIONS]" and "<COMMAND>", so the
/// usage line is built here.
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

// ---- database ----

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
        Command::Project {
            action: ProjectAction::Rename { old, new },
        } => {
            let old = old.trim();
            let found = s
                .entity_by_name(EntityKind::Project, old)
                .await
                .map_err(store_err)?
                .ok_or_else(|| messages::unknown_project(old))?;
            if found.is_inbox() {
                return Err(messages::INBOX_NOT_RENAMED.into());
            }
            let new = new.trim();
            usecases::rename_project(s, &SystemClock, found.id, new)
                .await
                .map_err(|e| match e {
                    usecases::NameError::Empty => messages::RENAME_EMPTY.into(),
                    e => messages::name(&e, new),
                })?;
            say!("{}", messages::project_renamed(&found.name, new));
            Ok(0)
        }
        Command::Note { text, images } => note(s, text.as_deref(), &images).await,
        Command::Log { count, full } => log(s, count, full).await,
        Command::Read { message } => read(s, &message).await,
        Command::Retry { message } => retry(s, &message).await,
        Command::Delete { message } => {
            let id = find_message(s, &message).await?;
            let shown = shown_items(s, id).await?;
            usecases::undo_message(s, &SystemClock, id)
                .await
                .map_err(|e| messages::undo(&e, false))?;
            say!(
                "{}",
                if shown > 0 {
                    messages::UNDONE
                } else {
                    messages::UNDONE_NONE_SHOWN
                }
            );
            Ok(0)
        }
        Command::Restore { message } => {
            let id = find_message(s, &message).await?;
            usecases::redo_message(s, &SystemClock, id)
                .await
                .map_err(|e| messages::undo(&e, true))?;
            say!(
                "{}",
                if shown_items(s, id).await? > 0 {
                    messages::REDONE
                } else {
                    messages::REDONE_NONE_SHOWN
                }
            );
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

// ---- codes: the last 8 hexadecimal characters of the UUID (the leading ones are the time) ----

fn code_of(simple: &str) -> String {
    simple[simple.len().saturating_sub(8)..].to_owned()
}

fn mcode(id: MessageId) -> String {
    code_of(&id.0.simple().to_string())
}

fn qcode(id: QuestionId) -> String {
    code_of(&id.0.simple().to_string())
}

/// Accepts the whole id (with or without hyphens) or a suffix of at least 8 hexadecimal characters.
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

/// The start of the text, on a single line.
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

// ---- notes ----

/// Checks the file and its size before reading it all, and the type by its bytes (like the
/// window); the reason is returned in Portuguese.
fn read_image(path: &Path) -> Result<(String, Vec<u8>), &'static str> {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        NotFound => messages::IMG_MISSING,
        PermissionDenied => messages::IMG_DENIED,
        _ => messages::IMG_UNREADABLE,
    })?;
    if meta.is_dir() {
        return Err(messages::IMG_DIR);
    }
    if meta.len() > MAX_IMAGE as u64 {
        return Err(messages::IMG_BIG);
    }
    let bytes = std::fs::read(path).map_err(|e| match e.kind() {
        PermissionDenied => messages::IMG_DENIED,
        _ => messages::IMG_UNREADABLE,
    })?;
    let name = path.file_name().and_then(|n| n.to_str());
    let mime = image_mime(name, &bytes).map_err(|e| match e {
        ImageError::TooBig => messages::IMG_BIG,
        ImageError::NotAnImage | ImageError::Unsupported => messages::IMG_TYPE,
        ImageError::Empty => messages::IMG_EMPTY,
    })?;
    Ok((mime.to_owned(), bytes))
}

/// What the structuring prints, held until the note is really structured: if whoever reads the
/// output closed the pipe, the note must not be left waiting because of that.
#[derive(Default)]
struct Organized {
    /// Other notes that were waiting and were handled before.
    others: Vec<String>,
    /// What happened to the requested note.
    target: Vec<String>,
    /// The requested note was structured, but with no items.
    zero_items: bool,
    /// Reason (in pt-BR), if the requested note itself failed.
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
    // saved. A closed pipe here does not stop the structuring; the rest is only written
    // afterwards.
    // saved. A closed pipe here does not stop the structuring; the rest is only written afterwards.
    write_out(&format!("{}\n", messages::note_saved(&code)), true);
    let done = organize_with(s, &code, model::load(s).await, id).await?;
    // The model does not read images: an image alone has nothing to structure, and with text the
    // image was not read.
    let image_only = text.unwrap_or("").trim().is_empty() && !images.is_empty();
    if image_only {
        done.print(false);
        emit(messages::image_only(images.len()));
        return Ok(0);
    }
    if done.zero_items {
        done.print(false);
        emit(&messages::zero_items(&code));
    } else {
        done.print(true);
        if let Some(reason) = &done.failed {
            emit(&messages::organize_failed(reason, &code));
        }
    }
    if !images.is_empty() {
        emit(messages::image_not_read(images.len()));
    }
    Ok(0)
}

async fn retry(s: &SqliteStore, given: &str) -> Res<u8> {
    let id = find_message(s, given).await?;
    let code = mcode(id);
    let state = s.message_state(id).await.map_err(store_err)?;
    match state {
        MessageState::AwaitingAnswer => return Err(messages::AWAITS_ANSWER.into()),
        // Structured with zero items can still be tried again.
        MessageState::Structured if !usecases::retryable(s, id).await.map_err(store_err)? => {
            return Err(messages::ALREADY_ORGANIZED.into());
        }
        MessageState::Structured | MessageState::Waiting | MessageState::Unstructured(_) => {}
    }
    // Without a model nothing changes: the state and the reason of the earlier failure stay as
    // they were.
    let m = model::load(s)
        .await
        .map_err(|reason| messages::not_organized(&reason, &code))?;
    if state != MessageState::Waiting {
        usecases::retry(s, &SystemClock, id)
            .await
            .map_err(|e| match e {
                // Another run structured it between reading the state and now.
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
    let message = usecases::answer(s, &SystemClock, q, text)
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

/// Structures the waiting notes, from the oldest up to `target`.
async fn organize(s: &SqliteStore, model: &Model, target: MessageId) -> Res<Organized> {
    let mut names = Names::default();
    let mut done = Organized::default();
    loop {
        match usecases::structure_next(s, model, &SystemClock)
            .await
            .map_err(store_err)?
        {
            StructureOutcome::Nothing => {
                // Another run may have structured the requested note: show what was saved.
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
            // The command-line model has no cancel flag: this does not happen.
            StructureOutcome::Cancelled { .. } => return Ok(done),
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

/// Project names, each looked up once.
#[derive(Default)]
struct Names(HashMap<EntityId, Option<String>>);

impl Names {
    async fn projects(&mut self, s: &SqliteStore, c: &Claim) -> Res<String> {
        let mut out: Vec<String> = Vec::new();
        for id in &c.entities {
            if !self.0.contains_key(id) {
                let e = s.entity(*id).await.map_err(store_err)?;
                let name = e
                    .filter(|e| e.kind == EntityKind::Project)
                    .map(|e| project_label(&e.name));
                self.0.insert(*id, name);
            }
            if let Some(Some(n)) = self.0.get(id) {
                out.push(n.clone());
            }
        }
        Ok(out.join(", "))
    }

    /// `decision · notes · text (deadline …)`.
    async fn line(&mut self, s: &SqliteStore, c: &Claim) -> Res<String> {
        Ok(render(c, &self.projects(s, c).await?))
    }
}

/// `decision · notes · text (deadline …)`, with the projects already as text.
fn render(c: &Claim, projects: &str) -> String {
    let mut out = format!("{} · {projects} · {}", messages::kind(c.kind), c.text);
    if let Some(d) = c.due {
        out += &format!(" ({} {d})", messages::DUE);
    }
    out
}

/// `decision · notes · text (deadline …)` from a line already built by the core.
fn render_line(l: &CardLine) -> String {
    let projects: Vec<String> = l.projects.iter().map(|n| project_label(n)).collect();
    render(&l.claim, &projects.join(", "))
}

/// How many items of the note are in effect: what `show` lists of it.
async fn shown_items(s: &SqliteStore, id: MessageId) -> Res<usize> {
    let card = card_of(s, id)
        .await
        .map_err(store_err)?
        .ok_or_else(|| store_err(StoreError::NotFound))?;
    Ok(card
        .lines
        .iter()
        .filter(|l| l.standing == Standing::Current)
        .count())
}

/// A merged project's old name gives way to its survivor's (`project_ids` already lead there), as
/// the window shows it.
async fn survivor_names(s: &SqliteStore, lines: &mut [CardLine]) -> Res<()> {
    let mut names: HashMap<EntityId, String> = HashMap::new();
    for l in lines.iter_mut() {
        for (name, id) in l.projects.iter_mut().zip(&l.project_ids) {
            if !names.contains_key(id)
                && let Some(e) = s.entity(*id).await.map_err(store_err)?
            {
                names.insert(*id, e.name);
            }
            if let Some(n) = names.get(id) {
                name.clone_from(n);
            }
        }
    }
    Ok(())
}

/// The project name as the person reads it.
fn project_label(name: &str) -> String {
    if name.eq_ignore_ascii_case(INBOX_NAME) {
        messages::INBOX_LABEL.to_owned()
    } else {
        name.to_owned()
    }
}

/// The lines that tell what came out of a note, and whether it ended up with no item or question.
async fn stored_lines(
    s: &SqliteStore,
    names: &mut Names,
    message: MessageId,
    head: String,
) -> Res<(Vec<String>, bool)> {
    let mut out = vec![head];
    let card = card_of(s, message)
        .await
        .map_err(store_err)?
        .ok_or_else(|| store_err(StoreError::NotFound))?;
    // The card knows the state of each item across the whole database; the output counts only
    // what this note did:
    // an item replaced or completed by another note still shows as it was (and one already
    // replaced by this one disappears).
    let live: Vec<_> = card
        .lines
        .iter()
        .filter(|l| {
            let by = l.replaced_by.as_ref().or(l.concluded_by.as_ref());
            by.is_none_or(|c| c.message != message)
        })
        .collect();
    let empty = live.is_empty() && card.question.is_none();
    if live.is_empty() {
        out.push(format!("  {}", messages::NOTHING_FOUND));
    }
    for l in live {
        for old in &l.replaces {
            out.push(format!("  - {}", names.line(s, old).await?));
        }
        let pending = if matches!(l.standing, Standing::Pending(_)) {
            format!(" ({})", messages::PENDING)
        } else {
            String::new()
        };
        out.push(format!(
            "  {}{}{pending}",
            if l.replaces.is_empty() { "" } else { "+ " },
            render_line(l)
        ));
    }
    if let Some(q) = &card.question {
        out.push(messages::open_question(&q.text));
        for o in &q.options {
            out.push(format!("  · {o}"));
        }
        out.push(messages::answer_hint(&qcode(q.id)));
    }
    Ok((out, empty))
}

// ---- queries ----

async fn log(s: &SqliteStore, count: u32, full: bool) -> Res<u8> {
    let list = timeline(s, None, count as usize).await.map_err(store_err)?;
    if list.is_empty() {
        say!("{}", messages::NO_NOTES);
    }
    for card in list {
        let state = state_of(&card);
        let m = card.message;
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

/// The note's state, as `log` and `read` say it.
fn state_of(card: &Card) -> String {
    match card.state {
        MessageState::Structured => messages::STATE_DONE.to_owned(),
        MessageState::Waiting => messages::STATE_WAITING.to_owned(),
        MessageState::Unstructured(why) => messages::state_failed(why),
        MessageState::AwaitingAnswer => match &card.question {
            Some(q) => messages::state_awaiting(&q.text, &qcode(q.id)),
            None => messages::STATE_AWAITING_PLAIN.to_owned(),
        },
    }
}

/// The whole note, for a person or a program (an AI) that uses the notes as reference: its text,
/// the file of each image (the `[imagem N]` of the text is the N-th), and its items with their
/// standing.
async fn read(s: &SqliteStore, given: &str) -> Res<u8> {
    let id = find_message(s, given).await?;
    let card = card_of(s, id)
        .await
        .map_err(store_err)?
        .ok_or_else(|| store_err(StoreError::NotFound))?;
    let m = &card.message;
    let when = m.sent_at.with_timezone(&Local).format("%d/%m/%Y %H:%M");
    say!("{}  {when}  {}", mcode(id), state_of(&card));
    say!("");
    say!(
        "{}",
        if m.text.is_empty() {
            messages::NO_TEXT_IMAGE
        } else {
            &m.text
        }
    );
    if !m.attachments.is_empty() {
        say!("");
        say!("{}", messages::READ_IMAGES);
        for (i, a) in m.attachments.iter().enumerate() {
            let file = s.attachment_file(&a.sha256).map_err(store_err)?;
            say!(
                "  {}  {}  ({})",
                messages::image_marker(i + 1),
                file.display(),
                a.mime
            );
        }
    }
    let (mut lines, gone) = if card.undone {
        (card.undone_lines.clone(), true)
    } else {
        (card.lines.clone(), false)
    };
    survivor_names(s, &mut lines).await?;
    say!("");
    if lines.is_empty() {
        say!("{}", messages::READ_NO_ITEMS);
    } else {
        say!("{}", messages::READ_ITEMS);
    }
    for l in &lines {
        let standing = if gone {
            Standing::Retracted
        } else {
            l.standing
        };
        let mark = if standing == Standing::Current {
            String::new()
        } else {
            format!(" [{}]", messages::standing(standing))
        };
        say!("  {}{mark}", render_line(l));
    }
    Ok(0)
}

async fn show(s: &SqliteStore, project: &str) -> Res<u8> {
    let name = project.trim();
    let inbox =
        name.eq_ignore_ascii_case(INBOX_NAME) || name.eq_ignore_ascii_case(messages::INBOX_LABEL);
    let lookup = if inbox { INBOX_NAME } else { name };
    let entity = s
        .entity_by_name(EntityKind::Project, lookup)
        .await
        .map_err(store_err)?;
    let Some(entity) = entity else {
        if inbox {
            say!("{}", messages::project_empty(messages::INBOX_LABEL));
            return Ok(0);
        }
        return Err(messages::unknown_project(name));
    };
    // The name as stored, of the survivor if `name` was merged.
    let shown = if inbox {
        messages::INBOX_LABEL
    } else {
        entity.name.as_str()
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
    // The lines as the core builds them: the project names come from there.
    let shown_claims: Vec<Claim> = groups
        .iter()
        .flat_map(|g| g.iter())
        .chain(v.host_items.iter().flat_map(|h| &h.citing))
        .cloned()
        .collect();
    let mut lines = usecases::item_lines(s, &shown_claims)
        .await
        .map_err(store_err)?;
    survivor_names(s, &mut lines).await?;
    let lines: HashMap<ClaimId, CardLine> = lines.into_iter().map(|l| (l.claim.id, l)).collect();
    for (title, claims) in messages::SECTIONS.iter().zip(groups) {
        if claims.is_empty() {
            continue;
        }
        say!("\n{title}");
        for c in claims {
            say!("  {}", shown_line(&lines[&c.id], &v.stale));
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
            say!("    {}", shown_line(&lines[&c.id], &v.stale));
        }
    }
    Ok(0)
}

/// The line of an item in the project view, with the "possibly overdue" marks and the note code.
fn shown_line(l: &CardLine, stale: &[(ClaimId, HostItem)]) -> String {
    let c = &l.claim;
    let mut out = render_line(l);
    let mine: Vec<&HostItem> = stale
        .iter()
        .filter(|(id, _)| *id == c.id)
        .map(|(_, i)| i)
        .collect();
    if !mine.is_empty() {
        out += &format!(" [{}]", messages::stale_tags(&mine));
    }
    format!("{out}  {}", messages::item_note(&mcode(c.message)))
}

const SEARCH_LIMIT: usize = 50;

async fn search(s: &SqliteStore, text: &str, all: bool) -> Res<u8> {
    let hits = usecases::search(s, text, all, SEARCH_LIMIT + 1)
        .await
        .map_err(store_err)?;
    if hits.is_empty() {
        say!("{}", messages::no_hits(text));
    }
    let shown: Vec<Claim> = hits
        .iter()
        .take(SEARCH_LIMIT)
        .map(|h| h.claim.clone())
        .collect();
    let mut lines = usecases::item_lines(s, &shown).await.map_err(store_err)?;
    survivor_names(s, &mut lines).await?;
    for l in lines {
        let mark = if l.standing == Standing::Current {
            String::new()
        } else {
            format!(" [{}]", messages::standing(l.standing))
        };
        say!(
            "  {}{mark}  {}",
            render_line(&l),
            messages::item_note(&mcode(l.claim.message))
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
    // The orphan files the Store returns were already deleted by it: here it is just information.
    usecases::purge(s, &SystemClock, id)
        .await
        .map_err(store_err)?;
    say!("{}", messages::purged(&begin, items));
    Ok(0)
}

// ---- providers and settings ----

async fn providers(s: &SqliteStore) -> Res<u8> {
    let found = detect();
    for kind in ProviderKind::ALL {
        if let Some(d) = found.iter().find(|d| d.kind == kind) {
            say!(
                "{}",
                messages::provider_found(kind.name(), &d.version, &d.path.display().to_string())
            );
        } else {
            say!("{}", messages::provider_missing(kind.program()));
        }
    }
    match usecases::provider(s).await.map_err(store_err)? {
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
        let provider = usecases::provider(s).await.map_err(store_err)?;
        let custom = usecases::guidance(s).await.map_err(store_err)?.is_some();
        say!("{}", messages::config_provider(provider.as_deref()));
        say!(
            "{}",
            messages::config_model(&model::configured_model(s).await?)
        );
        say!("{}", messages::config_prompt(custom));
        return Ok(0);
    };
    let clock = SystemClock;
    let said = match what {
        ConfigKey::Provider { value } => {
            let kind = provider_choice(&value).map_err(|e| choice_err(e, &value, None))?;
            usecases::switch_provider(s, &clock, kind.name(), default_model(kind))
                .await
                .map_err(store_err)?;
            messages::provider_saved(kind.name())
        }
        ConfigKey::Model { value } => {
            let name = usecases::provider(s).await.map_err(store_err)?;
            let kind = name
                .as_deref()
                .and_then(model::kind_named)
                .unwrap_or(ProviderKind::Claude);
            model_choice(kind, &value).map_err(|e| choice_err(e, &value, Some(kind)))?;
            // A program that answers with its models has the last word; one that is missing or
            // does not answer leaves the name as typed.
            let found = detect().into_iter().find(|d| d.kind == kind);
            let listed = found.and_then(|d| list_models(kind, &d.path, &Cancel::default()));
            if let Some(valid) = listed.filter(|v| !v.contains(&value)) {
                return Err(messages::unknown_model(&value, kind.name(), &valid));
            }
            usecases::save_model(s, &clock, &value)
                .await
                .map_err(store_err)?;
            messages::model_saved(&value)
        }
        ConfigKey::Prompt { reset: true, .. } => {
            usecases::reset_guidance(s, &clock)
                .await
                .map_err(store_err)?;
            messages::PROMPT_RESET.to_owned()
        }
        ConfigKey::Prompt { value: None, .. } => return Err(messages::PROMPT_NEEDS_VALUE.into()),
        ConfigKey::Prompt { value: Some(v), .. } => {
            match usecases::save_guidance(s, &clock, &v).await {
                Ok(()) => messages::PROMPT_SAVED.to_owned(),
                Err(GuidanceError::Empty) => return Err(messages::PROMPT_EMPTY.into()),
                Err(GuidanceError::Store(e)) => return Err(store_err(e)),
            }
        }
    };
    say!("{said}");
    Ok(0)
}

/// The sentence for a refused choice: `value` is the program or, with `of`, the model of that
/// program.
fn choice_err(e: ChoiceError, value: &str, of: Option<ProviderKind>) -> String {
    match e {
        ChoiceError::Unknown => messages::unknown_provider(value),
        ChoiceError::UnknownModel { valid } => {
            let program = of.map_or("", |k| k.name());
            messages::unknown_model(value, program, &valid)
        }
    }
}

// ---- GitHub (read-only, through gh) ----

fn find_gh() -> Option<GhHost> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    GhHost::find_in(&std::env::split_paths(&path).collect::<Vec<_>>())
}

fn need_gh(gh: Option<GhHost>) -> Res<GhHost> {
    gh.ok_or_else(|| messages::NO_GH.to_owned())
}

/// `owner/repo` from the command line; invalid is a usage error (sentence on stderr, code 2).
fn repo_arg(given: &str) -> Option<RepoRef> {
    let repo = given.trim().parse().ok();
    if repo.is_none() {
        eprintln!("{}", messages::bad_repo(given));
    }
    repo
}

/// A project that can have linked repositories (Notes without a project cannot): id and name.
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
        RepoError::Inbox => messages::INBOX_NO_REPOS.into(),
        RepoError::Excluded => messages::EXCLUDED_PROJECT.into(),
        // The project vanished between the lookup by name and the write.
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
            let gh = need_gh(gh)?;
            // The free name, one read (a wrong name leaves no project behind), create and
            // link, and the second read, which writes the cache and the date.
            let report = match usecases::import_and_read(s, &gh, &SystemClock, &repo).await {
                Ok((_, report)) => report,
                Err(ImportError::NameTaken) => {
                    return Err(messages::import_taken(repo.name(), &repo));
                }
                Err(ImportError::Read(e)) => {
                    eprintln!(
                        "{}",
                        messages::read_failed(&repo, &e, messages::Asked::Import)
                    );
                    return Ok(1);
                }
                Err(ImportError::Repo(e)) => return Err(repo_err(e)),
                // The project and its link are done; only the read failed in the database.
                Err(ImportError::CreatedNotRead(_, e)) => {
                    say!("{}", messages::imported(repo.name(), &repo));
                    return Err(store_err(e));
                }
                // Only `link_and_read` gives it.
                Err(ImportError::LinkedNotRead(e)) => return Err(store_err(e)),
            };
            say!("{}", messages::imported(repo.name(), &repo));
            let asked = messages::Asked::Link {
                project: repo.name(),
                typed: &repo,
            };
            report_read(s, &report, asked).await
        }
        GithubAction::Link { project, repo } => {
            let Some(repo) = repo_arg(&repo) else {
                return Ok(2);
            };
            let (id, name) = repo_project(s, &project).await?;
            let had = s
                .repos_of_project(id)
                .await
                .map_err(store_err)?
                .contains(&repo);
            let said = if had {
                messages::already_linked(&repo, &name)
            } else {
                messages::linked(&repo, &name)
            };
            // Linking does not need gh; only the read that comes after.
            let Some(gh) = gh else {
                usecases::link_repo(s, &SystemClock, id, &repo)
                    .await
                    .map_err(repo_err)?;
                say!("{said}");
                return Err(messages::NO_GH.to_owned());
            };
            let report = match usecases::link_and_read(s, &gh, &SystemClock, id, &repo).await {
                Ok(report) => report,
                Err(ImportError::Repo(e)) => return Err(repo_err(e)),
                // The link is done; only the read failed in the database.
                Err(ImportError::LinkedNotRead(e)) => {
                    say!("{said}");
                    return Err(store_err(e));
                }
                // Linking to an existing project neither reads first, nor checks the name, nor
                // creates.
                Err(
                    ImportError::NameTaken | ImportError::Read(_) | ImportError::CreatedNotRead(..),
                ) => {
                    return Err(store_err(StoreError::NotFound));
                }
            };
            say!("{said}");
            let asked = messages::Asked::Link {
                project: &name,
                typed: &repo,
            };
            report_read(s, &report, asked).await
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
            // The name comes first: read_host with an id that is not a project returns an empty
            // report.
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

/// `ibid github`: gh, the login and the linked repositories. Exits 0 even without gh: it is
/// only a snapshot.
async fn github_status(s: &SqliteStore, gh: Option<&GhHost>) -> Res<u8> {
    match gh.map(GhHost::logged_in) {
        None => say!("{}", messages::NO_GH),
        Some(Ok(true)) => say!("{}", messages::GH_READY),
        Some(Ok(false)) => say!("{}", messages::GH_UNCONFIRMED),
        Some(Err(HostError::CannotRun | HostError::Failed(_))) => {
            say!("{}", messages::GH_CANNOT_RUN)
        }
        Some(Err(e)) => say!("{}", messages::gh_status_failed(&e)),
    }
    // `entities` already leaves out merged projects: one line per (project, repository).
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

/// Name sort key: case-insensitive and accent-insensitive.
fn sort_key(name: &str) -> String {
    ibid_core::fold::fold(name)
}

/// Reads and counts what was read; a repository that failed goes to stderr and the exit code is 1.
async fn read_and_report(
    s: &SqliteStore,
    gh: &GhHost,
    project: Option<EntityId>,
    asked: messages::Asked<'_>,
) -> Res<u8> {
    let report = usecases::read_host(s, gh, &SystemClock, project)
        .await
        .map_err(store_err)?;
    report_read(s, &report, asked).await
}

/// Counts what a read read; a repository that failed goes to stderr and the exit code is 1.
async fn report_read(
    s: &SqliteStore,
    report: &usecases::ReadReport,
    asked: messages::Asked<'_>,
) -> Res<u8> {
    for (repo, _) in &report.read {
        // The report has only the total; issues and PRs separately come from the cache just
        // written.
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
