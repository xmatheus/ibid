//! `ibid`: a linha de comando que liga o banco SQLite, o modelo e os casos de uso do núcleo.

mod messages;
mod model;

use chrono::{DateTime, Local, NaiveDate, Utc};
use clap::{Parser, Subcommand};
use ibid_core::ids::{MessageId, QuestionId};
use ibid_core::model::{Claim, INBOX_NAME, Message, MessageState, RelationKind};
use ibid_core::ports::{Clock, Store, StoreError};
use ibid_core::project_view::load_project;
use ibid_core::state::Standing;
use ibid_core::usecases::{self, StructureOutcome};
use ibid_providers::{ProviderKind, detect, models};
use ibid_store_sqlite::SqliteStore;
use model::Model;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "ibid", about = "Notas que se organizam sozinhas")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Cria e lista projetos
    Project {
        #[command(subcommand)]
        action: ProjectAction,
    },
    /// Guarda uma nota e a organiza
    Note {
        text: String,
        #[arg(long = "image")]
        images: Vec<PathBuf>,
    },
    /// Tenta organizar de novo uma nota que ficou esperando
    Retry { message: String },
    /// Desfaz o que uma nota produziu
    Undo { message: String },
    /// Refaz o que uma nota produziu
    Redo { message: String },
    /// Responde a pergunta do modelo
    Answer { question: String, text: String },
    /// Descarta a pergunta do modelo
    Dismiss { question: String },
    /// Mostra os itens vigentes de um projeto
    Show { project: String },
    /// Procura itens por texto
    Search {
        text: String,
        /// Inclui itens substituídos, concluídos e desfeitos
        #[arg(long)]
        all: bool,
    },
    /// Apaga uma nota para sempre
    Purge {
        message: String,
        #[arg(long)]
        yes: bool,
    },
    /// Mostra os provedores de modelo
    Providers,
    /// Configura provedor, modelo ou prompt
    Config {
        #[command(subcommand)]
        what: ConfigKey,
    },
}

#[derive(Subcommand)]
enum ProjectAction {
    /// Cria um projeto
    Add { name: String },
}

#[derive(Subcommand)]
enum ConfigKey {
    Provider { value: String },
    Model { value: String },
    Prompt { value: String },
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

fn store_err(e: StoreError) -> String {
    messages::store(&e)
}

fn db_path() -> Res<PathBuf> {
    if let Some(p) = std::env::var_os("IBID_DB") {
        return Ok(p.into());
    }
    let dir = dirs::data_dir().ok_or_else(messages::db_path)?.join("ibid");
    std::fs::create_dir_all(&dir).map_err(|_| messages::db_path())?;
    Ok(dir.join("ibid.db"))
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = db_path().and_then(|p| {
        let store =
            SqliteStore::open(&p).map_err(|e| messages::db_open(&p.display().to_string(), &e))?;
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
            usecases::create_project(s, &SystemClock, &name)
                .await
                .map_err(|e| messages::name(&e, &name))?;
            println!("{}", messages::project_added(name.trim()));
            Ok(0)
        }
        Command::Note { text, images } => note(s, &text, &images).await,
        Command::Retry { message } => retry(s, &message).await,
        Command::Undo { message } => {
            let id = find_message(s, &message).await?;
            usecases::undo_message(s, &SystemClock, id)
                .await
                .map_err(|e| messages::undo(&e, false))?;
            println!("{}", messages::undone());
            Ok(0)
        }
        Command::Redo { message } => {
            let id = find_message(s, &message).await?;
            usecases::redo_message(s, &SystemClock, id)
                .await
                .map_err(|e| messages::undo(&e, true))?;
            println!("{}", messages::redone());
            Ok(0)
        }
        Command::Answer { question, text } => answer(s, &question, &text).await,
        Command::Dismiss { question } => {
            let q = find_question(s, &question).await?;
            usecases::dismiss(s, &SystemClock, q)
                .await
                .map_err(store_err)?;
            println!("{}", messages::dismissed());
            Ok(0)
        }
        Command::Show { project } => show(s, &project).await,
        Command::Search { text, all } => search(s, &text, all).await,
        Command::Purge { message, yes } => purge(s, &message, yes).await,
        Command::Providers => providers(s).await,
        Command::Config { what } => config(s, what).await,
    }
}

// ---- códigos curtos ----

/// O menor prefixo que não serve a nenhum outro id. Começa em 18 caracteres (instante + versão do UUIDv7):
/// um código impresso hoje não vira ambíguo amanhã por causa de uma nota gravada no mesmo milissegundo.
fn short(id: Uuid, all: &[Uuid]) -> String {
    let full = id.hyphenated().to_string();
    for len in 18..full.len() {
        let p = &full[..len];
        if !p.ends_with('-')
            && !all
                .iter()
                .any(|o| *o != id && o.hyphenated().to_string().starts_with(p))
        {
            return p.to_owned();
        }
    }
    full
}

fn pick(all: &[Uuid], prefix: &str, what: &str) -> Res<Uuid> {
    let prefix = prefix.trim().to_lowercase();
    let hits: Vec<Uuid> = all
        .iter()
        .copied()
        .filter(|i| !prefix.is_empty() && i.hyphenated().to_string().starts_with(&prefix))
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(messages::prefix_not_found(what, &prefix)),
        _ => Err(messages::prefix_ambiguous(what, &prefix)),
    }
}

