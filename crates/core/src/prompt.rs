//! Montagem pura do prompt enviado ao modelo.

use crate::model::Claim;
use chrono::{Datelike, NaiveDate, Weekday};
use std::fmt::Write;

pub const DEFAULT_PROMPT: &str = r#"Você estrutura notas pessoais. Leia a mensagem do usuário e devolva afirmações organizadas.

1. Quebre a mensagem em itens que se sustentam sozinhos: cada item deve fazer sentido lido fora da mensagem.
2. Tipos permitidos: decision, task, question, fact, idea.
3. Escreva cada item no idioma da mensagem.
4. Use apenas projetos da lista fornecida; se nenhum servir, use o projeto `inbox`. Nunca invente um projeto. Pessoas e tópicos podem ser novos. Issues e PRs não são entidades: não os emita.
5. Os itens novos têm rótulos c1, c2, … As candidatas existentes aparecem como k1…kN, exatamente como listadas.
6. Relações: marque `supersedes` só quando o item novo torna o antigo falso; `concludes` só para tarefa ou dúvida resolvida; na dúvida use `relates`. O campo `from` é sempre um rótulo novo (c1, c2, …); `to` é uma candidata (k1…kN) ou outro rótulo novo.
7. Se o item novo cobre menos projetos que o antigo que ele substituiria, pergunte.
8. Pergunte apenas quando errar custaria uma decisão válida escondida; caso contrário, `question` é null.
9. Converta datas relativas ("sexta", "amanhã") em datas absolutas usando a data de hoje e coloque-as em `due` no formato AAAA-MM-DD, ou null quando não houver data.
10. Responda somente com o JSON abaixo, sem texto extra.

Seções que acompanham este prompt:
- "Candidatas": itens já existentes, referenciados como k1…kN.
- "Mensagem": o texto que você deve quebrar em itens novos.
- "Pergunta feita" / "Resposta do usuário": a resposta resolve uma pergunta anterior; produza os itens que ficaram pendentes dela e não pergunte de novo.

Formato:
{"claims":[{"label":"c1","kind":"decision","text":"Banco: SQLite (Postgres era exagero)","entities":[{"kind":"project","name":"notas"},{"kind":"person","name":"João"}],"due":null,"needs_answer":false}],
 "relations":[{"kind":"supersedes","from":"c1","to":"k1"}],
 "question":null}
Em `entities`, kind é project, person ou topic. Quando perguntar, `question` é {"text":"…","options":["…","…"]} e `needs_answer` é true no item que depende da resposta."#;

pub struct PromptInput<'a> {
    pub default_prompt: &'a str,
    pub project_prompts: &'a [(&'a str, &'a str)],
    pub projects: &'a [&'a str],
    pub people: &'a [&'a str],
    pub candidates: &'a [(&'a Claim, Vec<&'a str>)],
    pub message: &'a str,
    pub answer: Option<(&'a str, &'a str)>,
    pub today: NaiveDate,
}

pub fn build_prompt(input: &PromptInput) -> String {
    let mut out = String::from(input.default_prompt);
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
    out.push_str("\n\nCandidatas:");
    for (i, (claim, names)) in input.candidates.iter().enumerate() {
        let kind = serde_json::to_value(claim.kind).ok();
        let kind = kind.as_ref().and_then(|v| v.as_str()).unwrap_or_default();
        let names = if names.is_empty() {
            String::new()
        } else {
            format!(" ({})", names.join(", "))
        };
        let _ = write!(
            out,
            "\nk{} [{kind}]{names} {}",
            i + 1,
            claim.text.replace(['\n', '\r'], " ")
        );
    }
    let _ = write!(out, "\n\nMensagem:\n{}", input.message);
    if let Some((question, answer)) = input.answer {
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
            default_prompt: DEFAULT_PROMPT,
            project_prompts: &[("notas", "Notas é o app de captura; prefira português.")],
            projects: &["notas", "api"],
            people: &["João"],
            candidates,
            message,
            answer,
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
    fn default_prompt_example_parses() {
        let start = DEFAULT_PROMPT.find("Formato:\n").unwrap() + "Formato:\n".len();
        let end = DEFAULT_PROMPT.find("\nEm `entities`").unwrap();
        let example = &DEFAULT_PROMPT[start..end];
        assert!(crate::response::parse_response(example, 1, &["notas"]).is_ok());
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
}
