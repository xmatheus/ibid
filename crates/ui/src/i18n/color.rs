//! The text of the project icon and its colour (board `projeto/03`).

use ibid_core::model::ProjectColor;

use super::{Lang, T};

strings! {
    color_project_gone: "O projeto não está mais na lista; a cor do ícone não foi trocada.", "The project is no longer in the list; the icon colour was not changed.";
    change_color: "Trocar a cor", "Change the colour";
    color_group: "Cor", "Colour";
    color_chosen: "escolhida", "chosen";
    hint_apply: "aplicar", "apply";
    left_right: "← →", "← →";
    kind_from_host: "projeto com repositório do GitHub", "project with a GitHub repository";
    kind_by_hand: "projeto sem repositório", "project without a repository";
}

impl T {
    /// The name of the icon button on the project page.
    pub fn change_icon_color_of(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Trocar a cor do ícone de {project}"),
            Lang::En => format!("Change the icon colour of {project}"),
        }
    }

    /// The name of the open colour popover.
    pub fn icon_color_of(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Cor do ícone de {project}"),
            Lang::En => format!("Icon colour of {project}"),
        }
    }

    /// The name of a swatch.
    pub fn color_name(&self, c: ProjectColor) -> &'static str {
        use ProjectColor::*;
        match (self.0, c) {
            (Lang::Pt, Default) => "Padrão",
            (Lang::Pt, Amber) => "Âmbar",
            (Lang::Pt, Olive) => "Oliva",
            (Lang::Pt, Moss) => "Musgo",
            (Lang::Pt, Green) => "Verde",
            (Lang::Pt, Teal) => "Turquesa",
            (Lang::Pt, Indigo) => "Anil",
            (Lang::Pt, Violet) => "Violeta",
            (Lang::Pt, Plum) => "Ameixa",
            (Lang::En, Default) => "Default",
            (Lang::En, Amber) => "Amber",
            (Lang::En, Olive) => "Olive",
            (Lang::En, Moss) => "Moss",
            (Lang::En, Green) => "Green",
            (Lang::En, Teal) => "Teal",
            (Lang::En, Indigo) => "Indigo",
            (Lang::En, Violet) => "Violet",
            (Lang::En, Plum) => "Plum",
        }
    }

    /// What the screen reader hears when the colour was saved: «Cor de api: anil».
    pub fn color_said(&self, project: &str, c: ProjectColor) -> String {
        let name = self.color_name(c).to_lowercase();
        match self.0 {
            Lang::Pt => format!("Cor de {project}: {name}"),
            Lang::En => format!("{project} colour: {name}"),
        }
    }

    /// The screen-reader name of a project's icon: with a GitHub repository, or made by hand.
    pub fn project_kind(&self, from_host: bool) -> &'static str {
        if from_host {
            self.kind_from_host()
        } else {
            self.kind_by_hand()
        }
    }
}
