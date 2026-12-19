//! Cores, espaços e letras de `design/guia/tokens.css`. Nenhum outro arquivo do crate escreve
//! uma cor: todas saem de `theme(dark)`.

use rune::Color;
use rune::tok::TextStyle;

macro_rules! roles {
    ($($field:ident = $light:literal, $dark:literal;)*) => {
        /// Um campo por papel `--color-*` de `tokens.css`, com o mesmo nome.
        #[derive(Clone, Copy, Debug)]
        pub struct Theme { $(pub $field: Color,)* }

        pub fn theme(dark: bool) -> Theme {
            let c = |light: &str, dark_hex: &str| {
                rune::hex(if dark { dark_hex } else { light }).expect("cor válida em tokens")
            };
            Theme { $($field: c($light, $dark),)* }
        }

        /// (campo, claro, escuro), para o teste comparar com `tokens.css`.
        #[cfg(test)]
        const ROLES: &[(&str, &str, &str)] = &[$((stringify!($field), $light, $dark)),*];
    };
}

roles! {
    text = "#1b1c1d", "#ecedee";
    text_muted = "#5a5f64", "#a3a8ad";
    text_placeholder = "#8b9095", "#73787d";
    text_disabled = "#a9adb1", "#575b5f";
    on_primary = "#ffffff", "#1b1c1d";
    surface = "#fbfbfa", "#16181a";
    fill_1 = "#f2f2f0", "#1f2224";
    fill_2 = "#e9e9e6", "#282b2e";
    border = "#1b1c1d24", "#ecedee26";
    border_hover = "#1b1c1d47", "#ecedee4d";
    divider = "#1b1c1d14", "#ecedee14";
    tint_hover = "#1b1c1d0a", "#ecedee0d";
    tint_selected = "#1b1c1d12", "#ecedee17";
    tint_pressed = "#1b1c1d1c", "#ecedee21";
    primary = "#006d91", "#3ec7fe";
    primary_hover = "#005e7d", "#79d4ff";
    primary_pressed = "#00526e", "#1eb7ee";
    primary_bg = "#dcf3fe", "#072d3d";
    focus = "#006d91", "#3ec7fe";
    overlay = "#1b1c1d52", "#00000099";
    success = "#1d7a4f", "#5cc08d";
    success_bg = "#e4f3ea", "#13291e";
    success_text = "#145c3a", "#86d5ab";
    warn = "#b4531a", "#e8935a";
    warn_bg = "#fbe9dd", "#33200f";
    warn_text = "#8a3d10", "#f0ae80";
    danger = "#c0392f", "#ee7b70";
    danger_bg = "#fbe6e3", "#351a17";
    danger_text = "#962a22", "#f4a199";
    removed_text = "#7a4a45", "#d9a39d";
    removed_bg = "#fbe6e3", "#351a17";
    added_text = "#145c3a", "#86d5ab";
    added_bg = "#e4f3ea", "#13291e";
}

/// `--space-1` a `--space-7`.
pub mod space {
    pub const S4: f32 = 4.0;
    pub const S8: f32 = 8.0;
    pub const S16: f32 = 16.0;
    pub const S24: f32 = 24.0;
    pub const S32: f32 = 32.0;
    pub const S48: f32 = 48.0;
    pub const S64: f32 = 64.0;
}

pub mod radius {
    pub const SM: f32 = 4.0;
    pub const MD: f32 = 6.0;
    pub const LG: f32 = 8.0;
    pub const FULL: f32 = 999.0;
}

/// Medidas de `tokens.css`.
pub mod size {
    pub const CONTROL: f32 = 32.0;
    pub const SIDEBAR: f32 = 240.0;
    pub const CONTENT: f32 = 640.0;
    pub const STROKE: f32 = 1.0;
    pub const ICON: f32 = 16.0;
    /// `.empty { max-width: 56ch }` medido na Atkinson a 15 px.
    pub const EMPTY: f32 = 544.0;
}

/// Tamanho/entrelinha; pesos só 400 e 600.
pub mod type_ {
    use super::TextStyle;
    pub const REGULAR: f32 = 400.0;
    pub const STRONG: f32 = 600.0;
    pub const SMALL: TextStyle = TextStyle::new(13.0, REGULAR).lh(20.0);
    pub const BODY: TextStyle = TextStyle::new(15.0, REGULAR).lh(24.0);
    pub const TITLE: TextStyle = TextStyle::new(20.0, STRONG).lh(32.0);
    pub const DISPLAY: TextStyle = TextStyle::new(32.0, STRONG).lh(40.0);
    pub const MONO: TextStyle = TextStyle::new(13.0, REGULAR).mono().lh(20.0);
    // Tamanhos próprios de `components.css`.
    /// `.kbd`, `.nav-item .count`: 11/16 mono.
    pub const KBD: TextStyle = TextStyle::new(11.0, REGULAR).mono().lh(16.0);
    /// `.tag`: 12/20.
    pub const TAG: TextStyle = TextStyle::new(12.0, REGULAR).lh(20.0);
    /// `.hint`: 12/16.
    pub const HINT: TextStyle = TextStyle::new(12.0, REGULAR).lh(16.0);
    /// `.nav-group`: 11/16, caixa alta, espaçamento .04em.
    pub const GROUP: TextStyle = TextStyle::new(11.0, REGULAR).lh(16.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--color-x-y: #hex;` de um bloco de `tokens.css`, como (`x_y`, `#hex`).
    fn colors(block: &str) -> Vec<(String, String)> {
        let mut plain = String::new();
        let mut rest = block;
        while let Some(open) = rest.find("/*") {
            plain.push_str(&rest[..open]);
            rest = rest[open..].split_once("*/").map_or("", |(_, after)| after);
        }
        plain.push_str(rest);
        plain
            .split(';')
            .filter_map(|decl| {
                let (name, value) = decl.rsplit_once(':')?;
                let name = name.trim().rsplit(|c: char| c.is_whitespace()).next()?;
                let role = name.strip_prefix("--color-")?;
                Some((role.replace('-', "_"), value.trim().to_owned()))
            })
            .collect()
    }

    #[test]
    fn every_colour_role_of_tokens_css_is_a_field_with_the_same_value() {
        let css = include_str!("../../../design/guia/tokens.css");
        let dark_at = css.find("[data-theme=\"dark\"]").expect("bloco escuro");
        let (light, dark) = css.split_at(dark_at);
        let dark = &dark[..dark.find('}').unwrap()];
        let (light, dark) = (colors(light), colors(dark));
        assert_eq!(light.len(), ROLES.len(), "papéis no claro: {light:?}");
        assert_eq!(dark.len(), ROLES.len(), "papéis no escuro: {dark:?}");
        for (role, hex) in &light {
            let field = ROLES
                .iter()
                .find(|r| r.0 == role)
                .unwrap_or_else(|| panic!("sem campo para --color-{role}"));
            assert_eq!(field.1, hex, "claro: {role}");
        }
        for (role, hex) in &dark {
            let field = ROLES
                .iter()
                .find(|r| r.0 == role)
                .unwrap_or_else(|| panic!("sem campo para --color-{role}"));
            assert_eq!(field.2, hex, "escuro: {role}");
        }
    }

    #[test]
    fn theme_builds_both_appearances_from_the_hex_values() {
        assert_eq!(theme(false).text.hex(), "#1b1c1dff");
        assert_eq!(theme(true).border.hex(), "#ecedee26");
        assert_eq!(theme(true).on_primary.hex(), "#1b1c1dff");
    }
}
