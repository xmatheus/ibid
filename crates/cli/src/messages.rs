//! All the text the person reads, in pt-BR, in a single place (starting point for i18n).
//! Rule: one clear sentence, saying what happened and what the person can do.

use ibid_core::host::{HostItem, HostItemKind, HostState, RepoRef};
use ibid_core::model::{ClaimKind, StructureFailure};
use ibid_core::ports::{HostError, StoreError};
use ibid_core::response::ResponseError;
use ibid_core::state::Standing;
use ibid_core::usecases::{FailureDetail, NameError, UndoError};

pub fn kind(k: ClaimKind) -> &'static str {
    match k {
        ClaimKind::Decision => "decisão",
        ClaimKind::Task => "tarefa",
        ClaimKind::Question => "pergunta",
        ClaimKind::Fact => "fato",
        ClaimKind::Idea => "ideia",
    }
}

pub fn standing(s: Standing) -> &'static str {
    match s {
        Standing::Current => "vigente",
        Standing::SupersededBy(_) => "substituído",
        Standing::ConcludedBy(_) => "concluído",
        Standing::Retracted => "excluído",
        Standing::Pending(_) => "aguarda resposta",
    }
}

pub const INBOX_LABEL: &str = "Notas sem projeto";
pub const DUE: &str = "prazo";
pub const PENDING: &str = "aguarda a sua resposta";
pub const NOTE_WORD: &str = "nota";
pub const QUESTION_WORD: &str = "pergunta aberta";

/// The reason for the failure: the detail, when there is one, says more than the saved state.
pub fn failure_reason(why: StructureFailure, detail: Option<&FailureDetail>) -> String {
    match detail {
        None => failure(why).into(),
        Some(FailureDetail::Provider(t)) if t.trim().is_empty() => {
            "o programa do modelo terminou com erro sem dizer o motivo".into()
        }
        Some(FailureDetail::Provider(t)) => format!(
            "o programa do modelo terminou com erro (Detalhe do provedor: {})",
            t.split_whitespace().collect::<Vec<_>>().join(" ")
        ),
        Some(FailureDetail::Response(e)) => response(e),
    }
}

/// A snippet coming from the model, short and on one line.
fn short(s: &str) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(60) {
        Some((i, _)) => format!("{}…", &flat[..i]),
        None => flat,
    }
}

fn response(e: &ResponseError) -> String {
    let what = match e {
        ResponseError::NotJson => "não veio no formato combinado".into(),
        ResponseError::UnknownKind(k) => format!("usou um tipo desconhecido («{}»)", short(k)),
        ResponseError::DuplicateLabel(l) => format!("repetiu o rótulo «{}»", short(l)),
        ResponseError::UnknownLabel(l) => {
            format!("citou um rótulo que não existe («{}»)", short(l))
        }
        ResponseError::CandidateOutOfRange(n) => {
            format!("citou um item antigo que não foi oferecido (k{n})")
        }
        ResponseError::SelfRelation(l) => format!("ligou o item «{}» a ele mesmo", short(l)),
        ResponseError::EmptyText(l) => format!("trouxe um texto vazio em «{}»", short(l)),
        ResponseError::UnknownProject(p) => {
            format!("usou um projeto que não existe («{}»)", short(p))
        }
    };
    format!("a resposta do modelo {what}")
}

pub fn failure(why: StructureFailure) -> &'static str {
    match why {
        StructureFailure::ProviderUnavailable => "o modelo não está disponível",
        StructureFailure::ProviderLoggedOut => {
            "o Claude Code está sem login (rode `claude` e, dentro dele, `/login`)"
        }
        StructureFailure::ProviderOffline => "não houve conexão com o modelo (confira a rede)",
        StructureFailure::Timeout => "o modelo demorou demais para responder",
        StructureFailure::InvalidResponse => "a resposta do modelo não pôde ser lida",
        StructureFailure::Internal => "um erro do ibid interrompeu a organização",
        StructureFailure::Cancelled => "a organização foi cancelada na janela",
    }
}