async fn all_messages(s: &SqliteStore) -> Res<Vec<Message>> {
    s.messages(usize::MAX).await.map_err(store_err)
}

async fn find_message(s: &SqliteStore, prefix: &str) -> Res<MessageId> {
    let ids: Vec<Uuid> = all_messages(s).await?.iter().map(|m| m.id.0).collect();
    pick(&ids, prefix, "nota").map(MessageId)
}

async fn find_question(s: &SqliteStore, prefix: &str) -> Res<QuestionId> {
    let ids: Vec<Uuid> = s
        .open_questions()
        .await
        .map_err(store_err)?
        .iter()
        .map(|q| q.id.0)
        .collect();
    pick(&ids, prefix, "pergunta aberta").map(QuestionId)
}

async fn short_message(s: &SqliteStore, id: MessageId) -> Res<String> {
    let ids: Vec<Uuid> = all_messages(s).await?.iter().map(|m| m.id.0).collect();
    Ok(short(id.0, &ids))
}

// ---- notas ----

fn mime_of(path: &Path) -> Res<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase);
    match ext.as_deref() {
        Some("png") => Ok("image/png"),
        Some("jpg" | "jpeg") => Ok("image/jpeg"),
        Some("gif") => Ok("image/gif"),
        Some("webp") => Ok("image/webp"),
        _ => Err(messages::bad_image(
            &path.display().to_string(),
            "tipo de arquivo desconhecido",
        )),
    }
}

async fn note(s: &SqliteStore, text: &str, images: &[PathBuf]) -> Res<u8> {
    let mut files = Vec::new();
    for p in images {
        let bytes = std::fs::read(p)
            .map_err(|e| messages::bad_image(&p.display().to_string(), &e.to_string()))?;
        files.push((mime_of(p)?.to_owned(), bytes));
    }
    let id = usecases::capture(s, &SystemClock, text, files)
        .await
        .map_err(|e| match e {
            StoreError::Conflict => messages::EMPTY_NOTE.to_owned(),
            e => store_err(e),
        })?;
    let code = short_message(s, id).await?;
    println!("{}", messages::note_saved(&code));
    match model::load(s).await {
        Ok(m) => {
            organize(s, &m, id).await?;
        }
        Err(reason) => println!("{}", messages::not_organized(&reason, &code)),
    }
    Ok(0)
}

