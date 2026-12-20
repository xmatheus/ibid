//! Pure assembly of the prompt sent to the model.

use crate::host::{HostItem, HostItemKind, HostState};
use crate::model::Claim;
use chrono::{Datelike, NaiveDate, Weekday};
use std::fmt::Write;

/// Guidance the person can replace (`default_prompt` in settings): how to break up the note,
/// language, when to ask.
pub const DEFAULT_GUIDANCE: &str = r#"Você estrutura notas pessoais. Leia a mensagem do usuário e devolva afirmações organizadas.

1. Quebre a mensagem em itens que se sustentam sozinhos: cada item deve fazer sentido lido fora da mensagem.
2. Escreva cada item no idioma da mensagem.
3. Se o item novo cobre menos projetos que o antigo que ele substituiria, pergunte.
4. Pergunte apenas quando errar custaria uma decisão válida escondida; caso contrário, `question` é null."#;

/// The response contract: it always comes after the guidance, even when that is replaced, because
/// without it the response cannot be read.
pub const CONTRACT: &str = r#"Regras fixas da resposta (valem sempre):
- Tipos permitidos: decision, task, question, fact, idea.
- Use apenas projetos da lista fornecida; se nenhum servir, use o projeto `inbox`. Nunca invente um projeto. Pessoas e tópicos podem ser novos. Em `entities`, `kind` também pode ser `issue` ou `pull_request`, com `name` exatamente como na lista "Issues e PRs" (`dono/repo#número`); só da lista.
- Os itens novos têm rótulos c1, c2, … As candidatas existentes aparecem como k1…kN, exatamente como listadas.
- Relações: marque `supersedes` só quando o item novo torna o antigo falso; `concludes` só para tarefa ou dúvida resolvida; na dúvida use `relates`. O campo `from` é sempre um rótulo novo (c1, c2, …); `to` é uma candidata (k1…kN) ou outro rótulo novo.
- Converta datas relativas ("sexta", "amanhã") em datas absolutas usando a data de hoje e coloque-as em `due` no formato AAAA-MM-DD, ou null quando não houver data.
- Responda somente com o JSON abaixo, sem texto extra.

Seções que acompanham este prompt:
- "Candidatas": itens já existentes, referenciados como k1…kN.
- "Mensagem": o texto que você deve quebrar em itens novos.
- "Pergunta feita" / "Resposta do usuário": a resposta resolve uma pergunta anterior; produza os itens que ficaram pendentes dela e não pergunte de novo.
- "Itens já gravados desta mensagem (não repita)": vêm junto com a resposta; já estão guardados, não os emita de novo.
- "Itens pendentes desta pergunta (reescreva com a resposta)": vêm junto com a resposta; emita cada um de novo, completo com a resposta, como item novo (c1, c2, …). Se houver itens pendentes, responda com pelo menos um.

Formato:
{"claims":[{"label":"c1","kind":"decision","text":"Banco: SQLite (Postgres era exagero)","entities":[{"kind":"project","name":"notas"},{"kind":"person","name":"João"}],"due":null,"needs_answer":false}],
 "relations":[{"kind":"supersedes","from":"c1","to":"k1"}],
 "question":null}
Em `entities`, kind é project, person ou topic; issue ou pull_request só para itens da lista "Issues e PRs". Quando perguntar, `question` é {"text":"…","options":["…","…"]} e `needs_answer` é true no item que depende da resposta; sem pergunta, `needs_answer` é sempre false."#;

/// The JSON schema of the response, for CLIs that accept it (`claude --json-schema`); a single
/// line, it goes in one argument. Format restrictions (`pattern`, `minLength`) live only here; the
/// core validates again on reading.
pub const RESPONSE_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["claims","relations","question"],"properties":{"claims":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["label","kind","text","entities","due","needs_answer"],"properties":{"label":{"type":"string","pattern":"^c[0-9]+$"},"kind":{"type":"string","enum":["decision","task","fact","question","idea"]},"text":{"type":"string","minLength":1},"entities":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["kind","name"],"properties":{"kind":{"type":"string","enum":["project","person","topic","issue","pull_request"]},"name":{"type":"string","minLength":1}}}},"due":{"type":["string","null"],"pattern":"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"},"needs_answer":{"type":"boolean"}}}},"relations":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["kind","from","to"],"properties":{"kind":{"type":"string","enum":["supersedes","concludes","relates"]},"from":{"type":"string"},"to":{"type":"string"}}}},"question":{"anyOf":[{"type":"null"},{"type":"object","additionalProperties":false,"required":["text","options"],"properties":{"text":{"type":"string","minLength":1},"options":{"type":"array","items":{"type":"string"}}}}]}}}"#;