// ---- notes ----
pub fn note_saved(code: &str) -> String {
    format!("Nota salva (código {code}).")
}
pub fn not_organized(reason: &str, code: &str) -> String {
    format!(
        "A nota ainda não foi organizada: {reason}. Depois de resolver, rode `ibid retry {code}`."
    )
}
pub fn organize_failed(reason: &str, code: &str) -> String {
    format!(
        "A nota continua salva, mas não consegui organizar: {reason}. Para tentar de novo, rode `ibid retry {code}`."
    )
}
pub fn other_failed(start: &str, reason: &str, code: &str) -> String {
    format!(
        "A nota «{start}», que estava esperando, continua salva, mas não consegui organizar: {reason}. Para tentar de novo, rode `ibid retry {code}`."
    )
}
pub const ORGANIZED: &str = "Organizei a nota:";
pub fn organized_other(start: &str) -> String {
    format!("Antes, organizei uma nota que estava esperando («{start}»):")
}
pub const NOTHING_FOUND: &str = "Não encontrei nenhum item nessa nota.";
pub fn open_question(text: &str) -> String {
    format!("Pergunta do modelo: {text}")
}
pub fn answer_hint(q: &str) -> String {
    format!("Para responder: ibid answer {q} \"sua resposta\"\nPara descartar: ibid dismiss {q}")
}
pub const ANSWER_SAVED: &str = "Resposta salva.";
pub const DISMISSED: &str =
    "Pergunta descartada. Os itens que dependiam da resposta não aparecem nos projetos.";
pub const UNDONE: &str = "Excluída: os itens dessa nota não aparecem mais nos projetos.";
pub const REDONE: &str = "Restaurada: os itens dessa nota voltaram a aparecer nos projetos.";
pub const UNDONE_NONE_SHOWN: &str = "Excluída. Nenhum item dessa nota aparecia nos projetos.";
pub const REDONE_NONE_SHOWN: &str =
    "Restaurada. Nenhum item dessa nota aparece nos projetos agora.";
pub fn project_added(name: &str) -> String {
    format!("Projeto «{name}» criado.")
}
pub fn project_renamed(old: &str, new: &str) -> String {
    format!("Projeto «{old}» agora se chama «{new}». As notas antigas continuam nele.")
}
pub const RENAME_EMPTY: &str = "O novo nome está vazio. Escreva um nome.";
pub const INBOX_NOT_RENAMED: &str = "«Notas sem projeto» não pode mudar de nome.";
pub fn project_empty(name: &str) -> String {
    format!("Nenhum item em {name} por enquanto.")
}
pub fn no_hits(q: &str) -> String {
    format!("Nenhum item encontrado para «{q}».")
}
pub fn cut_at(n: usize) -> String {
    format!("Mostrando os {n} primeiros. Refine a busca para ver menos.")
}
pub const SECTIONS: [&str; 5] = [
    "Decisões",
    "Tarefas",
    "Perguntas em aberto",
    "Fatos",
    "Ideias",
];
pub fn item_note(code: &str) -> String {
    format!("(nota {code})")
}

// ---- log ----
pub const NO_NOTES: &str = "Ainda não há notas.";
pub const STATE_DONE: &str = "organizada";
pub const STATE_WAITING: &str = "esperando para organizar";
pub fn state_failed(why: StructureFailure) -> String {
    match why {
        // It was not a failure: the person cancelled.
        StructureFailure::Cancelled => "não organizada: você cancelou na janela".into(),
        _ => format!("não consegui organizar: {}", failure(why)),
    }
}
pub fn state_awaiting(question: &str, code: &str) -> String {
    format!("aguarda a sua resposta: «{question}» (código {code})")
}
pub const STATE_AWAITING_PLAIN: &str = "aguarda a sua resposta";

// ---- purge ----
fn items_phrase(n: usize) -> String {
    match n {
        1 => "1 item que veio dela".into(),
        n => format!("{n} itens que vieram dela"),
    }
}
pub fn purge_preview(start: &str, items: usize) -> String {
    let tail = match items {
        0 => ", que não tem itens.".to_owned(),
        1 => " e o 1 item que veio dela.".to_owned(),
        n => format!(" e os {n} itens que vieram dela."),
    };
    format!(
        "Isto apagaria para sempre a nota «{start}»{tail} Nada foi apagado. Para apagar, rode de novo com --yes."
    )
}
pub fn purged(start: &str, items: usize) -> String {
    if items == 0 {
        format!("Apaguei para sempre a nota «{start}». Ela não tinha itens.")
    } else {
        format!(
            "Apaguei para sempre a nota «{start}» e {}.",
            items_phrase(items)
        )
    }
}