async fn retry(s: &SqliteStore, prefix: &str) -> Res<u8> {
    let id = find_message(s, prefix).await?;
    match s.message_state(id).await.map_err(store_err)? {
        MessageState::Unstructured(_) => usecases::retry(s, &SystemClock, id)
            .await
            .map_err(store_err)?,
        MessageState::Waiting => {}
        _ => return Err(messages::ALREADY_ORGANIZED.into()),
    }
    let m = model::load(s)
        .await
        .map_err(|reason| messages::not_organized(&reason, &prefix.to_lowercase()))?;
    Ok(u8::from(organize(s, &m, id).await?))
}

async fn answer(s: &SqliteStore, prefix: &str, text: &str) -> Res<u8> {
    let q = find_question(s, prefix).await?;
    let message = s.question(q).await.map_err(store_err)?.message;
    usecases::answer(s, &SystemClock, q, text)
        .await
        .map_err(store_err)?;
    let code = short_message(s, message).await?;
    println!("{}", messages::answer_saved(&code));
    match model::load(s).await {
        Ok(m) => Ok(u8::from(organize(s, &m, message).await?)),
        Err(reason) => {
            println!("{}", messages::not_organized(&reason, &code));
            Ok(0)
        }
    }
}

/// Organiza as notas que esperam, da mais antiga até a `target`. `true` = a `target` falhou.
async fn organize(s: &SqliteStore, model: &Model, target: MessageId) -> Res<bool> {
    loop {
        match usecases::structure_next(s, model, &SystemClock)
            .await
            .map_err(store_err)?
        {
            StructureOutcome::Nothing => return Ok(false),
            StructureOutcome::Stored { message, .. } => {
                let head = if message == target {
                    messages::ORGANIZED
                } else {
                    messages::ORGANIZED_OTHER
                };
                print_stored(s, message, head).await?;
                if message == target {
                    return Ok(false);
                }
            }
            StructureOutcome::Failed { message, why } => {
                let code = short_message(s, message).await?;
                println!("{}", messages::organize_failed(why, &code));
                if message == target {
                    return Ok(true);
                }
            }
        }
    }
}

fn line(c: &Claim) -> String {
    let mut out = format!("{} · {}", messages::kind(c.kind), c.text);
    if let Some(d) = c.due {
        out += &format!(" ({} {d})", messages::DUE_PREFIX);
    }
    if c.pending_on.is_some() {
        out += &format!(" ({})", messages::PENDING_NOTE);
    }
    out
}

async fn print_stored(s: &SqliteStore, message: MessageId, head: &str) -> Res<()> {
    println!("{head}");
    let claims = s.claims_of_message(message).await.map_err(store_err)?;
    if claims.is_empty() {
        println!("  {}", messages::NOTHING_FOUND);
    }
    let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
    let relations = s.relations_touching(&ids).await.map_err(store_err)?;
    for c in &claims {
        let mut replaced = false;
        for r in relations
            .iter()
            .filter(|r| r.kind == RelationKind::Supersedes && r.from == c.id)
        {
            if let Some(old) = s.claim(r.to).await.map_err(store_err)? {
                println!("  - {}", line(&old));
                replaced = true;
            }
        }
        println!("  {}{}", if replaced { "+ " } else { "" }, line(c));
    }
    let asked = s.questions_of_message(message).await.map_err(store_err)?;
    let open = asked.iter().find(|a| a.resolution.is_none());
    if let Some(a) = open {
        let all: Vec<Uuid> = s
            .open_questions()
            .await
            .map_err(store_err)?
            .iter()
            .map(|q| q.id.0)
            .collect();
        println!("{}", messages::open_question(&a.question.text));
        for o in &a.question.options {
            println!("  · {o}");
        }
        println!("{}", messages::answer_hint(&short(a.question.id.0, &all)));
    }
    Ok(())
}

// ---- consultas ----

