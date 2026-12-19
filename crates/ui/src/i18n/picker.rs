//! O texto da lista de projetos que move um item (board `chat/09`).

use super::{Lang, T};

strings! {
    choose_project: "escolher projeto", "choose project";
    move_item: "Mover", "Move";
    filter_projects: "Filtrar projetos", "Filter projects";
    picker_list: "Projetos para onde o item vai", "Projects the item can go to";
    is_here: "está aqui", "it is here";
    already_here: "já está aqui", "already here";
    hint_move: "mover", "move";
    hint_continue: "seguir", "continue";
    hint_back: "volta", "back";
    not_moved: "Não movido", "Not moved";
    item_not_undone: "Não desfeito", "Not undone";
    undo_move: "Desfazer o movimento", "Undo the move";
    item_changed: "o item mudou enquanto a lista estava aberta", "the item changed while the list was open";
}

impl T {
    /// A lista sem projeto que case com o filtro, acima de «Criar o projeto».
    pub fn no_project_with(&self, query: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Nenhum projeto com \"{query}\"."),
            Lang::En => format!("No project with \"{query}\"."),
        }
    }

    /// O primeiro passo de um item em mais de um projeto: de qual ele sai.
    pub fn leaves_which(&self, projects: &[&str]) -> String {
        let (last, rest) = projects.split_last().unwrap_or((&"", &[]));
        match self.0 {
            Lang::Pt => {
                let rest: Vec<String> = rest.iter().map(|p| format!("em {p}")).collect();
                format!(
                    "Este item está {} e em {last}. Sai de qual?",
                    rest.join(", ")
                )
            }
            Lang::En => format!(
                "This item is in {} and {last}. Which one does it leave?",
                rest.join(", ")
            ),
        }
    }

    /// O título do segundo passo: «Sai de api e vai para».
    pub fn leaves_and_goes(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Sai de {project} e vai para"),
            Lang::En => format!("Leaves {project} and goes to"),
        }
    }

    /// O que o leitor de tela ouve quando o item foi movido.
    pub fn moved_to(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("movido para {project}"),
            Lang::En => format!("moved to {project}"),
        }
    }

    /// O que o leitor de tela ouve quando um pedido da linha do item não deu.
    pub fn failed_because(&self, what: &str, why: &str) -> String {
        format!("{what}: {why}")
    }

    /// Por que o item não foi movido: o banco não gravou.
    pub fn still_in(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("o item continua em {project}"),
            Lang::En => format!("the item is still in {project}"),
        }
    }

    /// O projeto de «Criar o projeto» existe, mesmo que o item não tenha ido para ele.
    pub fn project_created(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("o projeto \"{name}\" foi criado"),
            Lang::En => format!("the project \"{name}\" was created"),
        }
    }
}
