//! O texto da página de um projeto.

use chrono::{NaiveDate, NaiveDateTime};
use ibid_core::model::ClaimKind;

use super::{Lang, T};

strings! {
    no_items_title: "Nenhum item ainda", "No items yet";
    no_items_inbox: "As notas que o ibid não soube em que projeto guardar aparecem aqui.", "Notes that ibid could not place in a project appear here.";
    project_gone: "Este projeto não existe mais.", "This project no longer exists.";
    stream_label: "Mensagens", "Messages";
    host_title: "Issues e PRs abertos", "Open issues and PRs";
    hide_past: "Esconder", "Hide";
    past_head: "Não valem mais", "No longer in effect";
    show_less: "Mostrar menos", "Show less";
    pending_tag: "Pendente", "Pending";
    pending_why: "espera sua resposta a uma pergunta", "waiting for your answer to a question";
    answer_in_chat: "responder no chat", "answer in chat";
    completed_by_you: "por você", "by you";
    completed_tag: "Concluída", "Completed";
    see_in_chat_lc: "ver no chat", "see in chat";
    see: "ver", "see";
    not_read_yet: "ainda não lidos", "not read yet";
    reading_host: "lendo do GitHub", "reading from GitHub";
    reading_host_body: "Aparecem aqui quando a leitura terminar. Dá para escrever enquanto isso.", "They appear here when the reading ends. Writing works meanwhile.";
    note_is_saved: "a nota está guardada", "the note is saved";
    no_one: "sem responsável", "no one assigned";
    today_lc: "hoje", "today";
    up_down: "↑ ↓", "↑ ↓";
    ctrl_enter: "Ctrl ↵", "Ctrl ↵";
    hint_walk: "andar pelos itens", "move through items";
    hint_open: "abrir", "open";
    hint_citing: "itens que citam", "items that cite it";
    hint_browser: "abrir no navegador", "open in the browser";
    page_rows: "Itens do projeto", "Project items";
}

/// O tipo no plural, em minúsculas: "decisões", "fatos" / "decisions".
fn kinds(lang: Lang, k: ClaimKind) -> &'static str {
    match (lang, k) {
        (Lang::Pt, ClaimKind::Decision) => "decisões",
        (Lang::Pt, ClaimKind::Task) => "tarefas",
        (Lang::Pt, ClaimKind::Question) => "dúvidas",
        (Lang::Pt, ClaimKind::Fact) => "fatos",
        (Lang::Pt, ClaimKind::Idea) => "ideias",
        (Lang::En, ClaimKind::Decision) => "decisions",
        (Lang::En, ClaimKind::Task) => "tasks",
        (Lang::En, ClaimKind::Question) => "questions",
        (Lang::En, ClaimKind::Fact) => "facts",
        (Lang::En, ClaimKind::Idea) => "ideas",
    }
}

/// O particípio no gênero do tipo e no número: "substituída", "substituídos". Só "fato" é
/// masculino.
fn agree(k: ClaimKind, n: usize, stem: &str) -> String {
    let g = if k == ClaimKind::Fact { "o" } else { "a" };
    let s = if n == 1 { "" } else { "s" };
    format!("{stem}{g}{s}")
}

