//! Pure reading and validation of the model's JSON response.

use crate::host::{HostItem, ItemRef};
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

/// "c2" (new claim) or "k3" (candidate, 0-based index).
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
}

/// An explicit `null` counts the same as an absent field.
fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

// Extra fields are ignored (no deny_unknown_fields).
#[derive(Deserialize)]
struct Raw {
    #[serde(default, deserialize_with = "null_default")]
    claims: Vec<RawClaim>,
    #[serde(default, deserialize_with = "null_default")]
    relations: Vec<RawRelation>,
    #[serde(default)]
    question: Option<RawQuestion>,
}

#[derive(Deserialize)]
struct RawClaim {
    label: String,
    kind: String,
    text: String,
    #[serde(default, deserialize_with = "null_default")]
    entities: Vec<RawEntity>,
    #[serde(default)]
    due: Option<NaiveDate>,
    #[serde(default, deserialize_with = "null_default")]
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
    #[serde(default, deserialize_with = "null_default")]
    options: Vec<String>,
}

/// Tries each `{` as a start; the first JSON object with "claims" or "question" wins (if it does
/// not meet the schema, it is `NotJson`, without falling into nested objects). Tolerates a code
/// fence, prose (even with braces) and text after the object.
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
        // An invalid `due` date also lands here: NotJson.
        Some(serde_json::from_value(value).ok())
    })?
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_kind<T: for<'de> Deserialize<'de>>(s: &str) -> Result<T, ResponseError> {
    serde_json::from_value(Value::String(s.to_owned()))
        .map_err(|_| ResponseError::UnknownKind(s.to_owned()))
}

/// No repeating an entity of the same kind and name (ignoring case), as the `Store` recognizes
/// them.
fn push_once(entities: &mut Vec<DraftEntity>, e: DraftEntity) {
    let same = |d: &DraftEntity| d.kind == e.kind && d.name.to_lowercase() == e.name.to_lowercase();
    if !entities.iter().any(same) {
        entities.push(e);
    }
}

/// What the model may mention: existing projects and issues/PRs from the list it received.
pub struct Known<'a> {
    pub projects: &'a [&'a str],
    pub host_items: &'a [HostItem],
}

