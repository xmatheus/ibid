//! O texto do painel do item (board `item/01`).

use chrono::{NaiveDate, NaiveDateTime};
use ibid_core::host::{HostItem, HostItemKind};
use ibid_core::model::ClaimKind;

use super::{Lang, T};

strings! {
    state_open: "aberta", "open";
    state_in_effect: "valendo", "in effect";
    completed_now: "Concluída agora", "Completed just now";
    close_panel: "Fechar o painel", "Close the panel";
    fact_project: "Projeto", "Project";
    fact_projects: "Projetos", "Projects";
    fact_person: "Pessoa", "Person";
    fact_people: "Pessoas", "People";
    fact_due: "Prazo", "Due";
    fact_cites: "Cita", "Cites";
    where_from: "De onde veio", "Where it came from";
    history: "Histórico", "History";
    see_in_chat: "Ver no chat", "See in chat";
    maybe_outdated: "Possivelmente vencido", "Possibly outdated";
    completed_by_the_note: "Concluída pela nota", "Completed by the note";
    completed_by_you_full: "Concluída por você.", "Completed by you.";
    you_undid: "Você desfez este item. A nota continua no chat.", "You undid this item. The note is still in the chat.";
    answer_in_chat_cap: "Responder no chat", "Answer in chat";
    step_written: "Nota escrita", "Note written";
    who_you: "você", "you";
    who_host: "lido do GitHub", "read from GitHub";
    act_complete: "Concluir", "Complete";
    act_unreplace: "Desfazer a troca", "Undo the replacement";
    act_reopen: "Desfazer a conclusão", "Undo the completion";
    earlier_back: "a anterior volta a valer", "the earlier one is back in effect";
    gone_in_8: "some em 8 s", "goes away in 8 s";
    not_completed: "Não concluída", "Not completed";
    store_item_open: "O banco de notas não respondeu. O item continua aberto.", "The notes database did not respond. The item is still open.";
    store_item_same: "O banco de notas não respondeu. O item continua como estava.", "The notes database did not respond. The item is as it was.";
    item_changed_panel: "O item mudou; o painel mostra como ele está agora.", "The item changed; the panel shows it as it is now.";
    hint_panel_follows: "o painel acompanha", "the panel follows";
    open_that_item: "Abrir esse item", "Open that item";
}

/// O fim do particípio no gênero do tipo: só "fato" é masculino.
fn g(k: ClaimKind) -> &'static str {
    if k == ClaimKind::Fact { "o" } else { "a" }
}

