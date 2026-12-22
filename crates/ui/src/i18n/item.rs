//! The text of the item panel (board `item/01`).

use chrono::{NaiveDate, NaiveDateTime};
use ibid_core::card::CardLine;
use ibid_core::host::{HostItem, HostItemKind};
use ibid_core::model::ClaimKind;
use ibid_core::state::Standing;

use super::{Lang, T};

strings! {
    completed_now: "Concluída agora", "Completed just now";
    close_panel: "Fechar o painel", "Close the panel";
    fact_project: "Projeto", "Project";
    fact_projects: "Projetos", "Projects";
    fact_person: "Pessoa", "Person";
    fact_people: "Pessoas", "People";
    fact_due: "Prazo", "Due";
    fact_cites: "Issues e PRs", "Issues and PRs";
    where_from: "Origem", "Source";
    history: "Histórico", "History";
    see_in_chat: "Ver no chat", "See in chat";
    maybe_outdated: "Pode estar desatualizado", "Possibly outdated";
    completed_by_the_note: "Concluída pela nota", "Completed by the note";
    completed_by_you_full: "Concluída por você.", "Completed by you.";
    you_undid: "Você excluiu este item. A nota continua no chat.", "You deleted this item. The note is still in the chat.";
    answer_in_chat_cap: "Responder no chat", "Answer in chat";
    step_written: "Nota escrita", "Note written";
    who_you: "você", "you";
    who_host: "lido do GitHub", "read from GitHub";
    act_complete: "Concluir", "Complete";
    open_item: "Abrir o item", "Open item";
    act_unreplace: "Reativar", "Reactivate";
    act_reopen: "Reabrir", "Reopen";
    move_undone: "Mudança desfeita", "Move undone";
    gone_in_8: "some em 8 s", "goes away in 8 s";
    not_completed: "Não concluída", "Not completed";
    store_item_open: "O banco de notas não respondeu. O item continua aberto.", "The notes database did not respond. The item is still open.";
    store_item_same: "O banco de notas não respondeu. O item continua como estava.", "The notes database did not respond. The item is as it was.";
    item_changed_panel: "O item mudou; o painel mostra como ele está agora.", "The item changed; the panel shows it as it is now.";
    hint_panel_follows: "o painel acompanha", "the panel follows";
    open_that_item: "Abrir esse item", "Open that item";
    open_as_page: "Abrir em página inteira", "Open as full page";
    show_beside: "Abrir no painel lateral", "Open in side panel";
    back: "Voltar", "Back";
    edit_item: "Editar", "Edit";
    edit_label: "Texto do item", "Item text";
    item_edited: "Item editado", "Item edited";
    move_to_project: "Mover de projeto", "Move to project";
    state_tag_open: "Aberta", "Open";
    state_tag_pending: "Aguardando resposta", "Awaiting answer";
    state_tip_task: "Tarefa ainda por fazer.", "Task still to do.";
    state_tip_question: "Dúvida ainda sem resposta.", "Question still unanswered.";
    state_tip_pending: "Espera a resposta de uma pergunta no chat.", "Waits for the answer to a question in the chat.";
    state_tip_replaced: "Outra nota tomou o lugar deste item.", "Another note took its place.";
    state_tip_done: "Tarefa feita.", "Task done.";
    state_tip_deleted: "Está em Excluídos e pode ser restaurado.", "It is in Deleted and can be restored.";
    edit_text: "Editar o texto", "Edit the text";
    prop_state: "Estado", "State";
    prop_kind: "Tipo", "Kind";
    prop_created: "Criada", "Created";
    edit_not_saved: "Não salvo", "Not saved";
    text_still_here: "O texto continua aqui.", "The text is still here.";
    no_longer_holds_while_editing: "Este item não está mais ativo. O texto que você escreveu continua aqui.", "This item is no longer active. The text you wrote is still here.";
}

use super::gender as g;

