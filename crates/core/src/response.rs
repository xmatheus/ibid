//! Leitura e validação pura da resposta JSON do modelo.

use crate::model::{ClaimKind, EntityKind, RelationKind};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub claims: Vec<DraftClaim>,
    pub relations: Vec<DraftRelation>,
    pub question: Option<DraftQuestion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftClaim {
    pub label: String,
    pub kind: ClaimKind,
    pub text: String,
    pub entities: Vec<DraftEntity>,
    pub due: Option<NaiveDate>,
    pub needs_answer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftEntity {
    pub kind: EntityKind,
    pub name: String,
}

/// "c2" (afirmação nova) ou "k3" (candidata, índice 0-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftTarget {
    New(String),
    Candidate(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRelation {
    pub kind: RelationKind,
    pub from: String,
    pub to: DraftTarget,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftQuestion {
    pub text: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ResponseError {
    #[error("not json")]
    NotJson,
    #[error("unknown kind: {0}")]
    UnknownKind(String),
    #[error("duplicate label: {0}")]
    DuplicateLabel(String),
    #[error("unknown label: {0}")]
    UnknownLabel(String),
    #[error("candidate out of range: {0}")]
    CandidateOutOfRange(usize),
    #[error("relation from a claim to itself: {0}")]
    SelfRelation(String),
    #[error("empty text in {0}")]
    EmptyText(String),
    #[error("unknown project: {0}")]
    UnknownProject(String),
    #[error("needs_answer without a question")]
    NeedsAnswerWithoutQuestion,
    #[error("empty response")]
    Empty,
}

// Campos extras são ignorados (sem deny_unknown_fields).
#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    claims: Vec<RawClaim>,
    #[serde(default)]
    relations: Vec<RawRelation>,
    #[serde(default)]
    question: Option<RawQuestion>,
}

#[derive(Deserialize)]
struct RawClaim {
    label: String,
    kind: String,
    text: String,
    #[serde(default)]
    entities: Vec<RawEntity>,
    #[serde(default)]
    due: Option<NaiveDate>,
    #[serde(default)]
    needs_answer: bool,
}

#[derive(Deserialize)]
struct RawEntity {
    kind: String,
    name: String,
}

#[derive(Deserialize)]
struct RawRelation {
    kind: String,
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct RawQuestion {
    text: String,
    #[serde(default)]
    options: Vec<String>,
}

/// Tenta cada `{` como início até um objeto JSON com "claims" ou "question" parsear;
/// tolera cerca de código, prosa (inclusive com chaves) e texto depois do objeto.
fn extract(raw: &str) -> Option<Raw> {
    raw.match_indices('{').find_map(|(i, _)| {
        let value = serde_json::Deserializer::from_str(&raw[i..])
            .into_iter::<Value>()
            .next()?
            .ok()?;
        let obj = value.as_object()?;
        if !obj.contains_key("claims") && !obj.contains_key("question") {
            return None;
        }
        serde_json::from_value(value).ok()
    })
}

fn parse_kind<T: for<'de> Deserialize<'de>>(s: &str) -> Result<T, ResponseError> {
    serde_json::from_value(Value::String(s.to_owned()))
        .map_err(|_| ResponseError::UnknownKind(s.to_owned()))
}

/// Erros são reportados na ordem do documento: afirmações, relações, pergunta;
/// o primeiro encontrado vence.
pub fn parse_response(
    raw: &str,
    candidate_count: usize,
    known_projects: &[&str],
) -> Result<Draft, ResponseError> {
    let parsed = extract(raw).ok_or(ResponseError::NotJson)?;
    if parsed.claims.is_empty() && parsed.question.is_none() {
        return Err(ResponseError::Empty);
    }

    let mut claims: Vec<DraftClaim> = Vec::new();
    for c in parsed.claims {
        if claims.iter().any(|d| d.label == c.label) {
            return Err(ResponseError::DuplicateLabel(c.label));
        }
        let kind = parse_kind(&c.kind)?;
        if c.text.trim().is_empty() {
            return Err(ResponseError::EmptyText(c.label));
        }
        if c.needs_answer && parsed.question.is_none() {
            return Err(ResponseError::NeedsAnswerWithoutQuestion);
        }
        let mut entities = Vec::new();
        for e in c.entities {
            let kind: EntityKind = parse_kind(&e.kind)?;
            if kind == EntityKind::Project
                && !known_projects
                    .iter()
                    .any(|p| p.to_lowercase() == e.name.to_lowercase())
            {
                return Err(ResponseError::UnknownProject(e.name));
            }
            entities.push(DraftEntity { kind, name: e.name });
        }
        claims.push(DraftClaim {
            label: c.label,
            kind,
            text: c.text,
            entities,
            due: c.due,
            needs_answer: c.needs_answer,
        });
    }

    let is_new = |l: &str| claims.iter().any(|c| c.label == l);
    let mut relations = Vec::new();
    for r in parsed.relations {
        let kind = parse_kind(&r.kind)?;
        if !is_new(&r.from) {
            return Err(ResponseError::UnknownLabel(r.from));
        }
        let to = match r.to.strip_prefix('k').and_then(|n| n.parse::<usize>().ok()) {
            Some(n) if (1..=candidate_count).contains(&n) => DraftTarget::Candidate(n - 1),
            Some(n) => return Err(ResponseError::CandidateOutOfRange(n)),
            None if r.to == r.from => return Err(ResponseError::SelfRelation(r.from)),
            None if is_new(&r.to) => DraftTarget::New(r.to),
            None => return Err(ResponseError::UnknownLabel(r.to)),
        };
        relations.push(DraftRelation {
            kind,
            from: r.from,
            to,
        });
    }

    let question = match parsed.question {
        Some(q) if q.text.trim().is_empty() => {
            return Err(ResponseError::EmptyText("question".to_owned()));
        }
        Some(q) => Some(DraftQuestion {
            text: q.text,
            options: q.options,
        }),
        None => None,
    };

    Ok(Draft {
        claims,
        relations,
        question,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECISION: &str = include_str!("../tests/fixtures/responses/ok_decision_supersedes.json");
    const TWO: &str = include_str!("../tests/fixtures/responses/ok_two_claims.json");
    const QUESTION: &str = include_str!("../tests/fixtures/responses/ok_question.json");
    const FENCED: &str = include_str!("../tests/fixtures/responses/ok_fenced.json");
    const UNKNOWN_KIND: &str = include_str!("../tests/fixtures/responses/bad_unknown_kind.json");
    const BAD_TARGET: &str = include_str!("../tests/fixtures/responses/bad_relation_target.json");
    const NOT_JSON: &str = include_str!("../tests/fixtures/responses/bad_not_json.json");
    const NEW_PROJECT: &str =
        include_str!("../tests/fixtures/responses/bad_model_creates_project.json");
    const EMPTY: &str = include_str!("../tests/fixtures/responses/bad_empty.json");

    const PROJECTS: &[&str] = &["notas", "Casa"];

    #[test]
    fn reads_decision_that_supersedes_a_candidate() {
        let d = parse_response(DECISION, 2, PROJECTS).unwrap();
        assert_eq!(d.claims[0].kind, ClaimKind::Decision);
        assert_eq!(d.relations[0].kind, RelationKind::Supersedes);
        assert_eq!(d.relations[0].to, DraftTarget::Candidate(0));
    }

    #[test]
    fn reads_two_claims_with_due_date() {
        let d = parse_response(TWO, 0, PROJECTS).unwrap();
        assert_eq!(d.claims.len(), 2);
        assert_eq!(d.claims[0].due, NaiveDate::from_ymd_opt(2026, 12, 25));
        assert_eq!(
            d.claims[0].entities[0],
            DraftEntity {
                kind: EntityKind::Person,
                name: "João".into()
            }
        );
    }

    #[test]
    fn reads_question_and_flags_dependent_claim() {
        let d = parse_response(QUESTION, 0, PROJECTS).unwrap();
        assert_eq!(d.question.unwrap().options.len(), 2);
        assert!(d.claims[1].needs_answer);
    }

    #[test]
    fn accepts_fenced_and_prefixed_json() {
        let d = parse_response(FENCED, 0, PROJECTS).unwrap();
        assert_eq!(d.claims[0].kind, ClaimKind::Idea);
    }

    #[test]
    fn accepts_prose_with_braces_before_the_object() {
        let raw = format!("Nota {{rascunho}} e {{ outra: coisa }}\n{DECISION}\nfim }}");
        assert!(parse_response(&raw, 1, PROJECTS).is_ok());
    }

    #[test]
    fn rejects_unknown_kind() {
        assert_eq!(
            parse_response(UNKNOWN_KIND, 0, PROJECTS),
            Err(ResponseError::UnknownKind("opinion".into()))
        );
    }

    #[test]
    fn rejects_relation_outside_candidates() {
        assert_eq!(
            parse_response(BAD_TARGET, 2, PROJECTS),
            Err(ResponseError::CandidateOutOfRange(5))
        );
        let selfrel = DECISION.replace("\"k1\"", "\"c1\"");
        assert_eq!(
            parse_response(&selfrel, 2, PROJECTS),
            Err(ResponseError::SelfRelation("c1".into()))
        );
    }

    #[test]
    fn rejects_project_the_user_never_created() {
        assert_eq!(
            parse_response(NEW_PROJECT, 0, PROJECTS),
            Err(ResponseError::UnknownProject("financeiro".into()))
        );
        // sem diferenciar maiúsculas
        assert!(parse_response(&NEW_PROJECT.replace("financeiro", "CASA"), 0, PROJECTS).is_ok());
    }

    #[test]
    fn rejects_prose_and_empty() {
        assert_eq!(
            parse_response(NOT_JSON, 0, PROJECTS),
            Err(ResponseError::NotJson)
        );
        assert_eq!(
            parse_response(EMPTY, 0, PROJECTS),
            Err(ResponseError::Empty)
        );
    }
}
