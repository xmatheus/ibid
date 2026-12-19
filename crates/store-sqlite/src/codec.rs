//! Codificação das colunas, leitores de linha e erros internos.

use chrono::{DateTime, SecondsFormat, Utc};
use ibid_core::ids::{EntityId, MessageId, QuestionId};
use ibid_core::model::{Author, Entity, Question, RetractionTarget};
use ibid_core::ports::{SearchMode, StoreError};
use rusqlite::types::Type;
use rusqlite::{Row, ffi};
use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

/// Erro interno: deixa `?` converter erros do SQLite, de E/S e de JSON.
pub(crate) struct E(pub(crate) StoreError);

impl From<StoreError> for E {
    fn from(e: StoreError) -> Self {
        Self(e)
    }
}

impl From<rusqlite::Error> for E {
    /// Só as violações de restrição em que o esquema se apoia viram Conflict/NotFound.
    fn from(e: rusqlite::Error) -> Self {
        if let rusqlite::Error::SqliteFailure(f, _) = &e {
            match f.extended_code.get() {
                ffi::SQLITE_CONSTRAINT_PRIMARYKEY | ffi::SQLITE_CONSTRAINT_UNIQUE => {
                    return Self(StoreError::Conflict);
                }
                ffi::SQLITE_CONSTRAINT_FOREIGNKEY => return Self(StoreError::NotFound),
                _ => {}
            }
        }
        Self(backend(e.to_string()))
    }
}

impl From<serde_json::Error> for E {
    fn from(e: serde_json::Error) -> Self {
        Self(backend(e.to_string()))
    }
}

impl From<std::io::Error> for E {
    fn from(e: std::io::Error) -> Self {
        Self(backend(e.to_string()))
    }
}

pub(crate) type R<T> = Result<T, E>;

/// Instante com largura fixa: a ordem do texto é a ordem do tempo.
pub(crate) fn ts(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Nanos, true)
}

/// Enum como texto: palavra solta ("decision") ou JSON quando tem dados.
pub(crate) fn word<T: Serialize>(v: &T) -> R<String> {
    Ok(match serde_json::to_value(v)? {
        serde_json::Value::String(s) => s,
        other => other.to_string(),
    })
}

pub(crate) fn bad(i: usize, e: impl std::error::Error + Send + Sync + 'static) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(i, Type::Text, Box::new(e))
}

pub(crate) fn get_word<T: DeserializeOwned>(r: &Row, i: usize) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_str(&s)
        .or_else(|_| serde_json::from_value(serde_json::Value::String(s)))
        .map_err(|e| bad(i, e))
}

pub(crate) fn get_ts(r: &Row, i: usize) -> rusqlite::Result<DateTime<Utc>> {
    let s: String = r.get(i)?;
    DateTime::parse_from_rfc3339(&s)
        .map(|d| d.to_utc())
        .map_err(|e| bad(i, e))
}

/// Colunas i e i+1 (provedor, modelo); nulas = usuário.
pub(crate) fn get_author(r: &Row, i: usize) -> rusqlite::Result<Author> {
    Ok(match (r.get(i)?, r.get(i + 1)?) {
        (Some(provider), Some(model)) => Author::Model { provider, model },
        _ => Author::User,
    })
}

pub(crate) fn author(a: &Author) -> (Option<&str>, Option<&str>) {
    match a {
        Author::User => (None, None),
        Author::Model { provider, model } => (Some(provider), Some(model)),
    }
}

pub(crate) fn target(t: RetractionTarget) -> (&'static str, Uuid) {
    match t {
        RetractionTarget::Claim(id) => ("claim", id.0),
        RetractionTarget::Relation(id) => ("relation", id.0),
        RetractionTarget::Retraction(id) => ("retraction", id.0),
    }
}

/// `?1, ?2, ...`: a mesma lista pode aparecer duas vezes na consulta.
/// Ids por consulta: bem abaixo do limite de 32.766 parâmetros do SQLite.
pub(crate) const CHUNK: usize = 500;

/// Texto do erro com teto: uma mensagem do SQLite pode trazer a consulta inteira.
pub(crate) fn backend(mut text: String) -> StoreError {
    const MAX: usize = 500;
    if text.len() > MAX {
        let cut = (0..=MAX)
            .rev()
            .find(|&i| text.is_char_boundary(i))
            .unwrap_or(0);
        text.truncate(cut);
        text.push('…');
    }
    StoreError::Backend(text)
}

pub(crate) fn placeholders(n: usize) -> String {
    (1..=n)
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn entity_row(r: &Row) -> rusqlite::Result<Entity> {
    Ok(Entity {
        id: EntityId(r.get(0)?),
        kind: get_word(r, 1)?,
        name: r.get(2)?,
    })
}

pub(crate) fn question_row(r: &Row) -> rusqlite::Result<Question> {
    let options: String = r.get(3)?;
    Ok(Question {
        id: QuestionId(r.get(0)?),
        message: MessageId(r.get(1)?),
        text: r.get(2)?,
        options: serde_json::from_str(&options).map_err(|e| bad(3, e))?,
    })
}

/// Palavras de letras e dígitos, cada uma como prefixo entre aspas, unidas por OR (`Any`) ou
/// AND (`All`). Nunca passa texto do usuário cru ao MATCH. None se não há palavra.
pub(crate) fn match_expr(query: &str, mode: SearchMode) -> Option<String> {
    let terms: Vec<String> = query
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    let join = match mode {
        SearchMode::Any => " OR ",
        SearchMode::All => " AND ",
    };
    (!terms.is_empty()).then(|| terms.join(join))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_text_is_capped_on_a_char_boundary() {
        let StoreError::Backend(t) = backend("ação ".repeat(10_000)) else {
            panic!()
        };
        assert!(t.len() <= 503 && t.ends_with('…'));
        assert_eq!(backend("curto".into()), StoreError::Backend("curto".into()));
    }
}