// ---- settings and providers ----
pub fn provider_saved(v: &str) -> String {
    format!("Provedor salvo: {v}.")
}
pub fn model_saved(v: &str) -> String {
    format!("Modelo salvo: {v}.")
}
pub const PROMPT_SAVED: &str =
    "Orientações do prompt salvas; o formato da resposta continua o do ibid.";
pub const PROMPT_RESET: &str = "Orientações do prompt do ibid restauradas.";
pub const PROMPT_EMPTY: &str = "O texto das orientações está vazio. Escreva o texto, ou use `ibid config prompt --reset` para voltar às do ibid.";
pub const PROMPT_NEEDS_VALUE: &str =
    "Falta o texto das orientações. Escreva o texto, ou use `--reset` para voltar às do ibid.";
pub fn config_provider(v: Option<&str>) -> String {
    match v {
        Some(v) => format!("Provedor: {v}"),
        None => "Provedor: nenhum (use `ibid config provider claude`)".into(),
    }
}
pub fn config_model(v: &str) -> String {
    format!("Modelo: {v}")
}
pub fn config_prompt(custom: bool) -> String {
    format!(
        "Orientações do prompt: {}",
        if custom {
            "personalizadas"
        } else {
            "as do ibid"
        }
    )
}
pub fn configured(provider: &str, model: &str) -> String {
    format!("Configurado: {provider} ({model}).")
}
pub const NOT_CONFIGURED: &str = "Nenhum provedor configurado. Use `ibid config provider claude`.";
pub fn provider_found(name: &str, version: &str, path: &str) -> String {
    format!("{name}: pronto para usar ({version}, em {path}).")
}
pub fn provider_missing(program: &str) -> String {
    format!("{program}: não encontrei o programa `{program}` neste computador.")
}
const UNSAFE: &str =
    "não há como impedir que ele altere arquivos ou rode comandos no seu computador";
pub fn provider_unsupported(program: &str) -> String {
    format!("{program}: não pode ser usado, porque {UNSAFE}.")
}
pub fn refused_provider(program: &str) -> String {
    format!("O provedor «{program}» não pode ser usado, porque {UNSAFE}. Use `claude`.")
}
pub fn unknown_provider(name: &str) -> String {
    format!("Não conheço o provedor «{name}». O único que pode ser usado é claude.")
}
pub fn unknown_model(model: &str, provider: &str, valid: &[String]) -> String {
    format!(
        "O modelo «{model}» não existe para {provider}. Escolha um destes: {}.",
        valid.join(", ")
    )
}
pub const NO_PROVIDER: &str = "nenhum modelo está configurado (rode `ibid config provider claude`)";
pub fn program_missing(program: &str) -> String {
    format!("o programa `{program}` não foi encontrado neste computador")
}

// ---- command-line usage ----
pub const USAGE: &str = "Não entendi o comando. Rode `ibid --help` para ver os comandos.";
pub const HELP_FLAG: &str = "Mostra esta ajuda";