impl T {
    /// O nome do painel para o leitor de tela: «Painel do item: Tarefa».
    pub fn panel_label(&self, kind: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Painel do item: {kind}"),
            Lang::En => format!("Item panel: {kind}"),
        }
    }

    /// «Substituída em 18/12» / «Substituído em 18/12» (`date` já escrita).
    pub fn replaced_on(&self, k: ClaimKind, date: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Substituíd{} em {date}", g(k)),
            Lang::En => format!("Replaced on {date}"),
        }
    }

    /// «Desfeita em 14/12» / «Desfeito em 14/12».
    pub fn undone_tag(&self, k: ClaimKind, date: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Desfeit{} em {date}", g(k)),
            Lang::En => format!("Undone on {date}"),
        }
    }

    /// «era até 16/12» / «was due Dec 16»: o prazo de um item que não vale mais.
    pub fn was_due(&self, d: NaiveDate, today: NaiveDate) -> String {
        let date = self.date(d, today);
        match self.0 {
            Lang::Pt => format!("era até {date}"),
            Lang::En => format!("was due {date}"),
        }
    }

    /// « · 8 passos» / « · 8 steps», depois de «Histórico».
    pub fn steps_n(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{}{n} passos", self.meta_sep()),
            Lang::En => format!("{}{n} steps", self.meta_sep()),
        }
    }

    /// «PR 43: título» / «Issue 14: título»: uma issue ou PR que o item cita.
    pub fn cite(&self, item: &HostItem) -> String {
        let kind = match item.kind {
            HostItemKind::PullRequest => "PR",
            HostItemKind::Issue => "Issue",
        };
        format!("{kind} {}: {}", item.at.number, item.title)
    }

    /// «ontem às 19h02», «hoje às 19h02», «em 15/12 às 19h02».
    fn day_at(&self, at: NaiveDateTime, today: NaiveDate) -> String {
        let time = self.time(at.time());
        let d = at.date();
        match self.0 {
            Lang::Pt if d == today => format!("hoje às {time}"),
            Lang::Pt if today.pred_opt() == Some(d) => format!("ontem às {time}"),
            Lang::Pt => format!("em {} às {time}", self.date(d, today)),
            Lang::En if d == today => format!("today at {time}"),
            Lang::En if today.pred_opt() == Some(d) => format!("yesterday at {time}"),
            Lang::En => format!("on {} at {time}", self.date(d, today)),
        }
    }

    /// «O PR 43, citado aqui, foi mesclado ontem às 19h02.» (`at`: quando fechou, no fuso).
    pub fn cited_closed(&self, item: &HostItem, at: NaiveDateTime, today: NaiveDate) -> String {
        let n = item.at.number;
        let when = self.day_at(at, today);
        let merged = item.state == ibid_core::host::HostState::Merged;
        match (self.0, item.kind, merged) {
            (Lang::Pt, HostItemKind::PullRequest, true) => {
                format!("O PR {n}, citado aqui, foi mesclado {when}.")
            }
            (Lang::Pt, HostItemKind::PullRequest, false) => {
                format!("O PR {n}, citado aqui, foi fechado {when}.")
            }
            (Lang::Pt, HostItemKind::Issue, _) => {
                format!("A issue {n}, citada aqui, foi fechada {when}.")
            }
            (Lang::En, HostItemKind::PullRequest, true) => {
                format!("PR {n}, cited here, was merged {when}.")
            }
            (Lang::En, HostItemKind::PullRequest, false) => {
                format!("PR {n}, cited here, was closed {when}.")
            }
            (Lang::En, HostItemKind::Issue, _) => {
                format!("Issue {n}, cited here, was closed {when}.")
            }
        }
    }

    /// «Não vale mais. No lugar dela:» (dele, num fato).
    pub fn not_in_effect_instead(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Não vale mais. No lugar del{}:", g(k)),
            Lang::En => "No longer in effect. In its place:".into(),
        }
    }

    /// «Espera sua resposta: "…"».
    pub fn waits_answer(&self, question: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Espera sua resposta: \"{question}\""),
            Lang::En => format!("Waiting for your answer: \"{question}\""),
        }
    }

    /// Quando a nota foi escrita: «Hoje, 13h58», «Ontem, 09h12», «Qui 11/12, 10h05».
    pub fn sent_on(&self, at: NaiveDateTime, today: NaiveDate) -> String {
        let d = at.date();
        let day = if d == today {
            self.today().to_owned()
        } else if today.pred_opt() == Some(d) {
            self.yesterday().to_owned()
        } else {
            format!("{} {}", self.weekday(d), self.date(d, today))
        };
        format!("{day}, {}", self.time(at.time()))
    }

    /// «Pergunta feita: "…"».
    pub fn step_asked(&self, q: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Pergunta feita: \"{q}\""),
            Lang::En => format!("Question asked: \"{q}\""),
        }
    }

    /// «Você respondeu "…"».
    pub fn step_answered(&self, a: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Você respondeu \"{a}\""),
            Lang::En => format!("You answered \"{a}\""),
        }
    }

    /// «Substituiu "…"».
    pub fn step_replaced(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Substituiu \"{text}\""),
            Lang::En => format!("Replaced \"{text}\""),
        }
    }

    /// «Substituída por "…"» (substituído, num fato).
    pub fn step_replaced_by(&self, k: ClaimKind, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Substituíd{} por \"{text}\"", g(k)),
            Lang::En => format!("Replaced by \"{text}\""),
        }
    }

    /// «Concluída pela nota "…"», ou à mão «Concluída por você».
    pub fn step_completed(&self, by_note: Option<&str>) -> String {
        match by_note {
            Some(text) => match self.0 {
                Lang::Pt => format!("Concluída pela nota \"{text}\""),
                Lang::En => format!("Completed by the note \"{text}\""),
            },
            None => match self.0 {
                Lang::Pt => format!("Concluída {}", self.completed_by_you()),
                Lang::En => format!("Completed {}", self.completed_by_you()),
            },
        }
    }

    /// O que voltou depois de desfeito o que tirava o item de vigor: a conclusão, a troca ou a
    /// mudança de projeto.
    pub fn step_reopened(&self, what: Reopened) -> &'static str {
        match (self.0, what) {
            (Lang::Pt, Reopened::Completion) => "Conclusão desfeita",
            (Lang::Pt, Reopened::Replacement) => "Troca desfeita",
            (Lang::Pt, Reopened::Move) => "Mudança de projeto desfeita",
            (Lang::En, Reopened::Completion) => "Completion undone",
            (Lang::En, Reopened::Replacement) => "Replacement undone",
            (Lang::En, Reopened::Move) => "Project move undone",
        }
    }

    /// «Desfeita» / «Desfeito».
    pub fn step_undone(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Desfeit{}", g(k)),
            Lang::En => "Undone".into(),
        }
    }

    /// «Refeita» / «Refeito».
    pub fn step_redone(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Refeit{}", g(k)),
            Lang::En => "Redone".into(),
        }
    }

    /// «Saiu de api; fica em notas»: uma mudança de projeto diz de onde saiu e onde o item
    /// ficou (todos os projetos dele depois da mudança).
    pub fn step_moved(&self, from: &str, stays: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Saiu de {from}; fica em {stays}"),
            Lang::En => format!("Left {from}; stays in {stays}"),
        }
    }

    /// Por que a ação não deu: outro item está no lugar. `concluded`: `None` quando não se sabe
    /// se substituiu ou concluiu; `text`: o item, quando a janela o conhece.
    pub fn blocked_by(&self, text: Option<&str>, concluded: Option<bool>) -> String {
        let who = match (self.0, text) {
            (_, Some(t)) => format!("\"{t}\""),
            (Lang::Pt, None) => "outro item".into(),
            (Lang::En, None) => "another item".into(),
        };
        match (self.0, concluded) {
            (Lang::Pt, Some(true)) => format!("porque {who} o concluiu"),
            (Lang::Pt, Some(false)) => format!("porque {who} o substituiu"),
            (Lang::Pt, None) => format!("porque {who} o substituiu ou concluiu"),
            (Lang::En, Some(true)) => format!("because {who} completed it"),
            (Lang::En, Some(false)) => format!("because {who} replaced it"),
            (Lang::En, None) => format!("because {who} replaced or completed it"),
        }
    }
}