const FOLLOW_UP_STORED: &str = "Itens já gravados desta mensagem (não repita)";
const FOLLOW_UP_PENDING: &str = "Itens pendentes desta pergunta (reescreva com a resposta)";

fn kind_word(c: &Claim) -> String {
    serde_json::to_value(c.kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn one_line(c: &Claim) -> String {
    c.text.replace(['\n', '\r'], " ")
}

pub struct PromptInput<'a> {
    /// The guidance: the built-in or the person's. The `CONTRACT` always comes after.
    pub guidance: &'a str,
    pub project_prompts: &'a [(&'a str, &'a str)],
    pub projects: &'a [&'a str],
    pub people: &'a [&'a str],
    /// Issues and PRs the model may mention (section omitted when empty).
    pub host_items: &'a [HostItem],
    pub candidates: &'a [(&'a Claim, Vec<&'a str>)],
    pub message: &'a str,
    pub answer: Option<(&'a str, &'a str)>,
    /// Only with `answer`: current items of the message (do not repeat) and the question's pending
    /// ones.
    pub stored: &'a [&'a Claim],
    pub pending: &'a [&'a Claim],
    pub today: NaiveDate,
}

pub fn build_prompt(input: &PromptInput) -> String {
    let mut out = format!("{}\n\n{CONTRACT}", input.guidance);
    for (project, complement) in input.project_prompts {
        let _ = write!(out, "\n\nProjeto {project}: {complement}");
    }
    let weekday = match input.today.weekday() {
        Weekday::Mon => "segunda-feira",
        Weekday::Tue => "terça-feira",
        Weekday::Wed => "quarta-feira",
        Weekday::Thu => "quinta-feira",
        Weekday::Fri => "sexta-feira",
        Weekday::Sat => "sábado",
        Weekday::Sun => "domingo",
    };
    let _ = write!(out, "\n\nHoje: {} ({weekday})", input.today);
    let _ = write!(out, "\nProjetos: {}", input.projects.join(", "));
    let _ = write!(out, "\nPessoas: {}", input.people.join(", "));
    if !input.host_items.is_empty() {
        out.push_str("\n\nIssues e PRs:");
    }
    for i in input.host_items {
        let state = match (i.kind, i.state) {
            (HostItemKind::Issue, HostState::Open) => "aberta",
            (HostItemKind::Issue, _) => "fechada",
            (HostItemKind::PullRequest, HostState::Open) => "aberto",
            (HostItemKind::PullRequest, HostState::Closed) => "fechado",
            (HostItemKind::PullRequest, HostState::Merged) => "entrou",
        };
        let kind = match i.kind {
            HostItemKind::Issue => "issue",
            HostItemKind::PullRequest => "pull_request",
        };
        let title = i.title.replace(['\n', '\r'], " ");
        let _ = write!(out, "\n{} [{kind}, {state}] {title}", i.at);
    }
    out.push_str("\n\nCandidatas:");
    for (i, (claim, names)) in input.candidates.iter().enumerate() {
        let kind = kind_word(claim);
        let names = if names.is_empty() {
            String::new()
        } else {
            format!(" ({})", names.join(", "))
        };
        let _ = write!(out, "\nk{} [{kind}]{names} {}", i + 1, one_line(claim));
    }
    let _ = write!(out, "\n\nMensagem:\n{}", input.message);
    if let Some((question, answer)) = input.answer {
        for (title, list) in [
            (FOLLOW_UP_STORED, input.stored),
            (FOLLOW_UP_PENDING, input.pending),
        ] {
            let _ = write!(out, "\n\n{title}:");
            if list.is_empty() {
                out.push_str("\n(nenhum)");
            }
            for c in list {
                let _ = write!(out, "\n- [{}] {}", kind_word(c), one_line(c));
            }
        }
        let _ = write!(
            out,
            "\n\nPergunta feita: {question}\nResposta do usuário: {answer}"
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ClaimId, DeviceId, MessageId};
    use crate::model::{Author, ClaimKind};
    use chrono::{DateTime, Utc};

    fn claim(text: &str) -> Claim {
        let at: DateTime<Utc> = DateTime::parse_from_rfc3339("2026-12-01T10:00:00Z")
            .unwrap()
            .to_utc();
        Claim {
            id: ClaimId::new(at),
            device: DeviceId::new(at),
            message: MessageId::new(at),
            kind: ClaimKind::Decision,
            text: text.into(),
            entities: vec![],
            created_at: at,
            due: None,
            author: Author::User,
            pending_on: None,
        }
    }

    fn input<'a>(
        candidates: &'a [(&'a Claim, Vec<&'a str>)],
        message: &'a str,
        answer: Option<(&'a str, &'a str)>,
    ) -> PromptInput<'a> {
        PromptInput {
            guidance: DEFAULT_GUIDANCE,
            project_prompts: &[("notas", "Notas é o app de captura; prefira português.")],
            projects: &["notas", "api"],
            people: &["João"],
            host_items: &[],
            candidates,
            message,
            answer,
            stored: &[],
            pending: &[],
            today: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
        }
    }

    #[test]
    fn prompt_has_weekday_candidates_and_message() {
        let c = claim("Banco: Postgres");
        let cands = [(&c, vec!["notas"])];
        let p = build_prompt(&input(
            &cands,
            "Trocar o banco para SQLite, não é só teste",
            None,
        ));
        assert!(p.contains("2026-12-18 (sexta-feira)"));
        assert!(p.contains("k1 [decision] (notas) Banco: Postgres"));
        assert!(p.contains("Trocar o banco para SQLite, não é só teste"));
    }

    #[test]
    fn prompt_includes_project_complement_and_answer() {
        let p = build_prompt(&input(
            &[],
            "Mudar o prazo",
            Some(("Em qual projeto?", "muda só em api")),
        ));
        assert!(p.contains("Notas é o app de captura; prefira português."));
        assert!(p.contains("Resposta do usuário: muda só em api"));
    }

    #[test]
    fn contract_example_parses() {
        let start = CONTRACT.find("Formato:\n").unwrap() + "Formato:\n".len();
        let end = CONTRACT.find("\nEm `entities`").unwrap();
        let example = &CONTRACT[start..end];
        assert!(
            crate::response::parse_response(
                example,
                1,
                &crate::response::Known {
                    projects: &["notas"],
                    host_items: &[],
                },
            )
            .is_ok()
        );
    }

    #[test]
    fn custom_guidance_keeps_the_contract() {
        let custom = "Organize do meu jeito; não é só listar.";
        let base = input(&[], "migração adiada", None);
        let p = build_prompt(&PromptInput {
            guidance: custom,
            ..base
        });
        assert!(p.starts_with(&format!("{custom}\n\n{CONTRACT}\n\n")), "{p}");
        assert!(!p.contains(DEFAULT_GUIDANCE));
        let p = build_prompt(&input(&[], "migração adiada", None));
        assert!(
            p.starts_with(&format!("{DEFAULT_GUIDANCE}\n\n{CONTRACT}\n\n")),
            "{p}"
        );
    }

    #[test]
    fn follow_up_lists_stored_and_pending_items_before_the_answer() {
        let fact = claim("A reunião mudou de dia");
        let task = claim("Remarcar a\napresentação");
        let stored = [&fact];
        let pending = [&task];
        let p = build_prompt(&PromptInput {
            stored: &stored,
            pending: &pending,
            ..input(&[], "x", Some(("Qual?", "a da migração")))
        });
        assert!(
            p.ends_with(
                "\n\nItens já gravados desta mensagem (não repita):\n- [decision] A reunião mudou de dia\n\nItens pendentes desta pergunta (reescreva com a resposta):\n- [decision] Remarcar a apresentação\n\nPergunta feita: Qual?\nResposta do usuário: a da migração"
            ),
            "{p}"
        );
        let none = build_prompt(&input(&[], "x", Some(("Qual?", "isso"))));
        assert!(none.contains("(não repita):\n(nenhum)\n\n"), "{none}");
        // First structuring: without these sections.
        let first = build_prompt(&PromptInput {
            stored: &stored,
            ..input(&[], "x", None)
        });
        assert!(!first.contains("(não repita):\n"), "{first}");
    }

    #[test]
    fn newlines_in_candidate_text_become_spaces() {
        let c = claim("linha um\nlinha dois");
        let cands = [(&c, vec![])];
        let p = build_prompt(&input(&cands, "x", None));
        assert!(p.contains("k1 [decision] linha um linha dois"));
    }

    #[test]
    fn message_is_never_truncated() {
        let long = "ação ".repeat(40_000);
        assert!(long.len() >= 200_000);
        let p = build_prompt(&input(&[], &long, None));
        assert!(p.contains(&long));
    }

    fn host_item(at: &str, kind: HostItemKind, state: HostState, title: &str) -> HostItem {
        HostItem {
            at: at.parse().unwrap(),
            kind,
            title: title.into(),
            state,
            url: String::new(),
            updated_at: DateTime::UNIX_EPOCH,
            closed_at: None,
        }
    }

    #[test]
    fn lists_host_items_one_per_line() {
        use HostItemKind::{Issue, PullRequest};
        use HostState::{Closed, Merged, Open};
        let items = [
            host_item(
                "acme/site#12",
                Issue,
                Open,
                "Migração do banco não é só cópia",
            ),
            host_item("acme/site#13", Issue, Closed, "Ação de deploy"),
            host_item(
                "acme/api-de-notas#3",
                PullRequest,
                Open,
                "Revisão\nem duas linhas",
            ),
            host_item("acme/api-de-notas#4", PullRequest, Closed, "Rascunho"),
            host_item("acme/api-de-notas#5", PullRequest, Merged, "Migração"),
        ];
        let p = build_prompt(&PromptInput {
            host_items: &items,
            ..input(&[], "fechamos a #12", None)
        });
        assert!(
            p.contains(
                "\nPessoas: João\n\nIssues e PRs:\n\
                 acme/site#12 [issue, aberta] Migração do banco não é só cópia\n\
                 acme/site#13 [issue, fechada] Ação de deploy\n\
                 acme/api-de-notas#3 [pull_request, aberto] Revisão em duas linhas\n\
                 acme/api-de-notas#4 [pull_request, fechado] Rascunho\n\
                 acme/api-de-notas#5 [pull_request, entrou] Migração\n\nCandidatas:"
            ),
            "{p}"
        );
    }

    #[test]
    fn no_section_without_items() {
        let p = build_prompt(&input(&[], "fechamos a #12", None));
        assert!(!p.contains("Issues e PRs:"), "{p}");
        assert!(p.contains("\nPessoas: João\n\nCandidatas:"), "{p}");
    }

    #[test]
    fn contract_names_every_entity_kind_once() {
        let closing = CONTRACT
            .lines()
            .find(|l| l.starts_with("Em `entities`, kind é"))
            .unwrap();
        assert!(
            closing.contains("issue") && closing.contains("pull_request"),
            "{closing}"
        );
        assert!(!CONTRACT.contains("não são entidades"), "{CONTRACT}");
        assert!(!CONTRACT.contains("Issues e PRs não"), "{CONTRACT}");
    }

    fn schema() -> serde_json::Value {
        serde_json::from_str(RESPONSE_SCHEMA).unwrap()
    }

    fn enum_of(v: &serde_json::Value) -> Vec<String> {
        let mut e: Vec<String> = v["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect();
        e.sort();
        e
    }

    fn serde_names<T: serde::Serialize>(all: &[T]) -> Vec<String> {
        let mut n: Vec<String> = all
            .iter()
            .map(|k| {
                serde_json::to_value(k)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        n.sort();
        n
    }

    #[test]
    fn schema_is_one_line_json() {
        assert!(!RESPONSE_SCHEMA.contains('\n'));
        assert!(schema()["properties"]["claims"].is_object());
    }

    #[test]
    fn schema_kinds_are_exactly_the_serde_names() {
        use crate::model::{ClaimKind as C, EntityKind as E, RelationKind as R};
        // `match` without a wildcard: a new variant breaks the build here and forces updating the
        // lists.
        let _ = |c: C, r: R, e: E| {
            (
                match c {
                    C::Decision | C::Task | C::Question | C::Fact | C::Idea => (),
                },
                match r {
                    R::Supersedes | R::Concludes | R::Relates => (),
                },
                match e {
                    E::Project | E::Issue | E::PullRequest | E::Person | E::Topic => (),
                },
            )
        };
        let s = schema();
        let claim = &s["properties"]["claims"]["items"]["properties"];
        assert_eq!(
            enum_of(&claim["kind"]),
            serde_names(&[C::Decision, C::Task, C::Question, C::Fact, C::Idea])
        );
        assert_eq!(
            enum_of(&claim["entities"]["items"]["properties"]["kind"]),
            serde_names(&[E::Project, E::Issue, E::PullRequest, E::Person, E::Topic])
        );
        assert_eq!(
            enum_of(&s["properties"]["relations"]["items"]["properties"]["kind"]),
            serde_names(&[R::Supersedes, R::Concludes, R::Relates])
        );
    }

    /// Every schema object is closed and has all its fields required.
    fn check_closed(v: &serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => {
                if let Some(props) = m.get("properties") {
                    assert_eq!(m["additionalProperties"], false, "{v}");
                    let mut p: Vec<_> = props.as_object().unwrap().keys().cloned().collect();
                    let mut r: Vec<String> = m["required"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|s| s.as_str().unwrap().to_string())
                        .collect();
                    p.sort();
                    r.sort();
                    assert_eq!(p, r);
                }
                m.values().for_each(check_closed);
            }
            serde_json::Value::Array(a) => a.iter().for_each(check_closed),
            _ => {}
        }
    }

    #[test]
    fn schema_constrains_labels_dates_and_texts() {
        let s = schema();
        let claim = &s["properties"]["claims"]["items"]["properties"];
        assert_eq!(claim["label"]["pattern"], "^c[0-9]+$");
        assert_eq!(claim["due"]["pattern"], "^[0-9]{4}-[0-9]{2}-[0-9]{2}$");
        assert_eq!(claim["due"]["type"], serde_json::json!(["string", "null"]));
        assert_eq!(claim["text"]["minLength"], 1);
        assert_eq!(
            claim["entities"]["items"]["properties"]["name"]["minLength"],
            1
        );
        let question = &s["properties"]["question"]["anyOf"][1]["properties"];
        assert_eq!(question["text"]["minLength"], 1);
    }

    #[test]
    fn schema_objects_are_closed_with_all_fields_required() {
        check_closed(&schema());
    }

    #[test]
    fn contract_example_uses_only_keys_the_schema_declares() {
        let start = CONTRACT.find("Formato:\n").unwrap() + "Formato:\n".len();
        let end = CONTRACT.find("\nEm `entities`").unwrap();
        let example: serde_json::Value = serde_json::from_str(&CONTRACT[start..end]).unwrap();
        fn keys_ok(value: &serde_json::Value, schema: &serde_json::Value) {
            match value {
                serde_json::Value::Object(m) => {
                    let props = schema["properties"].as_object().expect("objeto no esquema");
                    for (k, v) in m {
                        let sub = props
                            .get(k)
                            .unwrap_or_else(|| panic!("key outside the schema: {k}"));
                        keys_ok(v, sub);
                    }
                }
                serde_json::Value::Array(a) => a.iter().for_each(|x| keys_ok(x, &schema["items"])),
                _ => {}
            }
        }
        keys_ok(&example, &schema());
    }
}