// ---- errors ----
pub fn store(e: &StoreError) -> String {
    match e {
        StoreError::NotFound => "Isso não existe mais no banco; talvez tenha sido apagado. Confira o código e tente de novo.".into(),
        StoreError::Conflict => "Não dá para fazer isso agora, porque já foi feito antes.".into(),
        StoreError::NameTaken(n) => format!("O nome «{n}» já é de outro projeto."),
        StoreError::NewerVersion { .. } => NEWER_DB.into(),
        StoreError::NotADatabase => "O arquivo do banco não é um banco do ibid. Não mexi nele.".into(),
        StoreError::Backend(m) => format!("Não consegui ler ou gravar o banco de dados. Confira se o arquivo existe e se você pode escrever nele. (Detalhe técnico: {m})"),
    }
}
pub fn undo(e: &UndoError, redo: bool) -> String {
    match e {
        UndoError::NothingToUndo if redo => "Essa nota não tem nada para restaurar: ela não foi excluída.".into(),
        UndoError::NothingToUndo => "Essa nota não tem nada para excluir.".into(),
        UndoError::Blocked { .. } if redo => "Não dá para restaurar: outra nota já substituiu ou concluiu um item que essa nota substituía ou concluía. Exclua primeiro a nota mais nova.".into(),
        UndoError::Blocked { .. } => "Não dá para excluir: um item dessa nota já foi substituído ou concluído por outra nota. Exclua primeiro a nota mais nova.".into(),
        UndoError::AwaitingAnswer => "Não dá para excluir: essa nota espera a resposta de uma pergunta. Responda com `ibid answer` ou descarte com `ibid dismiss` antes.".into(),
        UndoError::Store(e) => store(e),
    }
}
pub fn name(e: &NameError, given: &str) -> String {
    match e {
        NameError::Empty => {
            "O nome do projeto está vazio. Escreva um nome, por exemplo `ibid project add notas`."
                .into()
        }
        NameError::Reserved => reserved_name(given),
        NameError::Taken => format!("O projeto «{given}» já existe. Escolha outro nome."),
        NameError::Invalid => {
            "O nome não pode começar com # nem com @, nem ter aspas ou quebra de linha.".into()
        }
        NameError::Excluded => EXCLUDED_PROJECT.into(),
        NameError::Store(e) => store(e),
    }
}
pub const EXCLUDED_PROJECT: &str = "Esse projeto está em Excluídos. Restaure o projeto na janela do ibid antes de mudar algo nele.";
pub fn reserved_name(given: &str) -> String {
    format!("O nome «{given}» é reservado para as notas sem projeto. Escolha outro nome.")
}
/// A project name as an argument of a suggested command: in single quotes (the shell does not
/// expand anything inside them) when it has a space, an accent or any symbol other than `-`, `_`
/// or `.`.
pub fn quoted(name: &str) -> String {
    if name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', r"'\''"))
    }
}
pub fn unknown_project(name: &str) -> String {
    let arg = quoted(name);
    format!("Não existe o projeto «{name}». Crie com `ibid project add {arg}`.")
}
pub fn code_too_short(given: &str) -> String {
    format!(
        "O código «{given}» é curto demais: ele precisa ter 8 caracteres. Rode `ibid log` para ver os códigos."
    )
}
pub fn code_not_found(what: &str, given: &str) -> String {
    if what == QUESTION_WORD {
        format!(
            "Não encontrei nenhuma pergunta aberta com o código «{given}». Rode `ibid log` para ver as notas que esperam resposta."
        )
    } else {
        format!(
            "Não encontrei nenhuma nota com o código «{given}». Rode `ibid log` para ver os códigos."
        )
    }
}
pub fn code_ambiguous(what: &str, given: &str) -> String {
    let a = if what == QUESTION_WORD {
        "pergunta"
    } else {
        "nota"
    };
    format!(
        "Mais de uma {a} tem um código que termina com «{given}». Rode `ibid log --full` e use o código inteiro."
    )
}
pub const ALREADY_ORGANIZED: &str = "Essa nota já foi organizada; não há o que tentar de novo.";
pub const AWAITS_ANSWER: &str = "Essa nota espera a sua resposta; use `ibid answer`.";
pub const EMPTY_NOTE: &str = "A nota está vazia. Escreva um texto ou passe uma imagem com --image.";
pub fn bad_image(path: &str, why: &str) -> String {
    format!(
        "A nota não foi salva: não consegui usar a imagem «{path}» ({why}). Corrija e rode de novo."
    )
}
pub const IMG_MISSING: &str = "o arquivo não existe";
pub const IMG_DIR: &str = "é uma pasta";
pub const IMG_DENIED: &str = "você não tem permissão para ler";
pub const IMG_TYPE: &str = "não é png, jpg, gif ou webp";
pub const IMG_BIG: &str = "é maior que 20 MB";
pub const IMG_EMPTY: &str = "o arquivo está vazio";
pub const IMG_UNREADABLE: &str = "não consegui ler o arquivo";
pub const NEWER_DB: &str =
    "Este banco foi criado por uma versão mais nova do ibid. Atualize o ibid para abrir.";
pub fn not_a_db(path: &str) -> String {
    format!(
        "«{path}» existe e não é um banco do ibid. Não mexi nele. Aponte IBID_DB para outro arquivo."
    )
}
pub fn db_open(path: &str) -> String {
    format!(
        "Não consegui abrir o banco em «{path}». Confira se a pasta existe e se você pode escrever nela."
    )
}
pub fn db_dir(dir: &str) -> String {
    format!(
        "Não consegui criar a pasta do banco em «{dir}». Defina IBID_DB com o caminho de um arquivo."
    )
}
pub const NO_DATA_DIR: &str =
    "Não sei onde salvar o banco neste computador. Defina IBID_DB com o caminho de um arquivo.";
pub const WRITE_FAILED: &str = "Não consegui escrever a saída.";
pub const NO_TEXT_IMAGE: &str = "(só imagem)";

