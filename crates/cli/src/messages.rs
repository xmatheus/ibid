//! Todo o texto que a pessoa lê, em pt-BR, num lugar só (ponto de partida do i18n).

use ibid_core::model::{ClaimKind, StructureFailure};
use ibid_core::ports::StoreError;
use ibid_core::state::Standing;
use ibid_core::usecases::{NameError, UndoError};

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
pub const DUE_PREFIX: &str = "prazo";
pub const PENDING_NOTE: &str = "aguarda a sua resposta";

pub fn failure(why: StructureFailure) -> &'static str {
    match why {
        StructureFailure::ProviderUnavailable => "o modelo não está disponível",
        StructureFailure::Timeout => "o modelo demorou demais para responder",
        StructureFailure::InvalidResponse => "a resposta do modelo não pôde ser lida",
        StructureFailure::Cancelled => "a organização foi cancelada",
    }
}

pub fn note_saved(id: &str) -> String {
    format!("Nota salva (código {id}).")
}
pub fn not_organized(reason: &str, id: &str) -> String {
    format!(
        "A nota ainda não foi organizada: {reason}. Depois de resolver, rode `ibid retry {id}`."
    )
}
pub fn organize_failed(why: StructureFailure, id: &str) -> String {
    format!(
        "A nota continua salva, mas não consegui organizar: {}. Para tentar de novo, rode `ibid retry {id}`.",
        failure(why)
    )
}
pub const ORGANIZED: &str = "Organizei a nota:";
pub const ORGANIZED_OTHER: &str = "Também organizei uma nota que estava esperando:";
pub const NOTHING_FOUND: &str = "Não encontrei nenhum item nessa nota.";
pub fn open_question(text: &str) -> String {
    format!("Pergunta do modelo: {text}")
}
pub fn answer_hint(q: &str) -> String {
    format!("Para responder: ibid answer {q} \"sua resposta\"\nPara descartar: ibid dismiss {q}")
}
pub fn answer_saved(id: &str) -> String {
    format!("Resposta guardada (nota {id}).")
}
pub fn dismissed() -> &'static str {
    "Pergunta descartada. Os itens que dependiam dela foram desfeitos."
}
pub fn undone() -> &'static str {
    "Desfeito: os itens dessa nota saíram da visão dos projetos."
}
pub fn redone() -> &'static str {
    "Refeito: os itens dessa nota voltaram."
}
pub fn project_added(name: &str) -> String {
    format!("Projeto «{name}» criado.")
}
pub fn project_empty(name: &str) -> String {
    format!("Nenhum item em {name} por enquanto.")
}
pub fn no_hits(q: &str) -> String {
    format!("Nenhum item encontrado para «{q}».")
}
pub const SECTIONS: [&str; 5] = [
    "Decisões",
    "Tarefas",
    "Perguntas em aberto",
    "Fatos",
    "Ideias",
];
pub fn purge_preview(text: &str, items: usize, id: &str) -> String {
    format!(
        "Isto apagaria para sempre a nota «{text}» e {items} item(ns) que saíram dela. Nada foi apagado.\nPara apagar de verdade, rode: ibid purge {id} --yes"
    )
}
pub fn purged(items: usize) -> String {
    format!("Apaguei a nota e {items} item(ns) que saíram dela, sem deixar rastro.")
}
pub fn config_saved(key: &str, value: &str) -> String {
    format!("Guardado: {key} = {value}.")
}
pub fn in_use(provider: &str, model: &str) -> String {
    format!("Em uso: {provider} ({model}).")
}
pub const NOT_IN_USE: &str = "Nenhum provedor configurado. Use `ibid config provider claude`.";
pub fn provider_found(name: &str, version: &str, path: &str) -> String {
    format!("{name}: pronto para usar ({version}, em {path}).")
}
pub fn provider_missing(name: &str) -> String {
    format!("{name}: não encontrado no PATH.")
}
pub fn provider_unsupported(name: &str, reason: &str) -> String {
    format!("{name}: não é usado, porque {reason}.")
}

// Motivos de não haver modelo.
pub const NO_PROVIDER: &str = "nenhum modelo está configurado (rode `ibid config provider claude`)";
pub fn program_missing(program: &str) -> String {
    format!("o programa `{program}` não foi encontrado no PATH")
}

// Erros: uma frase, o que falhou e o que a pessoa pode fazer.
pub fn store(e: &StoreError) -> String {
    match e {
        StoreError::NotFound => "Não encontrei o que você pediu.".into(),
        StoreError::Conflict => {
            "Isso não pode ser feito agora: já foi feito ou o estado atual não permite.".into()
        }
        StoreError::Backend(m) => {
            format!(
                "O banco de dados falhou ({m}). Confira o arquivo e as permissões, e tente de novo."
            )
        }
    }
}
pub fn undo(e: &UndoError, redo: bool) -> String {
    match e {
        UndoError::NothingToUndo if redo => {
            "Essa nota não tem nada para refazer: ela não foi desfeita.".into()
        }
        UndoError::NothingToUndo => "Essa nota não tem nada para desfazer.".into(),
        UndoError::Blocked { .. } => "Não dá para desfazer: um item dessa nota já foi substituído ou concluído por outra nota. Desfaça primeiro a nota mais nova.".into(),
        UndoError::Store(e) => store(e),
    }
}
pub fn name(e: &NameError, name_given: &str) -> String {
    match e {
        NameError::Empty => {
            "O nome do projeto está vazio. Escreva um nome, por exemplo `ibid project add notas`."
                .into()
        }
        NameError::Reserved => format!(
            "«{name_given}» é um nome reservado para as notas sem projeto. Escolha outro nome."
        ),
        NameError::Taken => format!("O projeto «{name_given}» já existe. Escolha outro nome."),
        NameError::Store(e) => store(e),
    }
}
pub fn unknown_project(name: &str) -> String {
    format!("Não existe o projeto «{name}». Crie com `ibid project add {name}`.")
}
pub fn prefix_not_found(what: &str, prefix: &str) -> String {
    format!("Não encontrei {what} que comece com «{prefix}». Confira o código e tente de novo.")
}
pub fn prefix_ambiguous(what: &str, prefix: &str) -> String {
    format!("Mais de uma {what} começa com «{prefix}». Escreva mais caracteres do código.")
}
pub const ALREADY_ORGANIZED: &str = "Essa nota já foi organizada; não há o que tentar de novo.";
pub const EMPTY_NOTE: &str = "A nota está vazia. Escreva um texto ou passe uma imagem com --image.";
pub fn bad_image(path: &str, why: &str) -> String {
    format!(
        "Não consegui usar a imagem «{path}»: {why}. Use um arquivo png, jpg, gif ou webp que exista."
    )
}
pub fn unknown_provider(name: &str) -> String {
    format!("Não conheço o provedor «{name}». Os nomes são: claude, opencode, cursor.")
}
pub fn refused_provider(name: &str, reason: &str) -> String {
    format!("Não dá para usar {name}: {reason}. Use `claude`.")
}
pub fn unknown_model(model: &str, provider: &str, valid: &[String]) -> String {
    format!(
        "O modelo «{model}» não existe para {provider}. Escolha um destes: {}.",
        valid.join(", ")
    )
}
pub fn db_path() -> String {
    "Não consegui decidir onde guardar o banco. Defina IBID_DB com o caminho do arquivo.".into()
}
pub fn db_open(path: &str, e: &StoreError) -> String {
    format!("Não consegui abrir o banco em «{path}»: {}", store(e))
}
