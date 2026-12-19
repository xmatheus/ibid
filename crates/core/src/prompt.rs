//! Montagem pura do prompt enviado ao modelo.

use crate::model::Claim;
use chrono::{Datelike, NaiveDate, Weekday};
use std::fmt::Write;

/// Orientações que a pessoa pode trocar (`default_prompt` nos ajustes): como quebrar a nota,
/// idioma, quando perguntar.
pub const DEFAULT_GUIDANCE: &str = r#"Você estrutura notas pessoais. Leia a mensagem do usuário e devolva afirmações organizadas.

1. Quebre a mensagem em itens que se sustentam sozinhos: cada item deve fazer sentido lido fora da mensagem.
2. Escreva cada item no idioma da mensagem.
3. Se o item novo cobre menos projetos que o antigo que ele substituiria, pergunte.
4. Pergunte apenas quando errar custaria uma decisão válida escondida; caso contrário, `question` é null."#;

/// O contrato da resposta: vai sempre depois das orientações, mesmo quando elas são trocadas,
/// porque sem ele a resposta não pode ser lida.
pub const CONTRACT: &str = r#"Regras fixas da resposta (valem sempre):
- Tipos permitidos: decision, task, question, fact, idea.
- Use apenas projetos da lista fornecida; se nenhum servir, use o projeto `inbox`. Nunca invente um projeto. Pessoas e tópicos podem ser novos. Issues e PRs não são entidades: não os emita.
- Os itens novos têm rótulos c1, c2, … As candidatas existentes aparecem como k1…kN, exatamente como listadas.
- Relações: marque `supersedes` só quando o item novo torna o antigo falso; `concludes` só para tarefa ou dúvida resolvida; na dúvida use `relates`. O campo `from` é sempre um rótulo novo (c1, c2, …); `to` é uma candidata (k1…kN) ou outro rótulo novo.
- Converta datas relativas ("sexta", "amanhã") em datas absolutas usando a data de hoje e coloque-as em `due` no formato AAAA-MM-DD, ou null quando não houver data.
- Responda somente com o JSON abaixo, sem texto extra.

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
    /// As orientações: as embutidas ou as da pessoa. O `CONTRACT` vem sempre depois.
    pub guidance: &'a str,
    pub project_prompts: &'a [(&'a str, &'a str)],
    pub projects: &'a [&'a str],
    pub people: &'a [&'a str],
    pub candidates: &'a [(&'a Claim, Vec<&'a str>)],
    pub message: &'a str,
    pub answer: Option<(&'a str, &'a str)>,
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
            guidance: DEFAULT_GUIDANCE,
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
    fn contract_example_parses() {
        let start = CONTRACT.find("Formato:\n").unwrap() + "Formato:\n".len();
        let end = CONTRACT.find("\nEm `entities`").unwrap();
        let example = &CONTRACT[start..end];
        assert!(crate::response::parse_response(example, 1, &["notas"]).is_ok());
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