// ---- read ----
pub const READ_IMAGES: &str = "Imagens:";
pub const READ_ITEMS: &str = "Itens:";
pub const READ_NO_ITEMS: &str = "Nenhum item veio desta nota.";
/// The marker the window leaves in the text where an image was attached.
pub fn image_marker(n: usize) -> String {
    format!("[imagem {n}]")
}
pub fn image_only(n: usize) -> &'static str {
    if n == 1 {
        "A nota e a imagem foram salvas. O modelo ainda não lê imagens, então nada foi organizado."
    } else {
        "A nota e as imagens foram salvas. O modelo ainda não lê imagens, então nada foi organizado."
    }
}
pub fn image_not_read(n: usize) -> &'static str {
    if n == 1 {
        "A imagem foi salva com a nota, mas não foi lida: o modelo ainda não lê imagens."
    } else {
        "As imagens foram salvas com a nota, mas não foram lidas: o modelo ainda não lê imagens."
    }
}
pub fn zero_items(code: &str) -> String {
    format!("Não encontrei nenhum item nela. Para tentar de novo, rode `ibid retry {code}`.")
}
pub fn zero_items_after(code: &str) -> String {
    format!(
        "Organizei a nota, mas não encontrei nenhum item nela. Para tentar de novo, rode `ibid retry {code}`."
    )
}

// ---- GitHub (ibid only reads) ----
pub const NO_GH: &str = "O programa gh não está instalado. O ibid usa o gh para ler issues e PRs do GitHub; sem ele, o resto funciona normalmente.";
pub const NO_LOGIN: &str =
    "O gh está instalado, mas sem login. Rode `gh auth login` e tente de novo.";
pub const GH_READY: &str = "O gh está instalado e com login.";
pub const GH_UNCONFIRMED: &str = "O gh está instalado, mas não confirmou o login. Rode `gh auth status` para ver o motivo, ou `gh auth login` para entrar.";
pub const GH_CANNOT_RUN: &str =
    "O gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`.";