/// O que um passo «desfeito» de uma relação tirou: a conclusão, a troca ou a mudança.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reopened {
    Completion,
    Replacement,
    Move,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_reads_as_in_board_item_01() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        let today = d(12, 19);
        assert_eq!(
            pt.replaced_on(ClaimKind::Decision, "18/12"),
            "Substituída em 18/12"
        );
        assert_eq!(
            pt.replaced_on(ClaimKind::Fact, "18/12"),
            "Substituído em 18/12"
        );
        assert_eq!(en.undone_tag(ClaimKind::Task, "Dec 14"), "Undone on Dec 14");
        assert_eq!(pt.undone_tag(ClaimKind::Task, "14/12"), "Desfeita em 14/12");
        assert_eq!(pt.was_due(d(12, 16), today), "era até 16/12");
        assert_eq!(en.was_due(d(12, 16), today), "was due Dec 16");
        assert_eq!(pt.steps_n(8), " · 8 passos");
        assert_eq!(
            pt.sent_on(d(12, 11).and_hms_opt(10, 5, 0).unwrap(), today),
            "Sex 11/12, 10h05"
        );
        assert_eq!(
            pt.sent_on(today.and_hms_opt(13, 58, 0).unwrap(), today),
            "Hoje, 13h58"
        );
        let mut pr = crate::sample::host_item(
            &format!("{}#43", crate::sample::REPO),
            HostItemKind::PullRequest,
            "Remove o Google Analytics",
        );
        pr.state = ibid_core::host::HostState::Merged;
        let at = d(12, 18).and_hms_opt(19, 2, 0).unwrap();
        assert_eq!(
            pt.cited_closed(&pr, at, today),
            "O PR 43, citado aqui, foi mesclado ontem às 19h02."
        );
        assert_eq!(
            en.cited_closed(&pr, at, today),
            "PR 43, cited here, was merged yesterday at 19:02."
        );
        assert_eq!(pt.cite(&pr), "PR 43: Remove o Google Analytics");
        assert_eq!(
            pt.not_in_effect_instead(ClaimKind::Decision),
            "Não vale mais. No lugar dela:"
        );
        assert_eq!(pt.step_completed(None), "Concluída por você");
        assert_eq!(
            pt.step_completed(Some("o login voltou")),
            "Concluída pela nota \"o login voltou\""
        );
        assert_eq!(pt.step_moved("api", "notas"), "Saiu de api; fica em notas");
        assert_eq!(
            pt.step_asked("muda onde?"),
            "Pergunta feita: \"muda onde?\""
        );
        assert_eq!(
            pt.blocked_by(Some("Banco: SQLite"), Some(false)),
            "porque \"Banco: SQLite\" o substituiu"
        );
        assert_eq!(
            en.blocked_by(None, None),
            "because another item replaced or completed it"
        );
    }
}
