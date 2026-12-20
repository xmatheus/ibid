//! The text of the project icon and its colour (board `projeto/03`).

use ibid_core::model::ProjectColor;

use super::{Lang, T};

strings! {
    other_color: "Outra cor…", "Other color…";
    other_color_name: "Outra cor", "Other color";
    opens_picker: "abre o seletor", "opens the picker";
    hint_switch: "mudar", "switch";
    hex_label: "Hex", "Hex";
    apply: "Aplicar", "Apply";
    on_dark: "No tema escuro", "In the dark theme";
    on_light: "No tema claro", "In the light theme";
    hue: "Matiz", "Hue";
    color_area: "Saturação e claridade", "Saturation and lightness";
    tab_key: "Tab", "Tab";
    color_project_gone: "O projeto não está mais na lista; a cor do ícone não foi trocada.", "The project is no longer in the list; the icon color was not changed.";
    change_color: "Trocar a cor", "Change the color";
    color_group: "Cor", "Color";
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
            Lang::En => format!("Change the icon color of {project}"),
        }
    }

    /// The name of the open colour popover.
    pub fn icon_color_of(&self, project: &str) -> String {
        match self.0 {
            Lang::Pt => format!("Cor do ícone de {project}"),
            Lang::En => format!("Icon color of {project}"),
        }
    }

    /// The name of a swatch; a colour of the person's own is its hex, `#3A7BD5`.
    pub fn color_name(&self, c: ProjectColor) -> String {
        use ProjectColor::*;
        let name = match (self.0, c) {
            (_, Custom(rgb)) => return rgb.hex_text(),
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
        };
        name.to_owned()
    }

    /// What the screen reader hears when the colour was saved: «Cor de api: anil».
    pub fn color_said(&self, project: &str, c: ProjectColor) -> String {
        let name = match c {
            ProjectColor::Custom(rgb) => rgb.hex_text(),
            named => self.color_name(named).to_lowercase(),
        };
        match self.0 {
            Lang::Pt => format!("Cor de {project}: {name}"),
            Lang::En => format!("{project} color: {name}"),
        }
    }

    /// What the screen reader hears on the area: «Saturação 62 %, claridade 84 %».
    pub fn area_said(&self, s: f32, l: f32) -> String {
        let (s, l) = ((s * 100.0).round(), (l * 100.0).round());
        match self.0 {
            Lang::Pt => format!("Saturação {s} %, claridade {l} %"),
            Lang::En => format!("Saturation {s}%, lightness {l}%"),
        }
    }

    /// What the screen reader hears on the hue strip: «Matiz 214°».
    pub fn hue_said(&self, h: f32) -> String {
        let h = h.round();
        match self.0 {
            Lang::Pt => format!("Matiz {h}°"),
            Lang::En => format!("Hue {h}°"),
        }
    }

    /// Under the hex field when its text is not a colour.
    pub fn not_a_color(&self, text: &str) -> String {
        match self.0 {
            Lang::Pt => format!("{text} não é uma cor. Use 0 a 9 e A a F."),
            Lang::En => format!("{text} is not a color. Use 0 to 9 and A to F."),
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
