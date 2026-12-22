//! The text of «Pendências»: the sidebar row and its page.

use ibid_core::usecases::TodoGroup;

use super::{Lang, T};

strings! {
    todo_place: "Pendências", "To do";
    todo_says: "Tarefas e dúvidas abertas de todos os projetos, por prazo", "Open tasks and questions from every project, by due date";
    todo_not_read: "Não lidas", "Not read";
    todo_empty_title: "Nada pendente", "Nothing to do";
    todo_empty_body: "Quando uma nota disser o que alguém precisa fazer, a tarefa aparece aqui. Com uma data («até sexta»), ela vem com o prazo.", "When a note says what someone needs to do, the task shows up here. With a date (“by Friday”), it comes with its due date.";
    todo_write: "Escrever uma nota", "Write a note";
}

impl T {
    pub fn todo_group(&self, g: TodoGroup) -> &'static str {
        match (self.0, g) {
            (Lang::Pt, TodoGroup::Overdue) => "Venceram",
            (Lang::Pt, TodoGroup::Today) => "Hoje",
            (Lang::Pt, TodoGroup::Week) => "Próximos 7 dias",
            (Lang::Pt, TodoGroup::Later) => "Mais tarde",
            (Lang::Pt, TodoGroup::NoDue) => "Sem prazo",
            (Lang::Pt, TodoGroup::Questions) => "Dúvidas",
            (Lang::En, TodoGroup::Overdue) => "Overdue",
            (Lang::En, TodoGroup::Today) => "Today",
            (Lang::En, TodoGroup::Week) => "Next 7 days",
            (Lang::En, TodoGroup::Later) => "Later",
            (Lang::En, TodoGroup::NoDue) => "No due date",
            (Lang::En, TodoGroup::Questions) => "Questions",
        }
    }

    /// What the sidebar's number counts: its tooltip and label.
    pub fn todo_count(&self, n: usize) -> String {
        match (self.0, n) {
            (Lang::Pt, 1) => "1 tarefa vencida ou de hoje".into(),
            (Lang::Pt, n) => format!("{n} tarefas vencidas ou de hoje"),
            (Lang::En, 1) => "1 task overdue or due today".into(),
            (Lang::En, n) => format!("{n} tasks overdue or due today"),
        }
    }
}