/// Errors are reported in document order: claims, relations, question; the first one found wins.
/// The first object with "claims" or "question" is the one used.
pub fn parse_response(
    raw: &str,
    candidate_count: usize,
    known: &Known,
) -> Result<Draft, ResponseError> {
    let parsed = extract(raw).ok_or(ResponseError::NotJson)?;

    let mut claims: Vec<DraftClaim> = Vec::new();
    for c in parsed.claims {
        // New labels are `c` + digits; `k…` is reserved for candidates.
        let valid = c.label.strip_prefix('c').is_some_and(is_digits);
        if !valid {
            return Err(ResponseError::UnknownLabel(c.label));
        }
        if claims.iter().any(|d| d.label == c.label) {
            return Err(ResponseError::DuplicateLabel(c.label));
        }
        let kind = parse_kind(&c.kind)?;
        if c.text.trim().is_empty() {
            return Err(ResponseError::EmptyText(c.label));
        }
        let mut entities = Vec::new();
        for e in c.entities {
            let kind: EntityKind = parse_kind(&e.kind)?;
            // Issue or PR: only from the received list, with the kind and name from the cache;
            // outside it, discarded.
            if matches!(kind, EntityKind::Issue | EntityKind::PullRequest) {
                let at = e.name.trim().parse::<ItemRef>().ok();
                if let Some(item) = known.host_items.iter().find(|i| Some(&i.at) == at.as_ref()) {
                    push_once(
                        &mut entities,
                        DraftEntity {
                            kind: item.kind.entity_kind(),
                            name: item.at.to_string(),
                        },
                    );
                }
                continue;
            }
            let name = e.name.trim().to_owned();
            if name.is_empty() {
                return Err(ResponseError::EmptyText(c.label));
            }
            if kind == EntityKind::Project
                && !known
                    .projects
                    .iter()
                    .any(|p| p.trim().to_lowercase() == name.to_lowercase())
            {
                return Err(ResponseError::UnknownProject(name));
            }
            push_once(&mut entities, DraftEntity { kind, name });
        }
        claims.push(DraftClaim {
            label: c.label,
            kind,
            text: c.text,
            entities,
            due: c.due,
            // Without a question, nothing awaits an answer: `needs_answer` alone is read as false.
            needs_answer: c.needs_answer && parsed.question.is_some(),
        });
    }

    let is_new = |l: &str| claims.iter().any(|c| c.label == l);
    let mut relations = Vec::new();
    for r in parsed.relations {
        let kind = parse_kind(&r.kind)?;
        if !is_new(&r.from) {
            return Err(ResponseError::UnknownLabel(r.from));
        }
        // Candidate: `k` + digits, without leading zeros; overflow becomes usize::MAX.
        let candidate =
            r.to.strip_prefix('k')
                .filter(|n| is_digits(n) && (n.len() == 1 || !n.starts_with('0')))
                .map(|n| n.parse::<usize>().unwrap_or(usize::MAX));
        let to = match candidate {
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
    use crate::host::{HostItemKind, HostState};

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

    const UNKNOWN_ISSUE: &str =
        include_str!("../tests/fixtures/responses/issue_unknown_and_wrong_kind.json");
    const ISSUE: &str = include_str!("../tests/fixtures/responses/ok_issue_from_the_list.json");

    const PROJECTS: &Known = &Known {
        projects: &["notas", "Casa"],
        host_items: &[],
    };

    fn listed(at: &str, kind: HostItemKind) -> HostItem {
        HostItem {
            at: at.parse().unwrap(),
            kind,
            title: "Migração do banco não é só cópia".into(),
            state: HostState::Open,
            url: String::new(),
            updated_at: chrono::DateTime::UNIX_EPOCH,
            closed_at: None,
        }
    }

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
        let raw = format!("Nota {{rascunho}} {{\"a\":1}} e {{ outra: coisa }}\n{DECISION}\nfim }}");
        let d = parse_response(&raw, 1, PROJECTS).unwrap();
        assert_eq!(d.claims[0].label, "c1");
        assert_eq!(d.relations[0].to, DraftTarget::Candidate(0));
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
        // without distinguishing case
        assert!(parse_response(&NEW_PROJECT.replace("financeiro", "CASA"), 0, PROJECTS).is_ok());
    }

    #[test]
    fn rejects_prose_and_empty() {
        assert_eq!(
            parse_response(NOT_JSON, 0, PROJECTS),
            Err(ResponseError::NotJson)
        );
        // An empty list and no question is not an error: the note had no items.
        let draft = parse_response(EMPTY, 0, PROJECTS).unwrap();
        assert!(draft.claims.is_empty() && draft.question.is_none());
    }

    fn claim(label: &str, extra: &str) -> String {
        format!(r#"{{"label":"{label}","kind":"fact","text":"Ação não é só isso"{extra}}}"#)
    }

    #[test]
    fn needs_answer_without_a_question_is_read_as_false() {
        let raw = doc(&[claim("c1", r#","needs_answer":true"#)], "", "null");
        let known = Known {
            projects: &[],
            host_items: &[],
        };
        let d = parse_response(&raw, 0, &known).unwrap();
        assert_eq!(d.claims.len(), 1);
        assert!(!d.claims[0].needs_answer);
    }

    fn doc(claims: &[String], relations: &str, question: &str) -> String {
        format!(
            r#"{{"claims":[{}],"relations":[{relations}],"question":{question}}}"#,
            claims.join(",")
        )
    }

    fn rel(from: &str, to: &str) -> String {
        format!(r#"{{"kind":"relates","from":"{from}","to":"{to}"}}"#)
    }

    #[test]
    fn rejects_malformed_documents() {
        let c1 = claim("c1", "");
        let c2 = claim("c2", "");
        let q = r#"{"text":"Qual?","options":["a","b"]}"#;
        let cases: Vec<(String, ResponseError)> = vec![
            (
                doc(&[c1.clone(), c1.clone()], "", "null"),
                ResponseError::DuplicateLabel("c1".into()),
            ),
            (
                doc(&[claim("k1", ""), c1.clone()], &rel("c1", "k1"), "null"),
                ResponseError::UnknownLabel("k1".into()),
            ),
            (
                doc(&[claim("x", "")], "", "null"),
                ResponseError::UnknownLabel("x".into()),
            ),
            (
                doc(&[claim("c", "")], "", "null"),
                ResponseError::UnknownLabel("c".into()),
            ),
            (
                doc(&[c1.replace("Ação não é só isso", "  ")], "", "null"),
                ResponseError::EmptyText("c1".into()),
            ),
            (
                doc(
                    std::slice::from_ref(&c1),
                    "",
                    r#"{"text":" ","options":[]}"#,
                ),
                ResponseError::EmptyText("question".into()),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("c9", "c1"), "null"),
                ResponseError::UnknownLabel("c9".into()),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("c1", "c9"), "null"),
                ResponseError::UnknownLabel("c9".into()),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("c1", "k0"), "null"),
                ResponseError::CandidateOutOfRange(0),
            ),
            (
                doc(
                    std::slice::from_ref(&c1),
                    &rel("c1", "k99999999999999999999999"),
                    "null",
                ),
                ResponseError::CandidateOutOfRange(usize::MAX),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("c1", "k+1"), "null"),
                ResponseError::UnknownLabel("k+1".into()),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("c1", "k01"), "null"),
                ResponseError::UnknownLabel("k01".into()),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("k1", "k1"), "null"),
                ResponseError::UnknownLabel("k1".into()),
            ),
            (
                doc(std::slice::from_ref(&c1), &rel("c1", "c1"), "null"),
                ResponseError::SelfRelation("c1".into()),
            ),
            (
                doc(&[c1.clone(), c2.clone()], &rel("c1", "k7"), q),
                ResponseError::CandidateOutOfRange(7),
            ),
            // precedence: claims before relations before the question
            (
                doc(
                    &[claim("c1", ""), claim("c1", "")],
                    &rel("c1", "k7"),
                    r#"{"text":"","options":[]}"#,
                ),
                ResponseError::DuplicateLabel("c1".into()),
            ),
            (
                doc(
                    std::slice::from_ref(&c1),
                    &rel("c1", "k7"),
                    r#"{"text":"","options":[]}"#,
                ),
                ResponseError::CandidateOutOfRange(7),
            ),
            (
                doc(
                    &[claim("c1", r#","entities":[{"kind":"person","name":" "}]"#)],
                    "",
                    "null",
                ),
                ResponseError::EmptyText("c1".into()),
            ),
        ];
        for (raw, expected) in cases {
            assert_eq!(parse_response(&raw, 2, PROJECTS), Err(expected), "{raw}");
        }
    }

    #[test]
    fn ignores_extra_fields_and_treats_null_as_default() {
        let raw = r#"{"extra":1,"claims":[{"label":"c1","kind":"fact","text":"Ok","entities":null,"due":null,"needs_answer":null,"x":[]}],"relations":null,"question":{"text":"Qual?","options":null}}"#;
        let d = parse_response(raw, 0, PROJECTS).unwrap();
        assert!(d.claims[0].entities.is_empty() && !d.claims[0].needs_answer);
        assert!(d.relations.is_empty());
        assert!(d.question.unwrap().options.is_empty());
    }

    #[test]
    fn first_object_with_claims_wins_even_if_invalid() {
        let raw = r#"{"claims":[{"label":"c1","kind":"fact","text":"Ok","extra":{"claims":[],"question":{"text":"x"}}, "due":"não é data"}]}"#;
        assert_eq!(
            parse_response(raw, 0, PROJECTS),
            Err(ResponseError::NotJson)
        );
    }

    #[test]
    fn drops_issue_and_pull_request_entities_and_trims_names() {
        let raw = claim(
            "c1",
            r##","entities":[{"kind":"issue","name":"#12"},{"kind":"pull_request","name":"#3"},{"kind":"project","name":"  NOTAS "},{"kind":"topic","name":" migração "}]"##,
        );
        let d = parse_response(&doc(&[raw], "", "null"), 0, PROJECTS).unwrap();
        assert_eq!(
            d.claims[0].entities,
            vec![
                DraftEntity {
                    kind: EntityKind::Project,
                    name: "NOTAS".into()
                },
                DraftEntity {
                    kind: EntityKind::Topic,
                    name: "migração".into()
                },
            ]
        );
    }

    #[test]
    fn issue_from_the_list_becomes_an_entity() {
        let items = [listed("acme/site#12", HostItemKind::Issue)];
        let known = Known {
            host_items: &items,
            ..*PROJECTS
        };
        let d = parse_response(ISSUE, 0, &known).unwrap();
        assert_eq!(
            d.claims[0].entities[1],
            DraftEntity {
                kind: EntityKind::Issue,
                name: "acme/site#12".into()
            }
        );
    }

    #[test]
    fn unknown_issue_is_dropped_and_kind_comes_from_the_cache() {
        // Same numbers in another repository: matching only by number would pick the wrong item.
        let items = [
            listed("acme/site#12", HostItemKind::Issue),
            listed("acme/api-de-notas#7", HostItemKind::Issue),
            listed("acme/api-de-notas#99", HostItemKind::Issue),
            listed("acme/site#7", HostItemKind::PullRequest),
        ];
        let known = Known {
            host_items: &items,
            ..*PROJECTS
        };
        let d = parse_response(UNKNOWN_ISSUE, 0, &known).unwrap();
        assert_eq!(
            d.claims[0].entities,
            vec![
                DraftEntity {
                    kind: EntityKind::Project,
                    name: "notas".into()
                },
                DraftEntity {
                    kind: EntityKind::PullRequest,
                    name: "acme/site#7".into()
                },
            ]
        );
    }

    #[test]
    fn issue_name_matches_without_case() {
        let items = [listed("acme/site#12", HostItemKind::Issue)];
        let known = Known {
            host_items: &items,
            ..*PROJECTS
        };
        let raw = ISSUE.replace("acme/site#12", " ACME/Site#12 ");
        let d = parse_response(&raw, 0, &known).unwrap();
        // The name comes from the cache, in canonical form.
        assert_eq!(d.claims[0].entities[1].name, "acme/site#12");
        assert_eq!(d.claims[0].entities[1].kind, EntityKind::Issue);
    }

    #[test]
    fn same_item_cited_twice_is_one_entity() {
        let items = [listed("acme/site#7", HostItemKind::PullRequest)];
        let known = Known {
            host_items: &items,
            ..*PROJECTS
        };
        let raw = claim(
            "c1",
            r#","entities":[{"kind":"issue","name":"acme/site#7"},{"kind":"pull_request","name":"ACME/site#7"},{"kind":"topic","name":"migração"},{"kind":"topic","name":"Migração"}]"#,
        );
        let d = parse_response(&doc(&[raw], "", "null"), 0, &known).unwrap();
        assert_eq!(
            d.claims[0].entities,
            vec![
                DraftEntity {
                    kind: EntityKind::PullRequest,
                    name: "acme/site#7".into()
                },
                DraftEntity {
                    kind: EntityKind::Topic,
                    name: "migração".into()
                },
            ]
        );
    }
}