impl T {
    /// «Mudança desfeita: o item voltou para notas.»; with no project known, the words alone.
    pub fn move_undone_to(&self, projects: &[String]) -> String {
        let (and, said) = match self.0 {
            Lang::Pt => (" e ", "o item voltou para"),
            Lang::En => (" and ", "the item is back in"),
        };
        match projects.split_last() {
            None => self.move_undone().to_owned(),
            Some((last, rest)) => {
                let names = if rest.is_empty() {
                    last.clone()
                } else {
                    format!("{}{and}{last}", rest.join(", "))
                };
                format!("{}: {said} {names}.", self.move_undone())
            }
        }
    }

    /// The panel's name for the screen reader: «Painel do item: Tarefa».
    pub fn panel_label(&self, kind: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Painel do item: {kind}"),
            Lang::En => format!("Item panel: {kind}"),
        }
    }

    /// «lido do GitHub às 14h02» (today) / «lido do GitHub em 16/12»: when the repository was read.
    pub fn who_host_at(&self, at: NaiveDateTime, today: NaiveDate) -> String {
        let (time, date) = (self.time(at.time()), self.date(at.date(), today));
        match (self.0, at.date() == today) {
            (Lang::Pt, true) => format!("lido do GitHub às {time}"),
            (Lang::Pt, false) => format!("lido do GitHub em {date}"),
            (Lang::En, true) => format!("read from GitHub at {time}"),
            (Lang::En, false) => format!("read from GitHub on {date}"),
        }
    }

    /// The tag of an item no longer in effect: «Substituída em 18/12», «Movida em 18/12»,
    /// «Concluída em 18/12», «Desfeita em 18/12» (masculine for a fact); with no recorded day, the
    /// word alone, never a guessed date.
    pub fn ended(
        &self,
        how: Ended,
        k: ClaimKind,
        day: Option<NaiveDate>,
        today: NaiveDate,
    ) -> String {
        let g = super::gender(k);
        match (how, day, self.0) {
            (Ended::Replaced, Some(d), _) => self.superseded_on(k, d, today),
            (Ended::Replaced, None, _) => self.tag_replaced(k),
            (Ended::Moved, Some(d), Lang::Pt) => format!("Movid{g} em {}", self.date(d, today)),
            (Ended::Moved, Some(d), Lang::En) => format!("Moved on {}", self.date(d, today)),
            (Ended::Moved, None, Lang::Pt) => format!("Movid{g}"),
            (Ended::Moved, None, Lang::En) => "Moved".into(),
            (Ended::Edited, Some(d), Lang::Pt) => format!("Editad{g} em {}", self.date(d, today)),
            (Ended::Edited, Some(d), Lang::En) => format!("Edited on {}", self.date(d, today)),
            (Ended::Edited, None, Lang::Pt) => format!("Editad{g}"),
            (Ended::Edited, None, Lang::En) => "Edited".into(),
            (Ended::Completed, Some(d), _) => self.concluded_on(d, today),
            (Ended::Completed, None, _) => self.tag_completed().into(),
            (Ended::Undone, Some(d), _) => self.undone_on(k, d, today),
            (Ended::Undone, None, _) => self.tag_undone(k),
        }
    }

    /// The due date of `line`: what is left of it while it counts, what it was once it does not.
    pub fn due_of(&self, line: &CardLine, today: NaiveDate) -> Option<String> {
        let d = line.claim.due?;
        Some(match line.standing {
            Standing::Current | Standing::Pending(_) => self.due(d, today),
            _ => self.was_due(d, today),
        })
    }

    /// «era até 16/12» / «was due Dec 16»: the due date of an item that no longer counts.
    pub fn was_due(&self, d: NaiveDate, today: NaiveDate) -> String {
        let date = self.date(d, today);
        match self.0 {
            Lang::Pt => format!("era até {date}"),
            Lang::En => format!("was due {date}"),
        }
    }

    /// « · 8 passos» / « · 8 steps», after «Histórico».
    pub fn steps_n(&self, n: usize) -> String {
        match self.0 {
            Lang::Pt => format!("{}{n} passos", self.meta_sep()),
            Lang::En => format!("{}{n} steps", self.meta_sep()),
        }
    }

    /// «fica ativa junto com a nova» / «fica ativo junto com o novo» (fact), next to «Reativar».
    pub fn earlier_back(&self, k: ClaimKind) -> String {
        match (self.0, g(k)) {
            (Lang::Pt, "o") => "fica ativo junto com o novo".into(),
            (Lang::Pt, _) => "fica ativa junto com a nova".into(),
            (Lang::En, _) => "stays active along with the new one".into(),
        }
    }

    /// The state tag of an item that counts today and is not a task or a question: «Ativa» /
    /// «Ativo» (fact) / "Active".
    pub fn state_tag_in_effect(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Ativ{}", g(k)),
            Lang::En => "Active".into(),
        }
    }

    /// What «Ativa» means, on hover.
    pub fn state_tip_in_effect(&self, k: ClaimKind) -> &'static str {
        match (self.0, g(k)) {
            (Lang::Pt, "o") => "Não foi substituído, concluído nem excluído.",
            (Lang::Pt, _) => "Não foi substituída, concluída nem excluída.",
            (Lang::En, _) => "Not replaced, completed or deleted.",
        }
    }

    /// «foi mesclado» / «foi fechada»: the state of a closed or merged issue or PR, after «PR 43:
    /// título», without repeating the number.
    pub fn closed_state(&self, item: &HostItem) -> &'static str {
        use ibid_core::host::HostState;
        match (self.0, item.kind, item.state) {
            (Lang::Pt, HostItemKind::PullRequest, HostState::Merged) => "foi mesclado",
            (Lang::Pt, HostItemKind::PullRequest, _) => "foi fechado",
            (Lang::Pt, HostItemKind::Issue, _) => "foi fechada",
            (Lang::En, HostItemKind::PullRequest, HostState::Merged) => "was merged",
            (Lang::En, _, _) => "was closed",
        }
    }

    /// «PR 43: título» / «Issue 14: título»: an issue or PR the item cites.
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

    /// «O PR 43, citado aqui, foi mesclado ontem às 19h02.» (`at`: when it closed, in the time
    /// zone).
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

    /// «Foi substituída por:» (substituído, in a fact).
    pub fn not_in_effect_instead(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Foi substituíd{} por:", g(k)),
            Lang::En => "Replaced by:".into(),
        }
    }

    /// «Espera sua resposta: "…"».
    pub fn waits_answer(&self, question: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Espera sua resposta: «{question}»"),
            Lang::En => format!("Waiting for your answer: “{question}”"),
        }
    }

    /// When the note was written: «Hoje, 13h58», «Ontem, 09h12», «Qui 11/12, 10h05».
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
            Lang::Pt => format!("Pergunta feita: «{q}»"),
            Lang::En => format!("Question asked: “{q}”"),
        }
    }

    /// «Você respondeu "…"».
    pub fn step_answered(&self, a: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Você respondeu «{a}»"),
            Lang::En => format!("You answered “{a}”"),
        }
    }

    /// «Substituiu "…"».
    pub fn step_replaced(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Substituiu «{text}»"),
            Lang::En => format!("Replaced “{text}”"),
        }
    }

    /// «Substituída por "…"» (substituído, in a fact).
    pub fn step_replaced_by(&self, k: ClaimKind, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Substituíd{} por «{text}»", g(k)),
            Lang::En => format!("Replaced by “{text}”"),
        }
    }

    /// «Concluída pela nota "…"» (the note's words), or by hand «Concluída».
    pub fn step_completed(&self, by_note: Option<&str>) -> String {
        match by_note {
            Some(text) => match self.0 {
                Lang::Pt => format!("Concluída pela nota «{text}»"),
                Lang::En => format!("Completed by the note “{text}”"),
            },
            // Who completed it («você») comes below, as in every step.
            None => match self.0 {
                Lang::Pt => "Concluída".into(),
                Lang::En => "Completed".into(),
            },
        }
    }

    /// What came back after what took the item out of effect was undone: the completion, the
    /// replacement or the project change.
    pub fn step_reopened(&self, what: Reopened) -> &'static str {
        match (self.0, what) {
            (Lang::Pt, Reopened::Completion) => "Reaberta",
            (Lang::Pt, Reopened::Replacement) => "Reativada",
            (Lang::Pt, Reopened::Move) => "Voltou ao projeto anterior",
            (Lang::Pt, Reopened::Edit) => "Voltou ao texto anterior",
            (Lang::En, Reopened::Completion) => "Reopened",
            (Lang::En, Reopened::Replacement) => "Reactivated",
            (Lang::En, Reopened::Move) => "Moved back",
            (Lang::En, Reopened::Edit) => "Text restored",
        }
    }

    /// «Reativada» / «Reativado» (a fact): what came back when a replacement was undone.
    pub fn step_reactivated(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Reativad{}", g(k)),
            Lang::En => "Reactivated".into(),
        }
    }

    /// «Excluída» / «Excluído».
    pub fn step_undone(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Excluíd{}", g(k)),
            Lang::En => "Deleted".into(),
        }
    }

    /// «Refeita» / «Refeito».
    pub fn step_redone(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Restaurad{}", g(k)),
            Lang::En => "Restored".into(),
        }
    }

    /// «Editada. Antes: «…»» (editado, in a fact): the text the item had before the edit.
    pub fn step_edited(&self, k: ClaimKind, before: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Editad{}. Antes: «{before}»", g(k)),
            Lang::En => format!("Edited. Before: “{before}”"),
        }
    }

    /// «Editada por você às 14h32» (today) / «Editada por você em 18/12»: under an edited item's
    /// text.
    pub fn edited_by_you(&self, k: ClaimKind, at: NaiveDateTime, today: NaiveDate) -> String {
        let (time, date) = (self.time(at.time()), self.date(at.date(), today));
        match (self.0, at.date() == today) {
            (Lang::Pt, true) => format!("Editad{} por você às {time}", g(k)),
            (Lang::Pt, false) => format!("Editad{} por você em {date}", g(k)),
            (Lang::En, true) => format!("Edited by you at {time}"),
            (Lang::En, false) => format!("Edited by you on {date}"),
        }
    }

    /// «Editada por você. Agora:» (editado, in a fact), before the link to the new text.
    pub fn edited_now_reads(&self, k: ClaimKind) -> String {
        match self.0 {
            Lang::Pt => format!("Editad{} por você. Agora:", g(k)),
            Lang::En => "Edited by you. Now:".into(),
        }
    }

    /// «Saiu de api; fica em notas»: a project change says where the item left and where it stayed
    /// (all its projects after the change).
    pub fn step_moved(&self, from: &str, stays: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Saiu de {from}; fica em {stays}"),
            Lang::En => format!("Left {from}; stays in {stays}"),
        }
    }
}

