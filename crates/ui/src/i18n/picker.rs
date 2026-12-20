//! The text of the project list that moves an item (board `chat/09`).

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
    /// The list without a project that matches the filter, above «Criar o projeto».
    /// «O item já sai de api.»: the filter names only the project the item is leaving.
    pub fn already_leaves(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("O item já sai de {project}."),
            Lang::En => format!("The item is already leaving {project}."),
        }
    }

    pub fn no_project_with(&self, query: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Nenhum projeto com \"{query}\"."),
            Lang::En => format!("No project with \"{query}\"."),
        }
    }

    /// The first step for an item in more than one project: which one it leaves.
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

    /// The title of the second step: «Sai de api e vai para».
    pub fn leaves_and_goes(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Sai de {project} e vai para"),
            Lang::En => format!("Leaves {project} and goes to"),
        }
    }

    /// What the screen reader hears when the item was moved.
    pub fn moved_to(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("movido para {project}"),
            Lang::En => format!("moved to {project}"),
        }
    }

    /// What the screen reader hears when a request from the item's row failed.
    pub fn failed_because(&self, what: &str, why: &str) -> String {
        format!("{what}: {why}")
    }

    /// Why the item was not moved: the database did not save.
    pub fn still_in(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("o item continua em {project}"),
            Lang::En => format!("the item is still in {project}"),
        }
    }

    /// The «Criar o projeto» project exists, even if the item did not go to it.
    pub fn project_created(&self, name: &str) -> String {
        match self.0 {
            Lang::Pt => format!("o projeto \"{name}\" foi criado"),
            Lang::En => format!("the project \"{name}\" was created"),
        }
    }
}