impl T {
    /// O que o campo de escrever diz numa página de projeto.
    pub fn write_in(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Escreva uma nota em {project}"),
            Lang::En => format!("Write a note in {project}"),
        }
    }

    /// "Criado em 02/12" / "Created on Dec 2", no cabeçalho da página.
    pub fn created_on(&self, d: NaiveDate, today: NaiveDate) -> String {
        let date = self.date(d, today);
        match self.0 {
            Lang::Pt => format!("Criado em {date}"),
            Lang::En => format!("Created on {date}"),
        }
    }

    /// O projeto sem item: onde escrever, com a marcação `tag` (`#notas`) que a vista mostra como
    /// marcação.
    pub fn no_items_body(&self, tag: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "Escreva uma nota aqui embaixo, ou no chat com {tag}. O ibid organiza o que ela diz e guarda aqui."
            ),
            Lang::En => format!(
                "Write a note below, or in the chat with {tag}. ibid organizes what it says and saves it here."
            ),
        }
    }

    /// O título da seção de um tipo: "Decisões", "Tarefas abertas".
    pub fn section_title(&self, k: ClaimKind) -> &'static str {
        match (self.0, k) {
            (Lang::Pt, ClaimKind::Decision) => "Decisões",
            (Lang::Pt, ClaimKind::Task) => "Tarefas abertas",
            (Lang::Pt, ClaimKind::Question) => "Dúvidas",
            (Lang::Pt, ClaimKind::Fact) => "Fatos",
            (Lang::Pt, ClaimKind::Idea) => "Ideias",
            (Lang::En, ClaimKind::Decision) => "Decisions",
            (Lang::En, ClaimKind::Task) => "Open tasks",
            (Lang::En, ClaimKind::Question) => "Questions",
            (Lang::En, ClaimKind::Fact) => "Facts",
            (Lang::En, ClaimKind::Idea) => "Ideas",
        }
    }

    /// "37 itens valendo" / "37 items in effect".
    pub fn in_effect(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 item valendo".into(),
            (Lang::Pt, _) => format!("{n} itens valendo"),
            (Lang::En, 1) => "1 item in effect".into(),
            (Lang::En, _) => format!("{n} items in effect"),
        }
    }

    /// "4 issues e 2 PRs abertos" / "4 open issues and 2 open PRs"; sem um dos dois, só o outro.
    pub fn open_on_host(&self, issues: usize, prs: usize) -> String {
        let pt_issues = match issues {
            1 => "1 issue".to_owned(),
            n => format!("{n} issues"),
        };
        let pt_prs = match prs {
            1 => "1 PR".to_owned(),
            n => format!("{n} PRs"),
        };
        let en_issues = match issues {
            1 => "1 open issue".to_owned(),
            n => format!("{n} open issues"),
        };
        let en_prs = match prs {
            1 => "1 open PR".to_owned(),
            n => format!("{n} open PRs"),
        };
        match (self.0, issues, prs) {
            (Lang::Pt, 1, 0) => "1 issue aberta".into(),
            (Lang::Pt, _, 0) => format!("{pt_issues} abertas"),
            (Lang::Pt, 0, 1) => "1 PR aberto".into(),
            (Lang::Pt, 0, _) => format!("{pt_prs} abertos"),
            (Lang::Pt, _, _) => format!("{pt_issues} e {pt_prs} abertos"),
            (Lang::En, _, 0) => en_issues,
            (Lang::En, 0, _) => en_prs,
            (Lang::En, _, _) => format!("{en_issues} and {en_prs}"),
        }
    }

    /// "3 substituídas", "2 substituídos" / "3 replaced".
    pub fn replaced_n(&self, n: usize, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("{n} {}", agree(k, n, "substituíd")),
            Lang::En => format!("{n} replaced"),
        }
    }

    /// "9 concluídas" / "9 completed": só tarefas são concluídas.
    pub fn completed_n(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{n} {}", agree(ClaimKind::Task, n, "concluíd")),
            Lang::En => format!("{n} completed"),
        }
    }

    /// "1 desfeita", "1 desfeito" / "1 undone".
    pub fn undone_n(&self, n: usize, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("{n} {}", agree(k, n, "desfeit")),
            Lang::En => format!("{n} undone"),
        }
    }

    /// "Mostrar mais 6 decisões" / "Show 6 more decisions".
    pub fn show_more_of(&self, n: usize, k: ClaimKind) -> String {
        let what = kinds(self.0, k);
        match self.0 {
            Lang::Pt => format!("Mostrar mais {n} {what}"),
            Lang::En => format!("Show {n} more {what}"),
        }
    }

    /// "substitui "Lançamento em fevereiro", de 02/12" (`date` já escrita).
    pub fn replaces_from(&self, text: &str, date: &str) -> String {
        match self.0 {
            Lang::Pt => format!("substitui \"{text}\", de {date}"),
            Lang::En => format!("replaces \"{text}\", from {date}"),
        }
    }

    /// "por "…"" / "by "…"": o item que substituiu.
    pub fn replaced_by(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("por \"{text}\""),
            Lang::En => format!("by \"{text}\""),
        }
    }

    /// "pela nota "…"" / "by the note "…"": o item de outra nota que concluiu a tarefa.
    pub fn completed_by_note(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("pela nota \"{text}\""),
            Lang::En => format!("by the note \"{text}\""),
        }
    }

    /// ""orçamento da Locaweb…" ficou sem organizar" / "… was not organized".
    pub fn left_unorganized(&self, start: &str) -> String {
        match self.0 {
            Lang::Pt => format!("\"{start}\" ficou sem organizar"),
            Lang::En => format!("\"{start}\" was not organized"),
        }
    }

    /// "3 notas ficaram sem organizar" / "3 notes were not organized".
    pub fn left_unorganized_n(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{n} notas ficaram sem organizar"),
            Lang::En => format!("{n} notes were not organized"),
        }
    }

    /// "2 itens" / "1 item": os itens que valem e citam a issue ou o PR.
    pub fn cited_by(&self, n: usize) -> String {
        match (self.0, n) {
            (_, 1) => "1 item".into(),
            (Lang::Pt, _) => format!("{n} itens"),
            (Lang::En, _) => format!("{n} items"),
        }
    }

    /// "Issues e PRs de dono/nome ainda não foram lidos."
    pub fn not_read_yet_of(&self, repo: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Issues e PRs de {repo} ainda não foram lidos."),
            Lang::En => format!("Issues and PRs of {repo} have not been read yet."),
        }
    }

    /// "hoje, 13h08" / "17/12, 13h08": quando foi uma leitura.
    pub fn read_when(&self, at: NaiveDateTime, today: NaiveDate) -> String {
        let day = if at.date() == today {
            self.today_lc().to_owned()
        } else {
            self.date(at.date(), today)
        };
        format!("{day}, {}", self.time(at.time()))
    }

    /// "A lista abaixo é a leitura de hoje, 13h08." (`when` de `read_when`).
    pub fn list_is_from(&self, when: &str) -> String {
        match self.0 {
            Lang::Pt => format!("A lista abaixo é a leitura de {when}."),
            Lang::En => format!("The list below is the reading from {when}."),
        }
    }

    /// "lidos há 12 min"; de um dia para trás, a data (`on`): "lidos em 17/12".
    pub fn items_read(&self, minutes: i64, on: &str) -> String {
        match (self.0, minutes) {
            (Lang::Pt, ..1) => "lidos agora".into(),
            (Lang::Pt, ..60) => format!("lidos há {minutes} min"),
            (Lang::Pt, ..1440) => format!("lidos há {} h", minutes / 60),
            (Lang::Pt, _) => format!("lidos em {on}"),
            (Lang::En, ..1) => "read just now".into(),
            (Lang::En, ..60) => format!("read {minutes} min ago"),
            (Lang::En, ..1440) => format!("read {} h ago", minutes / 60),
            (Lang::En, _) => format!("read on {on}"),
        }
    }

    /// "2 fecharam nesta semana" / "2 closed this week".
    pub fn closed_this_week(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 fechou nesta semana".into(),
            (Lang::Pt, _) => format!("{n} fecharam nesta semana"),
            (Lang::En, _) => format!("{n} closed this week"),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::super::{Lang, T};

    #[test]
    fn the_page_sentences_in_both_languages() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        assert_eq!(pt.write_in("água viva"), "Escreva uma nota em água viva");
        assert_eq!(en.write_in("água viva"), "Write a note in água viva");
        assert_eq!(pt.created_on(d, today), "Criado em 02/12");
        assert_eq!(en.created_on(d, today), "Created on Dec 2");
        assert_eq!(pt.no_items_title(), "Nenhum item ainda");
        assert_eq!(en.no_items_title(), "No items yet");
        assert_eq!(
            pt.no_items_body("#notas"),
            "Escreva uma nota aqui embaixo, ou no chat com #notas. O ibid organiza o que ela diz e guarda aqui."
        );
        assert_eq!(
            en.no_items_body("#notas"),
            "Write a note below, or in the chat with #notas. ibid organizes what it says and saves it here."
        );
        assert_eq!(
            pt.no_items_inbox(),
            "As notas que o ibid não soube em que projeto guardar aparecem aqui."
        );
        assert_eq!(
            en.no_items_inbox(),
            "Notes that ibid could not place in a project appear here."
        );
        assert_eq!(pt.project_gone(), "Este projeto não existe mais.");
        assert_eq!(en.project_gone(), "This project no longer exists.");
    }
}
