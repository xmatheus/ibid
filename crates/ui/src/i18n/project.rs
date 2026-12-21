//! The text of a project's page.

use chrono::{NaiveDate, NaiveDateTime};
use ibid_core::host::{HostItem, HostItemKind, HostState};
use ibid_core::model::ClaimKind;

use super::{Lang, T};

strings! {
    no_items_title: "Nenhum item ainda", "No items yet";
    no_items_inbox: "Quando o ibid não sabe de qual projeto é uma nota, os itens dela ficam aqui até você escolher.", "When ibid cannot tell which project a note belongs to, its items stay here until you choose.";
    inbox_clear_title: "Todas as notas têm projeto", "Every note has a project";
    inbox_clear_hint: "Para uma nota ir direto, escreva #projeto nela.", "To send a note straight there, write #project in it.";
    inbox_clear_tag: "#projeto", "#project";
    project_gone: "Este projeto não existe mais.", "This project no longer exists.";
    project_in_deleted: "Este projeto está em Excluídos. Restaure o projeto antes.", "This project is in Deleted. Restore it first.";
    stream_label: "Notas", "Notes";
    host_title: "Issues e PRs abertos", "Open issues and PRs";
    issue_menu_cite: "Citar numa nota", "Mention in a note";
    issue_menu_open: "Abrir no GitHub", "Open on GitHub";
    issue_menu_copy: "Copiar o link", "Copy link";
    issue_menu_cites_show: "Ver os itens que citam", "Show the items that cite it";
    issue_menu_cites_hide: "Ocultar os itens que citam", "Hide the items that cite it";
    hide_past: "Ocultar", "Hide";
    past_head: "Inativos", "Inactive";
    show_less: "Mostrar menos", "Show less";
    pending_tag: "Aguardando resposta", "Awaiting answer";
    pending_why: "espera sua resposta a uma pergunta", "waiting for your answer to a question";
    answer_in_chat: "responder no chat", "answer in chat";
    completed_by_you: "por você", "by you";
    see_in_chat_lc: "ver no chat", "see in chat";
    see: "ver", "see";
    not_read_yet: "ainda não atualizado", "not updated yet";
    reading_host: "Atualizando…", "Refreshing…";
    reading_host_body: "Aparecem aqui quando a leitura terminar. Dá para escrever enquanto isso.", "They appear here when the reading ends. Writing works meanwhile.";
    note_is_saved: "a nota está salva", "the note is saved";
    no_one: "sem responsável", "no one assigned";
    today_lc: "hoje", "today";
    up_down: "↑ ↓", "↑ ↓";
    ctrl_enter: "Ctrl ↵", "Ctrl ↵";
    hint_walk: "navegar", "navigate";
    hint_open: "abrir", "open";
    hint_citing: "citar ou abrir", "mention or open";
    hint_browser: "abrir no navegador", "open in the browser";
    page_rows: "Itens do projeto", "Project items";
}

/// The kind in the plural, in lowercase: "decisões", "fatos" / "decisions".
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

/// The kind in the singular, in lowercase: "dúvida" / "question".
fn kind_one(lang: Lang, k: ClaimKind) -> &'static str {
    match (lang, k) {
        (Lang::Pt, ClaimKind::Decision) => "decisão",
        (Lang::Pt, ClaimKind::Task) => "tarefa",
        (Lang::Pt, ClaimKind::Question) => "dúvida",
        (Lang::Pt, ClaimKind::Fact) => "fato",
        (Lang::Pt, ClaimKind::Idea) => "ideia",
        (Lang::En, ClaimKind::Decision) => "decision",
        (Lang::En, ClaimKind::Task) => "task",
        (Lang::En, ClaimKind::Question) => "question",
        (Lang::En, ClaimKind::Fact) => "fact",
        (Lang::En, ClaimKind::Idea) => "idea",
    }
}

/// The participle in the kind's gender and number: "substituída", "substituídos". Only "fato" is
/// masculine.
fn agree(k: ClaimKind, n: usize, stem: &str) -> String {
    let g = if k == ClaimKind::Fact { "o" } else { "a" };
    let s = if n == 1 { "" } else { "s" };
    format!("{stem}{g}{s}")
}