/// How an item stopped being in effect, for its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Replaced,
    /// Replaced by its own copy in another project.
    Moved,
    /// Replaced by its own copy with the text the person wrote.
    Edited,
    Completed,
    Undone,
}

impl Ended {
    pub fn of(line: &ibid_core::card::CardLine) -> Option<Ended> {
        use ibid_core::state::Standing;
        match line.standing {
            Standing::SupersededBy(_) if ibid_core::item_page::moved_away(line) => {
                Some(Ended::Moved)
            }
            Standing::SupersededBy(_) if ibid_core::item_page::edited_away(line) => {
                Some(Ended::Edited)
            }
            Standing::SupersededBy(_) => Some(Ended::Replaced),
            Standing::ConcludedBy(_) => Some(Ended::Completed),
            Standing::Retracted => Some(Ended::Undone),
            Standing::Current | Standing::Pending(_) => None,
        }
    }
}

/// What an «undone» step of a relation took away: the completion, the replacement or the change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reopened {
    Completion,
    Replacement,
    Move,
    Edit,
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
            pt.earlier_back(ClaimKind::Fact),
            "fica ativo junto com o novo"
        );
        assert_eq!(
            pt.earlier_back(ClaimKind::Idea),
            "fica ativa junto com a nova"
        );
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
        assert_eq!(pt.closed_state(&pr), "foi mesclado");
        assert_eq!(en.closed_state(&pr), "was merged");
        assert_eq!(
            pt.not_in_effect_instead(ClaimKind::Decision),
            "Foi substituída por:"
        );
        assert_eq!(pt.step_completed(None), "Concluída");
        assert_eq!(
            pt.step_completed(Some("o login voltou")),
            "Concluída pela nota «o login voltou»"
        );
        assert_eq!(pt.step_moved("api", "notas"), "Saiu de api; fica em notas");
        assert_eq!(pt.step_asked("muda onde?"), "Pergunta feita: «muda onde?»");
    }

    #[test]
    fn an_edit_reads_with_the_kind_and_the_panel_time() {
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let at = today.and_hms_opt(14, 32, 0).unwrap();
        let before = NaiveDate::from_ymd_opt(2026, 12, 18)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        assert_eq!(
            pt.edited_by_you(ClaimKind::Task, at, today),
            "Editada por você às 14h32"
        );
        assert_eq!(
            en.edited_by_you(ClaimKind::Task, at, today),
            "Edited by you at 14:32"
        );
        assert_eq!(
            pt.edited_by_you(ClaimKind::Fact, before, today),
            "Editado por você em 18/12"
        );
        assert_eq!(
            en.edited_by_you(ClaimKind::Fact, before, today),
            "Edited by you on Dec 18"
        );
        assert_eq!(
            pt.step_edited(ClaimKind::Decision, "Banco: Postgres"),
            "Editada. Antes: «Banco: Postgres»"
        );
        assert_eq!(
            en.step_edited(ClaimKind::Decision, "Banco: Postgres"),
            "Edited. Before: “Banco: Postgres”"
        );
        assert_eq!(
            pt.edited_now_reads(ClaimKind::Fact),
            "Editado por você. Agora:"
        );
        assert_eq!(
            pt.ended(Ended::Edited, ClaimKind::Idea, Some(today), today),
            "Editada em 19/12"
        );
        assert_eq!(
            pt.ended(Ended::Edited, ClaimKind::Fact, None, today),
            "Editado"
        );
        assert_eq!(
            en.ended(Ended::Edited, ClaimKind::Fact, None, today),
            "Edited"
        );
        assert_eq!(pt.step_reopened(Reopened::Edit), "Voltou ao texto anterior");
    }

    /// No recorded day: the word alone, never today's date; a moved original says «Movida».
    #[test]
    fn an_ended_tag_never_guesses_a_date() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let (pt, en) = (T(Lang::Pt), T(Lang::En));
        assert_eq!(
            pt.ended(Ended::Replaced, ClaimKind::Fact, None, today),
            "Substituído"
        );
        assert_eq!(
            pt.ended(Ended::Moved, ClaimKind::Task, Some(d), today),
            "Movida em 14/12"
        );
        assert_eq!(
            pt.ended(Ended::Moved, ClaimKind::Fact, None, today),
            "Movido"
        );
        assert_eq!(
            pt.ended(Ended::Completed, ClaimKind::Task, None, today),
            "Concluída"
        );
        assert_eq!(
            pt.ended(Ended::Undone, ClaimKind::Fact, None, today),
            "Excluído"
        );
        assert_eq!(
            en.ended(Ended::Moved, ClaimKind::Task, Some(d), today),
            "Moved on Dec 14"
        );
    }
}
