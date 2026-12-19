//! Todo o texto que a pessoa lê, em pt-BR, num lugar só (ponto de partida do i18n).
//! Regra: uma frase clara, dizendo o que aconteceu e o que a pessoa pode fazer.

use ibid_core::model::{ClaimKind, StructureFailure};
use ibid_core::ports::StoreError;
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
        Standing::Retracted => "desfeito",
        Standing::Pending(_) => "aguarda resposta",
    }
}

pub const INBOX_LABEL: &str = "Notas sem projeto";
pub const DUE: &str = "prazo";
pub const PENDING: &str = "aguarda a sua resposta";
pub const NOTE_WORD: &str = "nota";
pub const QUESTION_WORD: &str = "pergunta aberta";

/// O motivo da falha: o detalhe, quando há, diz mais que o estado gravado.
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

/// Trecho vindo do modelo, curto e numa linha.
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
        ResponseError::NeedsAnswerWithoutQuestion => {
            "marcou um item como dependente de uma pergunta que não fez".into()
        }
    };
    format!("a resposta do modelo {what}")
}

pub fn failure(why: StructureFailure) -> &'static str {
    match why {
        StructureFailure::ProviderUnavailable => "o modelo não está disponível",
        StructureFailure::Timeout => "o modelo demorou demais para responder",
        StructureFailure::InvalidResponse => "a resposta do modelo não pôde ser lida",
    }
}

// ---- notas ----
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
pub const UNDONE: &str = "Desfeito: os itens dessa nota não aparecem mais nos projetos.";
pub const REDONE: &str = "Refeito: os itens dessa nota voltaram a aparecer nos projetos.";
pub fn project_added(name: &str) -> String {
    format!("Projeto «{name}» criado.")
}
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
    format!("não consegui organizar: {}", failure(why))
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

// ---- configuração e provedores ----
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

// ---- uso da linha de comando ----
pub const USAGE: &str = "Não entendi o comando. Rode `ibid --help` para ver os comandos.";
pub const HELP_FLAG: &str = "Mostra esta ajuda";

// ---- erros ----
pub fn store(e: &StoreError) -> String {
    match e {
        StoreError::NotFound => "Isso não existe mais no banco; talvez tenha sido apagado. Confira o código e tente de novo.".into(),
        StoreError::Conflict => "Não dá para fazer isso agora, porque já foi feito antes.".into(),
        StoreError::NewerVersion { .. } => NEWER_DB.into(),
        StoreError::NotADatabase => "O arquivo do banco não é um banco do ibid. Não mexi nele.".into(),
        StoreError::Backend(m) => format!("Não consegui ler ou gravar o banco de dados. Confira se o arquivo existe e se você pode escrever nele. (Detalhe técnico: {m})"),
    }
}
pub fn undo(e: &UndoError, redo: bool) -> String {
    match e {
        UndoError::NothingToUndo if redo => "Essa nota não tem nada para refazer: ela não foi desfeita.".into(),
        UndoError::NothingToUndo => "Essa nota não tem nada para desfazer.".into(),
        UndoError::Blocked { .. } => "Não dá para desfazer: um item dessa nota já foi substituído ou concluído por outra nota. Desfaça primeiro a nota mais nova.".into(),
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
        NameError::Store(e) => store(e),
    }
}
pub fn reserved_name(given: &str) -> String {
    format!("O nome «{given}» é reservado para as notas sem projeto. Escolha outro nome.")
}
pub fn unknown_project(name: &str) -> String {
    format!("Não existe o projeto «{name}». Crie com `ibid project add {name}`.")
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
    "Não sei onde guardar o banco neste computador. Defina IBID_DB com o caminho de um arquivo.";
pub const WRITE_FAILED: &str = "Não consegui escrever a saída.";
pub const IMG_MISMATCH: &str = "o conteúdo não corresponde à extensão do arquivo";
pub const NO_TEXT_IMAGE: &str = "(só imagem)";
pub fn zero_items(code: &str) -> String {
    format!("Não encontrei nenhum item nela. Para tentar de novo, rode `ibid retry {code}`.")
}
pub fn zero_items_after(code: &str) -> String {
    format!(
        "Organizei a nota, mas não encontrei nenhum item nela. Para tentar de novo, rode `ibid retry {code}`."
    )
}