impl T {
    /// What the compose field says on a project page.
    pub fn write_in(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Escreva uma nota em {project}"),
            Lang::En => format!("Write a note in {project}"),
        }
    }

    /// "Criado em 02/12" / "Created on Dec 2", in the page header.
    pub fn created_on(&self, d: NaiveDate, today: NaiveDate) -> String {
        let date = self.date(d, today);
        match self.0 {
            Lang::Pt => format!("Criado em {date}"),
            Lang::En => format!("Created on {date}"),
        }
    }

    /// The project with no item: where to write, with the marking `tag` (`#notas`) that the view
    /// shows as a marking.
    pub fn no_items_body(&self, tag: &str) -> String {
        match self.0 {
            Lang::Pt => format!(
                "Escreva uma nota aqui embaixo, ou no chat com {tag}. O ibid organiza o que ela diz e salva aqui."
            ),
            Lang::En => format!(
                "Write a note below, or in the chat with {tag}. ibid organizes what it says and saves it here."
            ),
        }
    }

    /// The title of a kind's section: "Decisões", "Tarefas abertas".
    pub fn section_title(&self, k: ClaimKind) -> &'static str {
        match (self.0, k) {
            (Lang::Pt, ClaimKind::Decision) => "Decisões",
            (Lang::Pt, ClaimKind::Task) => "Tarefas",
            (Lang::Pt, ClaimKind::Question) => "Dúvidas",
            (Lang::Pt, ClaimKind::Fact) => "Fatos",
            (Lang::Pt, ClaimKind::Idea) => "Ideias",
            (Lang::En, ClaimKind::Decision) => "Decisions",
            (Lang::En, ClaimKind::Task) => "Tasks",
            (Lang::En, ClaimKind::Question) => "Questions",
            (Lang::En, ClaimKind::Fact) => "Facts",
            (Lang::En, ClaimKind::Idea) => "Ideas",
        }
    }

    /// "4 issues e 2 PRs abertos" / "4 open issues and 2 open PRs"; without one of the two, only
    /// the other.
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

    /// "9 concluídas" / "9 completed": only tasks are completed.
    pub fn completed_n(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{n} {}", agree(ClaimKind::Task, n, "concluíd")),
            Lang::En => format!("{n} completed"),
        }
    }

    /// "1 desfeita", "1 desfeito" / "1 undone".
    pub fn undone_n(&self, n: usize, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("{n} {}", agree(k, n, "excluíd")),
            Lang::En => format!("{n} deleted"),
        }
    }

    /// "Mostrar mais 6 decisões", "Mostrar mais 1 dúvida" / "Show 6 more decisions".
    pub fn show_more_of(&self, n: usize, k: ClaimKind) -> String {
        let what = if n == 1 {
            kind_one(self.0, k)
        } else {
            kinds(self.0, k)
        };
        match self.0 {
            Lang::Pt => format!("Mostrar mais {n} {what}"),
            Lang::En => format!("Show {n} more {what}"),
        }
    }

    /// "substitui a decisão de hoje" (`date` already written); the old text goes struck out below.
    pub fn replaces_from(&self, kind: ClaimKind, date: &str) -> String {
        let the = super::kind_the(self.0, kind);
        match self.0 {
            Lang::Pt => format!("substitui {the} de {date}"),
            Lang::En => format!("replaces {the} from {date}"),
        }
    }

    /// "por "…"" / "by "…"": the item it replaced.
    pub fn replaced_by(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("por «{text}»"),
            Lang::En => format!("by “{text}”"),
        }
    }

    /// ""orçamento da Locaweb…" ficou sem organizar" / "… was not organized".
    pub fn left_unorganized(&self, start: &str) -> String {
        match self.0 {
            Lang::Pt => format!("«{start}» ficou sem organizar"),
            Lang::En => format!("“{start}” was not organized"),
        }
    }

    /// "3 notas ficaram sem organizar" / "3 notes were not organized".
    pub fn left_unorganized_n(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{n} notas ficaram sem organizar"),
            Lang::En => format!("{n} notes were not organized"),
        }
    }

    /// "37 itens" / "1 item": the ones the page lists, or the ones in effect that cite the issue or
    /// PR.
    /// «Por data»: «Mostrar mais 50 itens» / "Show 50 more items".
    /// The issues and PRs section's «Mostrar mais», like the sections' own.
    pub fn show_more_host(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Mostrar mais 1 issue ou PR".into(),
            (Lang::Pt, n) => format!("Mostrar mais {n} issues e PRs"),
            (Lang::En, 1) => "Show 1 more issue or PR".into(),
            (Lang::En, n) => format!("Show {n} more issues and PRs"),
        }
    }

    pub fn show_more_items(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "Mostrar mais 1 item".into(),
            (Lang::Pt, n) => format!("Mostrar mais {n} itens"),
            (Lang::En, 1) => "Show 1 more item".into(),
            (Lang::En, n) => format!("Show {n} more items"),
        }
    }

    pub fn items_n(&self, n: usize) -> String {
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

    /// "hoje, 13h08" / "17/12, 13h08": when a read happened.
    pub fn read_when(&self, at: NaiveDateTime, today: NaiveDate) -> String {
        let day = if at.date() == today {
            self.today_lc().to_owned()
        } else {
            self.date(at.date(), today)
        };
        format!("{day}, {}", self.time(at.time()))
    }

    /// "A lista abaixo é de hoje, 13h08." (`when` from `read_when`).
    pub fn list_is_from(&self, when: &str) -> String {
        match self.0 {
            Lang::Pt => format!("A lista abaixo é de {when}."),
            Lang::En => format!("The list below is from {when}."),
        }
    }

    /// "atualizado há 12 min"; from one day back, the date (`on`): "atualizado em 17/12".
    pub fn items_read(&self, minutes: i64, on: &str) -> String {
        match (self.0, minutes) {
            (Lang::Pt, ..1) => "atualizado agora".into(),
            (Lang::Pt, ..60) => format!("atualizado há {minutes} min"),
            (Lang::Pt, ..1440) => format!("atualizado há {} h", minutes / 60),
            (Lang::Pt, _) => format!("atualizado em {on}"),
            (Lang::En, ..1) => "updated just now".into(),
            (Lang::En, ..60) => format!("updated {minutes} min ago"),
            (Lang::En, ..1440) => format!("updated {} h ago", minutes / 60),
            (Lang::En, _) => format!("updated on {on}"),
        }
    }

    /// The screen-reader name of an issue or PR row: "Issue 41, Título, aberta".
    pub fn host_row_name(&self, item: &HostItem) -> String {
        let n = item.at.number;
        let title = &item.title;
        let (kind, state) = match (self.0, item.kind, item.state) {
            (Lang::Pt, HostItemKind::Issue, HostState::Open) => ("Issue", "aberta"),
            (Lang::Pt, HostItemKind::Issue, _) => ("Issue", "fechada"),
            (Lang::Pt, _, HostState::Open) => ("PR", "aberto"),
            (Lang::Pt, _, HostState::Merged) => ("PR", "mesclado"),
            (Lang::Pt, _, HostState::Closed) => ("PR", "fechado"),
            (Lang::En, k, s) => (
                if k == HostItemKind::Issue {
                    "Issue"
                } else {
                    "PR"
                },
                match s {
                    HostState::Open => "open",
                    HostState::Merged => "merged",
                    HostState::Closed => "closed",
                },
            ),
        };
        format!("{kind} {n}, {title}, {state}")
    }

    /// «Mostrando os 300 mais recentes de 412 abertos»: an open list cut at the first read's cap;
    /// without GitHub's count, «Mostrando os 300 mais recentes». With `repo` (a page with more than
    /// one repository), « em dono/nome» at the end.
    pub fn showing_recent(&self, shown: usize, open: Option<u64>, repo: Option<&str>) -> String {
        let said = match (self.0, open) {
            (Lang::Pt, Some(n)) => format!("Mostrando os {shown} mais recentes de {n} abertos"),
            (Lang::Pt, None) => format!("Mostrando os {shown} mais recentes"),
            (Lang::En, Some(n)) => format!("Showing the {shown} most recent of {n} open"),
            (Lang::En, None) => format!("Showing the {shown} most recent"),
        };
        match (self.0, repo) {
            (_, None) => said,
            (Lang::Pt, Some(r)) => format!("{said} em {r}"),
            (Lang::En, Some(r)) => format!("{said} in {r}"),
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
            "Escreva uma nota aqui embaixo, ou no chat com #notas. O ibid organiza o que ela diz e salva aqui."
        );
        assert_eq!(
            en.no_items_body("#notas"),
            "Write a note below, or in the chat with #notas. ibid organizes what it says and saves it here."
        );
        assert_eq!(
            pt.no_items_inbox(),
            "Quando o ibid não sabe de qual projeto é uma nota, os itens dela ficam aqui até você escolher."
        );
        assert_eq!(
            en.no_items_inbox(),
            "When ibid cannot tell which project a note belongs to, its items stay here until you choose."
        );
        assert_eq!(pt.project_gone(), "Este projeto não existe mais.");
        assert_eq!(en.project_gone(), "This project no longer exists.");
    }

    /// «Mostrar mais 1 …» speaks of the kind in the singular.
    #[test]
    fn show_one_more_names_the_kind_in_the_singular() {
        use ibid_core::model::ClaimKind::*;
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let one: Vec<String> = [Decision, Task, Question, Fact, Idea]
            .into_iter()
            .flat_map(|k| [pt.show_more_of(1, k), en.show_more_of(1, k)])
            .collect();
        assert_eq!(
            one,
            [
                "Mostrar mais 1 decisão",
                "Show 1 more decision",
                "Mostrar mais 1 tarefa",
                "Show 1 more task",
                "Mostrar mais 1 dúvida",
                "Show 1 more question",
                "Mostrar mais 1 fato",
                "Show 1 more fact",
                "Mostrar mais 1 ideia",
                "Show 1 more idea",
            ]
        );
        assert_eq!(pt.show_more_of(2, Question), "Mostrar mais 2 dúvidas");
        assert_eq!(en.show_more_of(2, Question), "Show 2 more questions");
    }

    /// The page's sentences as the task's brief writes them (with the review's decisions: the
    /// header counts «37 itens», and who completed it comes as «por "…"»).
    #[test]
    fn the_brief_sentences_in_both_languages() {
        use ibid_core::model::ClaimKind::*;
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let on = |d| NaiveDate::from_ymd_opt(2026, 12, d).unwrap();
        let at = on(18).and_hms_opt(13, 8, 0).unwrap();
        let both = |f: &dyn Fn(&T) -> String| (f(&pt), f(&en));
        let titles: Vec<&str> = [Decision, Task, Question, Fact, Idea]
            .into_iter()
            .flat_map(|k| [pt.section_title(k), en.section_title(k)])
            .chain([pt.host_title(), en.host_title()])
            .collect();
        assert_eq!(
            titles,
            [
                "Decisões",
                "Decisions",
                "Tarefas",
                "Tasks",
                "Dúvidas",
                "Questions",
                "Fatos",
                "Facts",
                "Ideias",
                "Ideas",
                "Issues e PRs abertos",
                "Open issues and PRs",
            ]
        );
        type Pair<'a> = ((String, String), (&'a str, &'a str));
        let pairs: Vec<Pair> = vec![
            (both(&|t| t.items_n(37)), ("37 itens", "37 items")),
            (both(&|t| t.items_n(1)), ("1 item", "1 item")),
            (both(&|t| t.items_n(2)), ("2 itens", "2 items")),
            (
                both(&|t| t.open_on_host(4, 2)),
                ("4 issues e 2 PRs abertos", "4 open issues and 2 open PRs"),
            ),
            (
                both(&|t| t.replaced_n(3, Decision)),
                ("3 substituídas", "3 replaced"),
            ),
            (
                both(&|t| t.replaced_n(2, Fact)),
                ("2 substituídos", "2 replaced"),
            ),
            (both(&|t| t.completed_n(9)), ("9 concluídas", "9 completed")),
            (both(&|t| t.undone_n(1, Task)), ("1 excluída", "1 deleted")),
            (both(&|t| t.undone_n(1, Fact)), ("1 excluído", "1 deleted")),
            (both(&|t| t.hide_past().into()), ("Ocultar", "Hide")),
            (both(&|t| t.past_head().into()), ("Inativos", "Inactive")),
            (
                both(&|t| t.show_more_of(6, Decision)),
                ("Mostrar mais 6 decisões", "Show 6 more decisions"),
            ),
            (
                both(&|t| t.show_less().into()),
                ("Mostrar menos", "Show less"),
            ),
            (
                both(&|t| t.replaces_from(ibid_core::model::ClaimKind::Question, "02/12")),
                (
                    "substitui a dúvida de 02/12",
                    "replaces the open question from 02/12",
                ),
            ),
            (
                both(&|t| t.pending_tag().into()),
                ("Aguardando resposta", "Awaiting answer"),
            ),
            (
                both(&|t| t.pending_why().into()),
                (
                    "espera sua resposta a uma pergunta",
                    "waiting for your answer to a question",
                ),
            ),
            (
                both(&|t| t.answer_in_chat().into()),
                ("responder no chat", "answer in chat"),
            ),
            (
                both(&|t| t.superseded_on(ibid_core::model::ClaimKind::Decision, on(18), today)),
                ("Substituída em 18/12", "Replaced on Dec 18"),
            ),
            (
                both(&|t| t.replaced_by("Lançamento passa para março")),
                (
                    "por «Lançamento passa para março»",
                    "by “Lançamento passa para março”",
                ),
            ),
            (
                both(&|t| t.concluded_on(on(17), today)),
                ("Concluída em 17/12", "Completed on Dec 17"),
            ),
            (
                both(&|t| t.completed_by_you().into()),
                ("por você", "by you"),
            ),
            (
                both(&|t| t.undone_on(ibid_core::model::ClaimKind::Task, on(14), today)),
                ("Excluída em 14/12", "Deleted on Dec 14"),
            ),
            (
                both(&|t| t.undone_on(ibid_core::model::ClaimKind::Fact, on(14), today)),
                ("Excluído em 14/12", "Deleted on Dec 14"),
            ),
            (
                both(&|t| t.superseded_on(ibid_core::model::ClaimKind::Fact, on(18), today)),
                ("Substituído em 18/12", "Replaced on Dec 18"),
            ),
            (
                both(&|t| t.left_unorganized("orçamento da Locaweb chegou")),
                (
                    "«orçamento da Locaweb chegou» ficou sem organizar",
                    "“orçamento da Locaweb chegou” was not organized",
                ),
            ),
            (
                both(&|t| t.left_unorganized_n(3)),
                (
                    "3 notas ficaram sem organizar",
                    "3 notes were not organized",
                ),
            ),
            (
                both(&|t| t.see_in_chat_lc().into()),
                ("ver no chat", "see in chat"),
            ),
            (both(&|t| t.see().into()), ("ver", "see")),
            (both(&|t| t.refresh().into()), ("Atualizar", "Refresh")),
            (
                both(&|t| t.not_read_yet().into()),
                ("ainda não atualizado", "not updated yet"),
            ),
            (
                both(&|t| t.not_read_yet_of("cooperativa-sul/site")),
                (
                    "Issues e PRs de cooperativa-sul/site ainda não foram lidos.",
                    "Issues and PRs of cooperativa-sul/site have not been read yet.",
                ),
            ),
            (
                both(&|t| t.reading_host().into()),
                ("Atualizando…", "Refreshing…"),
            ),
            (
                both(&|t| t.reading_host_body().into()),
                (
                    "Aparecem aqui quando a leitura terminar. Dá para escrever enquanto isso.",
                    "They appear here when the reading ends. Writing works meanwhile.",
                ),
            ),
            (
                both(&|t| t.list_is_from(&t.read_when(at, today))),
                (
                    "A lista abaixo é de hoje, 13h08.",
                    "The list below is from today, 13:08.",
                ),
            ),
            (
                both(&|t| t.items_read(12, "")),
                ("atualizado há 12 min", "updated 12 min ago"),
            ),
            (
                both(&|t| t.closed_this_week(2)),
                ("2 fecharam nesta semana", "2 closed this week"),
            ),
            (
                both(&|t| t.showing_recent(300, Some(412), None)),
                (
                    "Mostrando os 300 mais recentes de 412 abertos",
                    "Showing the 300 most recent of 412 open",
                ),
            ),
            (
                both(&|t| t.showing_recent(300, None, Some("acme/site"))),
                (
                    "Mostrando os 300 mais recentes em acme/site",
                    "Showing the 300 most recent in acme/site",
                ),
            ),
            (
                both(&|t| t.note_is_saved().into()),
                ("a nota está salva", "the note is saved"),
            ),
            (both(&|t| t.hint_walk().into()), ("navegar", "navigate")),
            (both(&|t| t.hint_open().into()), ("abrir", "open")),
            (
                both(&|t| t.hint_citing().into()),
                ("citar ou abrir", "mention or open"),
            ),
            (
                both(&|t| t.hint_browser().into()),
                ("abrir no navegador", "open in the browser"),
            ),
        ];
        for ((pt_got, en_got), (pt_want, en_want)) in pairs {
            assert_eq!(pt_got, pt_want);
            assert_eq!(en_got, en_want);
        }
    }
}