pub fn gh_status_failed(e: &HostError) -> String {
    format!(
        "O gh está instalado, mas não respondeu: {}",
        host_problem(e)
    )
}
pub const NO_LINKED: &str = "Nenhum repositório ligado. Para ligar um, rode `ibid github import dono/repo` ou `ibid github link <projeto> dono/repo`.";
pub const LINKED_HEAD: &str = "Repositórios ligados:";
pub fn linked_line(repo: &RepoRef, project: &str, last_read: Option<&str>) -> String {
    match last_read {
        Some(when) => format!("  {repo} · projeto «{project}» · lido em {when}"),
        None => format!(
            "  {repo} · projeto «{project}» · ainda não lido (rode `ibid github read {}`)",
            quoted(project)
        ),
    }
}
pub fn bad_repo(given: &str) -> String {
    format!("«{given}» não é um repositório no formato dono/repo. Escreva, por exemplo, acme/site.")
}
pub const INBOX_NO_REPOS: &str = "«Notas sem projeto» não pode ter repositórios ligados. Escolha um projeto, ou crie um com `ibid project add`.";
pub fn linked(repo: &RepoRef, project: &str) -> String {
    format!("{repo} ligado ao projeto «{project}».")
}
pub fn already_linked(repo: &RepoRef, project: &str) -> String {
    format!("{repo} já estava ligado ao projeto «{project}».")
}
pub fn unlinked(repo: &RepoRef, project: &str) -> String {
    format!("{repo} desligado do projeto «{project}». As notas e os itens continuam onde estavam.")
}
pub fn not_linked(repo: &RepoRef, project: &str) -> String {
    format!(
        "{repo} não está ligado ao projeto «{project}». Rode `ibid github` para ver os repositórios ligados."
    )
}
pub fn imported(project: &str, repo: &RepoRef) -> String {
    format!("Projeto «{project}» criado e ligado a {repo}.")
}
pub fn import_taken(name: &str, repo: &RepoRef) -> String {
    format!(
        "Já existe um projeto «{name}», então nenhum outro foi criado. Para ligar {repo} a ele, rode `ibid github link {} {repo}`.",
        quoted(name)
    )
}
pub fn project_without_repos(name: &str) -> String {
    format!(
        "O projeto «{name}» não tem repositórios ligados. Para ligar um, rode `ibid github link {} dono/repo`.",
        quoted(name)
    )
}
fn how_many(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}
pub fn read_counts(repo: &RepoRef, issues: usize, prs: usize) -> String {
    let issues_said = how_many(issues, "issue", "issues");
    let prs_said = how_many(prs, "PR", "PRs");
    match (issues, prs) {
        (0, 0) => format!("{repo} não tem issues nem PRs abertos."),
        (0, 1) => format!("{prs_said} lido de {repo} (nenhuma issue aberta)."),
        (0, _) => format!("{prs_said} lidos de {repo} (nenhuma issue aberta)."),
        (1, 0) => format!("{issues_said} lida de {repo} (nenhum PR aberto)."),
        (_, 0) => format!("{issues_said} lidas de {repo} (nenhum PR aberto)."),
        _ => format!("{issues_said} e {prs_said} lidos de {repo}."),
    }
}
pub fn closed_since(items: &[HostItem]) -> String {
    let list: Vec<String> = items
        .iter()
        .map(|i| format!("{} ({})", i.at, i.title))
        .collect();
    format!("Fecharam desde a última leitura: {}.", list.join(", "))
}
/// What went wrong and what to do, ending in a period; no rename hint.
fn host_problem(e: &HostError) -> String {
    const RETRY: &str = "Tente de novo; se continuar, rode `gh auth status`.";
    match e {
        HostError::Unavailable => {
            "o gh está sem login. Rode `gh auth login` e tente de novo.".into()
        }
        HostError::NoAccount(login) => format!(
            "a conta {login} não está mais no gh. Rode `gh auth login` para entrar com ela de novo."
        ),
        HostError::CannotRun => {
            "o gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`."
                .into()
        }
        HostError::NotFound => "o repositório não existe ou a sua conta não tem acesso.".into(),
        HostError::Timeout => {
            "o gh demorou demais para responder. Tente de novo daqui a pouco.".into()
        }
        HostError::Offline => {
            "o GitHub não respondeu. Confira a internet e tente de novo.".into()
        }
        HostError::RateLimited => {
            "o GitHub limitou o número de leituras por enquanto. Tente de novo mais tarde.".into()
        }
        HostError::Renamed { now } => format!("o GitHub respondeu com outro repositório ({now})."),
        // Only the window cuts a read short; the command line never cancels.
        HostError::Cancelled => "a leitura foi interrompida. Tente de novo.".into(),
        HostError::BadResponse => "a resposta do gh veio num formato inesperado. Tente de novo; se continuar, confira a versão com `gh --version`.".into(),
        HostError::Failed(t) if t.trim().is_empty() => {
            format!("o gh terminou com erro e não disse o motivo. {RETRY}")
        }
        HostError::Failed(t) => format!("o gh devolveu um erro (Detalhe do gh: {t}). {RETRY}"),
    }
}
/// The command that led to the read, and the project when it is known.
#[derive(Clone, Copy)]
pub enum Asked<'a> {
    /// `ibid github import`, before the project is created.
    Import,
    /// Just linked `typed` to this project (or created the project from it).
    Link {
        project: &'a str,
        typed: &'a RepoRef,
    },
    /// `ibid github read`, with or without a project.
    Read(Option<&'a str>),
}
pub fn read_failed(repo: &RepoRef, e: &HostError, asked: Asked) -> String {
    match (e, asked) {
        (HostError::Unavailable, _) => format!("{repo} não foi lido. {NO_LOGIN}"),
        (HostError::NotFound, _) => {
            let next = match asked {
                // Right after typing the name, the suspect is the name.
                Asked::Import => " Confira o nome.",
                Asked::Link { typed, .. } if typed == repo => " Confira o nome.",
                Asked::Link { .. } | Asked::Read(_) => {
                    " Se ele mudou de nome no GitHub, desligue o nome antigo e ligue o novo."
                }
            };
            format!("{repo} não foi lido: {}{next}", host_problem(e))
        }
        (HostError::Renamed { now }, Asked::Import) => format!(
            "{repo} não foi lido: o GitHub respondeu com outro repositório ({now}): ele deve ter mudado de nome. Importe pelo nome novo com `ibid github import {now}`."
        ),
        (HostError::Renamed { now }, Asked::Link { project: p, .. } | Asked::Read(Some(p))) => {
            renamed(repo, now, &quoted(p))
        }
        (HostError::Renamed { now }, Asked::Read(None)) => renamed(repo, now, "<projeto>"),
        _ => format!("{repo} não foi lido: {}", host_problem(e)),
    }
}
fn renamed(repo: &RepoRef, now: &str, p: &str) -> String {
    format!(
        "{repo} não foi lido: o GitHub respondeu com outro repositório ({now}): ele deve ter mudado de nome. Desligue o nome antigo com `ibid github unlink {p} {repo}` e ligue o novo com `ibid github link {p} {now}`."
    )
}
pub fn repos_failed(e: &HostError) -> String {
    match e {
        HostError::Unavailable => NO_LOGIN.into(),
        HostError::NotFound => "Os seus repositórios não foram listados: o GitHub recusou o pedido. Rode `gh auth status` para conferir o acesso da sua conta.".into(),
        e => format!("Os seus repositórios não foram listados: {}", host_problem(e)),
    }
}
pub const NO_REPOS: &str = "A sua conta não tem acesso a nenhum repositório.";
pub const LINKED_MARK: &str = "(ligado)";
pub const HOST_SECTION: &str = "Issues e PRs abertos";
pub const NO_OPEN_HOST: &str = "Nenhuma issue ou PR aberto.";
pub fn host_kind(k: HostItemKind) -> &'static str {
    match k {
        HostItemKind::Issue => "issue",
        HostItemKind::PullRequest => "PR",
    }
}
pub fn never_read(repo: &RepoRef, project: &str) -> String {
    format!(
        "{repo} ainda não foi lido. Rode `ibid github read {}`.",
        quoted(project)
    )
}
/// `possivelmente vencido: acme/site#12 fechou, acme/site#15 foi fechado`.
pub fn stale_tags(items: &[&HostItem]) -> String {
    let each: Vec<String> = items
        .iter()
        .map(|i| {
            let what = match (i.kind, i.state) {
                (HostItemKind::PullRequest, HostState::Merged) => "entrou",
                (HostItemKind::PullRequest, _) => "foi fechado",
                (HostItemKind::Issue, _) => "fechou",
            };
            format!("{} {what}", i.at)
        })
        .collect();
    format!("possivelmente vencido: {}", each.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Core refuses a project named as the reserved one is shown: its list must follow the label.
    #[test]
    fn the_inbox_label_is_a_reserved_project_name() {
        assert!(ibid_core::model::reserved_project_name(INBOX_LABEL));
    }

    #[test]
    fn a_gh_that_cannot_be_run_is_told_apart_from_a_missing_login() {
        let repo: RepoRef = "acme/site".parse().unwrap();
        assert_eq!(
            read_failed(&repo, &HostError::CannotRun, Asked::Read(None)),
            "acme/site não foi lido: o gh foi encontrado, mas não pôde ser rodado. Confira a instalação com `gh --version`."
        );
    }

    #[test]
    fn a_model_without_login_or_network_says_which_and_what_to_do() {
        assert_eq!(
            not_organized(failure(StructureFailure::ProviderLoggedOut), "a1b2"),
            "A nota ainda não foi organizada: o Claude Code está sem login (rode `claude` e, dentro dele, `/login`). Depois de resolver, rode `ibid retry a1b2`."
        );
        assert_eq!(
            not_organized(failure(StructureFailure::ProviderOffline), "a1b2"),
            "A nota ainda não foi organizada: não houve conexão com o modelo (confira a rede). Depois de resolver, rode `ibid retry a1b2`."
        );
    }

    #[test]
    fn a_note_cancelled_in_the_window_says_so_and_offers_retry() {
        assert_eq!(
            not_organized(failure(StructureFailure::Cancelled), "a1b2"),
            "A nota ainda não foi organizada: a organização foi cancelada na janela. Depois de resolver, rode `ibid retry a1b2`."
        );
    }

    #[test]
    fn a_blocked_redo_says_redo() {
        let by = ibid_core::ids::ClaimId::new(chrono::Utc::now());
        assert!(
            undo(&UndoError::Blocked { by }, true).starts_with("Não dá para restaurar: outra nota")
        );
        assert!(undo(&UndoError::Blocked { by }, false).starts_with("Não dá para excluir:"));
    }

    #[test]
    fn a_name_with_quotes_or_line_breaks_is_refused_with_a_sentence() {
        assert_eq!(
            name(&NameError::Invalid, "água \"viva\""),
            "O nome não pode começar com # nem com @, nem ter aspas ou quebra de linha."
        );
    }

    #[test]
    fn project_names_in_suggested_commands_can_be_pasted() {
        assert_eq!(quoted("notas"), "notas");
        assert_eq!(quoted("api-de_notas.v2"), "api-de_notas.v2");
        assert_eq!(quoted("água viva"), "'água viva'");
        assert_eq!(quoted("migração"), "'migração'");
        // Inside single quotes the shell expands nothing; a single quote closes, escapes and
        // reopens.
        assert_eq!(quoted("x `id` y"), "'x `id` y'");
        assert_eq!(quoted("custo $HOME"), "'custo $HOME'");
        assert_eq!(quoted("o \"site\""), "'o \"site\"'");
        assert_eq!(quoted("d'água"), r"'d'\''água'");
        let repo: RepoRef = "acme/site".parse().unwrap();
        let p = "água viva";
        assert_eq!(
            unknown_project(p),
            "Não existe o projeto «água viva». Crie com `ibid project add 'água viva'`."
        );
        assert_eq!(
            linked_line(&repo, p, None),
            "  acme/site · projeto «água viva» · ainda não lido (rode `ibid github read 'água viva'`)"
        );
        assert_eq!(
            import_taken(p, &repo),
            "Já existe um projeto «água viva», então nenhum outro foi criado. Para ligar acme/site a ele, rode `ibid github link 'água viva' acme/site`."
        );
        assert_eq!(
            project_without_repos(p),
            "O projeto «água viva» não tem repositórios ligados. Para ligar um, rode `ibid github link 'água viva' dono/repo`."
        );
        assert_eq!(
            never_read(&repo, p),
            "acme/site ainda não foi lido. Rode `ibid github read 'água viva'`."
        );
        let renamed = HostError::Renamed {
            now: "acme/site-novo".into(),
        };
        assert_eq!(
            read_failed(&repo, &renamed, Asked::Read(Some(p))),
            "acme/site não foi lido: o GitHub respondeu com outro repositório (acme/site-novo): ele deve ter mudado de nome. Desligue o nome antigo com `ibid github unlink 'água viva' acme/site` e ligue o novo com `ibid github link 'água viva' acme/site-novo`."
        );
        assert!(
            read_failed(&repo, &renamed, Asked::Read(None))
                .contains("`ibid github unlink <projeto> acme/site`")
        );
    }

    /// The GitHub sentences say what happened in the third person: no «consegui», «encontrei»,
    /// «criei», «liguei», «entendi», and none starts with «Li ».
    #[test]
    fn the_github_sentences_are_not_in_the_first_person() {
        let repo: RepoRef = "acme/site".parse().unwrap();
        let errors = [
            HostError::Unavailable,
            HostError::CannotRun,
            HostError::NotFound,
            HostError::Timeout,
            HostError::Offline,
            HostError::RateLimited,
            HostError::Renamed {
                now: "acme/site-novo".into(),
            },
            HostError::BadResponse,
            HostError::Cancelled,
            HostError::Failed(String::new()),
            HostError::Failed("não é só isso".into()),
        ];
        let mut said = vec![
            NO_GH.to_owned(),
            GH_CANNOT_RUN.to_owned(),
            linked(&repo, "água viva"),
            unlinked(&repo, "água viva"),
            import_taken("água viva", &repo),
        ];
        for (i, p) in [(0, 0), (0, 2), (4, 0), (4, 2), (1, 1)] {
            said.push(read_counts(&repo, i, p));
        }
        for e in &errors {
            said.push(gh_status_failed(e));
            said.push(repos_failed(e));
            for asked in [
                Asked::Import,
                Asked::Read(None),
                Asked::Read(Some("água viva")),
                Asked::Link {
                    project: "água viva",
                    typed: &repo,
                },
            ] {
                said.push(read_failed(&repo, e, asked));
            }
        }
        for s in &said {
            let low = s.to_lowercase();
            for stem in ["consegui", "encontrei", "criei", "liguei", "entendi"] {
                assert!(!low.contains(stem), "«{stem}» in «{s}»");
            }
            assert!(!s.starts_with("Li "), "«{s}»");
        }
        assert_eq!(
            read_counts(&repo, 4, 2),
            "4 issues e 2 PRs lidos de acme/site."
        );
        assert_eq!(
            read_counts(&repo, 0, 2),
            "2 PRs lidos de acme/site (nenhuma issue aberta)."
        );
        assert_eq!(
            unlinked(&repo, "água viva"),
            "acme/site desligado do projeto «água viva». As notas e os itens continuam onde estavam."
        );
    }
}