async fn show(s: &SqliteStore, project: &str) -> Res<u8> {
    let name = project.trim();
    let inbox =
        name.eq_ignore_ascii_case(INBOX_NAME) || name.eq_ignore_ascii_case(messages::INBOX_LABEL);
    let shown = if inbox { messages::INBOX_LABEL } else { name };
    let entity = s
        .entity_by_name(
            ibid_core::model::EntityKind::Project,
            if inbox { INBOX_NAME } else { name },
        )
        .await
        .map_err(store_err)?;
    let Some(entity) = entity else {
        if inbox {
            println!("{}", messages::project_empty(shown));
            return Ok(0);
        }
        return Err(messages::unknown_project(name));
    };
    let v = load_project(s, entity.id).await.map_err(store_err)?;
    println!("{shown}");
    let groups = [
        &v.decisions,
        &v.open_tasks,
        &v.open_questions,
        &v.facts,
        &v.ideas,
    ];
    if groups.iter().all(|g| g.is_empty()) {
        println!("{}", messages::project_empty(shown));
    }
    for (title, claims) in messages::SECTIONS.iter().zip(groups) {
        if claims.is_empty() {
            continue;
        }
        println!("\n{title}");
        for c in claims {
            let due = c
                .due
                .map(|d| format!(" ({} {d})", messages::DUE_PREFIX))
                .unwrap_or_default();
            println!("  · {}{due}", c.text);
        }
    }
    Ok(0)
}

async fn search(s: &SqliteStore, text: &str, all: bool) -> Res<u8> {
    let hits = usecases::search(s, text, all, 50)
        .await
        .map_err(store_err)?;
    if hits.is_empty() {
        println!("{}", messages::no_hits(text));
    }
    for h in hits {
        let mark = if h.standing == Standing::Current {
            String::new()
        } else {
            format!(" [{}]", messages::standing(h.standing))
        };
        println!("  {}{mark}", line(&h.claim));
    }
    Ok(0)
}

async fn purge(s: &SqliteStore, prefix: &str, yes: bool) -> Res<u8> {
    let id = find_message(s, prefix).await?;
    let items = s.claims_of_message(id).await.map_err(store_err)?.len();
    if !yes {
        let m = s.message(id).await.map_err(store_err)?;
        let text: String = m.text.chars().take(60).collect();
        let code = short_message(s, id).await?;
        println!("{}", messages::purge_preview(&text, items, &code));
        return Ok(2);
    }
    // Os arquivos órfãos que a Store devolve já foram apagados por ela: aqui é só informação.
    usecases::purge(s, &SystemClock, id)
        .await
        .map_err(store_err)?;
    println!("{}", messages::purged(items));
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
        let name = kind.name();
        if let Some(reason) = kind.unsupported_reason() {
            println!("{}", messages::provider_unsupported(name, reason));
        } else if let Some(d) = found.iter().find(|d| d.kind == kind) {
            println!(
                "{}",
                messages::provider_found(name, &d.version, &d.path.display().to_string())
            );
        } else {
            println!("{}", messages::provider_missing(name));
        }
    }
    let provider = s.setting("provider").await.map_err(store_err)?;
    match provider {
        Some(p) => {
            let m = s.setting("model").await.map_err(store_err)?;
            println!("{}", messages::in_use(&p, m.as_deref().unwrap_or("sonnet")));
        }
        None => println!("{}", messages::NOT_IN_USE),
    }
    Ok(0)
}

async fn config(s: &SqliteStore, what: ConfigKey) -> Res<u8> {
    let (key, value) = match what {
        ConfigKey::Provider { value } => {
            let kind =
                model::kind_named(&value).ok_or_else(|| messages::unknown_provider(&value))?;
            if let Some(reason) = kind.unsupported_reason() {
                return Err(messages::refused_provider(kind.name(), reason));
            }
            ("provider", value)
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
            ("model", value)
        }
        ConfigKey::Prompt { value } => ("default_prompt", value),
    };
    s.set_setting(key, &value, SystemClock.now())
        .await
        .map_err(store_err)?;
    println!("{}", messages::config_saved(key, &value));
    Ok(0)
}
