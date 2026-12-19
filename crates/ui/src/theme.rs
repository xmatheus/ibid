//! Cores, espaços e letras de `design/guia/tokens.css`. Nenhum outro arquivo do crate escreve
//! uma cor: todas saem de `theme(dark)`.

use rune::Color;
use rune::tok::TextStyle;

macro_rules! roles {
    ($($field:ident = $light:literal, $dark:literal;)*) => {
        /// Um campo por papel `--color-*` de `tokens.css`, com o mesmo nome, e a cor da sombra.
        #[derive(Clone, Copy, Debug)]
        pub struct Theme {
            $(pub $field: Color,)*
            /// A cor da primeira camada de `--shadow`; o anel de 1 px fica com a borda.
            pub shadow: Color,
            /// A de `--shadow-strong`, das camadas que flutuam (a lista de `#` e `@`).
            pub shadow_strong: Color,
            /// O anel de 1 px das duas sombras (`0 0 0 1px <cor>`).
            pub shadow_ring: Color,
        }

        pub fn theme(dark: bool) -> Theme {
            let c = |light: &str, dark_hex: &str| {
                rune::hex(if dark { dark_hex } else { light }).expect("cor válida em tokens")
            };
            Theme { $($field: c($light, $dark),)* shadow: c(SHADOW.0, SHADOW.1), shadow_strong: c(SHADOW_STRONG.0, SHADOW_STRONG.1), shadow_ring: c(SHADOW_RING.0, SHADOW_RING.1) }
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

/// `--shadow: 0 4px 8px <cor>, …` de `tokens.css`, claro e escuro.
const SHADOW: (&str, &str) = ("#1b1c1d1f", "#00000066");

/// `--shadow` e `--shadow-strong` terminam no mesmo anel: `0 0 0 1px <cor>`.
const SHADOW_RING: (&str, &str) = ("#1b1c1d14", "#ecedee1a");

/// `--shadow-strong: 0 16px 32px <cor>, …`.
const SHADOW_STRONG: (&str, &str) = ("#1b1c1d33", "#00000099");

/// `--shadow` e `--shadow-strong`: deslocamento e desfoque da primeira camada.
pub mod shadow {
    pub const Y: f32 = 4.0;
    pub const BLUR: f32 = 8.0;
    pub const STRONG_Y: f32 = 16.0;
    pub const STRONG_BLUR: f32 = 32.0;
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

/// Medidas de `tokens.css`, e abaixo as que não são tokens (ditas de onde vêm).
pub mod size {
    pub const CONTROL: f32 = 32.0;
    pub const ROW: f32 = 32.0;
    pub const SIDEBAR: f32 = 240.0;
    pub const CONTENT: f32 = 640.0;
    pub const PANEL: f32 = 384.0;
    pub const STROKE: f32 = 1.0;
    pub const FOCUS_RING: f32 = 2.0;
    // Não são tokens:
    /// `.is-focus { outline-offset: 2px }` de `components.css`.
    pub const FOCUS_OFFSET: f32 = 2.0;
    /// `.ibid svg.ic` de `components.css`.
    pub const ICON: f32 = 16.0;
    /// `.sidebar .brand svg` de `components.css`.
    pub const BRAND: f32 = 24.0;
    /// `.nav-item { margin-bottom: 2px }` de `components.css`.
    pub const NAV_GAP: f32 = 2.0;
    /// `.composer .input { min-height: 48px }` de `components.css`.
    pub const INPUT_MIN: f32 = 48.0;
    /// `.empty { max-width: 56ch }` medido na Atkinson a 15 px.
    pub const EMPTY: f32 = 544.0;
    /// `.popup { width: 320px }` de `components.css`.
    pub const POPUP: f32 = 320.0;
    /// `.popup .list.is-scroll { max-height: 272px }`.
    pub const POPUP_LIST: f32 = 272.0;
    /// `.composer` cresce até 8 linhas e depois rola.
    pub const FIELD_LINES: usize = 8;
    /// `.btn.sm { height: 24px }` de `components.css`.
    pub const CONTROL_SM: f32 = 24.0;
    /// `.msg { grid-template-columns: 48px … }`: a coluna da hora.
    pub const TIME: f32 = 48.0;
    /// `.nav-item .count { width: 32px }`.
    pub const COUNT: f32 = 32.0;
    /// `.spin { width: 12px }`.
    pub const SPIN: f32 = 12.0;
    /// `.thumb { width: 96px; height: 64px }`.
    pub const THUMB_W: f32 = 96.0;
    pub const THUMB_H: f32 = 64.0;
    /// `.thumb .x { width: 20px; top: -8px; right: -8px }`, com o × de 12.
    pub const THUMB_X: f32 = 20.0;
    pub const THUMB_X_OUT: f32 = 8.0;
    pub const THUMB_X_ICON: f32 = 12.0;
    /// `.sidebar .status { line-height: 24px }`: a linha de estado.
    pub const STATUS: f32 = 24.0;
    /// `.banner`: altura mínima.
    pub const BANNER: f32 = 40.0;
    /// `.diff > div { padding: 2px … }`.
    pub const DIFF_PAD: f32 = 2.0;
    /// `.topbar { height: 48px }`: a faixa de cima da janela estreita.
    pub const TOPBAR: f32 = 48.0;
    /// Abaixo desta largura a barra lateral vira a faixa de cima (plano 3, etapa 10).
    pub const NARROW: f32 = 960.0;
    /// A menor janela: 720×480.
    pub const MIN_WINDOW: (f32, f32) = (720.0, 480.0);
    /// `.scrim.is-top { padding-top: 96px }`: a lista de busca presa no alto.
    pub const SCRIM_TOP: f32 = 96.0;
    /// `.field.is-area { height: 192px }`: a área de texto.
    pub const AREA: f32 = 192.0;
    /// `.page-head h1 .ic`: o ícone ao lado do nome do projeto.
    pub const PAGE_ICON: f32 = 20.0;
    /// `.item .meta { max-width: 40% }`: o fim de uma linha de item.
    pub const ITEM_META: f32 = 0.4;
    /// A coluna do tipo sob uma issue aberta (`.item .kindw`, 56 no board `projeto/02`).
    pub const KIND_COL: f32 = 56.0;
    /// `.pick .list { height: 320px }`: a lista de repositórios de «Novo projeto».
    pub const PICK_LIST: f32 = 320.0;
    /// `.seg { height: 40px }`: o controle dos dois jeitos de «Novo projeto».
    pub const SEG: f32 = 40.0;
    /// A caixa do que não deu em «Novo projeto»: rola depois disto, e a lista fica à vista.
    pub const FAILS: f32 = 120.0;
    /// `.popup.is-palette .filter { height: 48px }`: o campo da busca.
    pub const PALETTE_FILTER: f32 = 48.0;
    /// `.popup.is-palette .list.is-scroll { max-height: 416px }`.
    pub const PALETTE_LIST: f32 = 416.0;
    /// `.popup.is-palette .opt .kindw { width: 64px }`: a coluna do tipo do item.
    pub const KIND_W: f32 = 64.0;
    /// `.popup.is-palette .opt .meta { max-width: 200px }`: os projetos de um item.
    pub const PALETTE_META: f32 = 200.0;
}

/// `--motion-*`, em milissegundos (o runtime zera com "reduzir movimento").
pub mod motion {
    pub const QUICK: f32 = 89.0;
    pub const FAST: f32 = 144.0;
    pub const MEDIUM: f32 = 233.0;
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
    /// `.hint`, `.day`: 12/16.
    pub const HINT: TextStyle = TextStyle::new(12.0, REGULAR).lh(16.0);
    /// `.sidebar .status`: 12/24.
    pub const STATUS: TextStyle = TextStyle::new(12.0, REGULAR).lh(24.0);
    /// `.popup .opt .num`: 12/20 mono.
    pub const NUM: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(20.0);
    /// `.msg .time`: 12/24 mono.
    pub const TIME: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(24.0);
    /// `.nav-group`: 11/16, caixa alta, espaçamento .04em.
    pub const GROUP: TextStyle = TextStyle::new(11.0, REGULAR).lh(16.0);
    /// `.nav-group` em caixa alta: `letter-spacing: .04em` de 11 px.
    pub const GROUP_UPPER: TextStyle = GROUP.tracking(11.0 * 0.04);
    /// `.item .meta`, `.item .kindw`: 13 na linha de 24 do texto ao lado.
    pub const ITEM_META: TextStyle = TextStyle::new(13.0, REGULAR).lh(24.0);
    /// `.item .num`: 12/24 mono.
    pub const ITEM_NUM: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(24.0);
    /// `.group-head .count`: 12/20 mono.
    pub const COUNT: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(20.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada `--nome: valor;` de um trecho de `tokens.css`, sem comentários.
    fn decls(block: &str) -> Vec<(String, String)> {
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
                Some((name.strip_prefix("--")?.to_owned(), value.trim().to_owned()))
            })
            .collect()
    }

    /// `--color-x-y: #hex;` de um bloco, como (`x_y`, `#hex`).
    fn colors(block: &str) -> Vec<(String, String)> {
        decls(block)
            .into_iter()
            .filter_map(|(n, v)| Some((n.strip_prefix("color-")?.replace('-', "_"), v)))
            .collect()
    }

    #[test]
    fn spacing_radius_measures_and_motion_match_tokens_css() {
        let ours: &[(&str, f32)] = &[
            ("space-1", space::S4),
            ("space-2", space::S8),
            ("space-3", space::S16),
            ("space-4", space::S24),
            ("space-5", space::S32),
            ("space-6", space::S48),
            ("space-7", space::S64),
            ("radius-sm", radius::SM),
            ("radius-md", radius::MD),
            ("radius-lg", radius::LG),
            ("radius-full", radius::FULL),
            ("control-height", size::CONTROL),
            ("row-height", size::ROW),
            ("width-sidebar", size::SIDEBAR),
            ("width-content", size::CONTENT),
            ("width-panel", size::PANEL),
            ("stroke", size::STROKE),
            ("focus-ring", size::FOCUS_RING),
            ("motion-quick", motion::QUICK),
            ("motion-fast", motion::FAST),
            ("motion-medium", motion::MEDIUM),
        ];
        let prefixes = [
            "space-",
            "radius-",
            "control-",
            "row-",
            "width-",
            "stroke",
            "focus-ring",
            "motion-",
        ];
        let mut css: Vec<(String, f32)> = Vec::new();
        for (name, value) in decls(include_str!("../../../design/guia/tokens.css")) {
            // A primeira vez vale: a segunda é o bloco de "reduzir movimento".
            if prefixes.iter().any(|p| name.starts_with(p)) && !css.iter().any(|(n, _)| *n == name)
            {
                let number = value.trim_end_matches("px").trim_end_matches("ms");
                css.push((
                    name,
                    number
                        .parse()
                        .unwrap_or_else(|_| panic!("número em {value}")),
                ));
            }
        }
        assert_eq!(css.len(), ours.len(), "tokens no CSS: {css:?}");
        for (name, value) in &css {
            let mine = ours
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("sem constante para --{name}"));
            assert_eq!(mine.1, *value, "--{name}");
        }
    }

    /// O padrão de cor que o código escreve, se escreve. `from_rgba(` e `raster_rgba_contain(`
    /// são bytes de imagem, não cor: saem antes de procurar.
    fn writes_colour(code: &str) -> Option<&'static str> {
        let code = code
            .replace("from_rgba(", "")
            .replace("raster_rgba_contain(", "");
        [
            "hex(", "rgb(", "rgba(", "Color {", "Color::", "oklch", "Color as", "hex as",
        ]
        .into_iter()
        .find(|p| code.contains(p))
    }

    #[test]
    fn colour_patterns_and_their_aliases_are_caught_and_image_bytes_are_not() {
        for code in [
            "let c = hex(0x112233);",
            "rgba(1, 2, 3, 0.5)",
            "x.rgb(1, 2, 3)",
            "Color::WHITE",
            "Color { r: 0.0 }",
            "use rune::Color as Cor;",
            "use rune::hex as cor;",
            "Pixels::from_rgba(w, h, px).fill(rgb(1, 2, 3))",
        ] {
            assert!(writes_colour(code).is_some(), "{code}");
        }
        for code in [
            "Pixels::from_rgba(w, h, rgba)",
            "raster_rgba_contain(bytes, 256, 256, limites)",
        ] {
            assert_eq!(writes_colour(code), None, "{code}");
        }
    }

    #[test]
    fn no_colour_is_written_outside_theme_rs() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src];
        let mut seen = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    stack.push(path);
                } else if name.ends_with(".rs") && name != "theme.rs" && name != "testing.rs" {
                    seen += 1;
                    let text = std::fs::read_to_string(&path).unwrap();
                    let code = text.split("#[cfg(test)]\nmod tests").next().unwrap();
                    if let Some(pattern) = writes_colour(code) {
                        panic!("{} escreve uma cor ({pattern})", path.display());
                    }
                }
            }
        }
        assert!(seen > 3, "leu os arquivos de src: {seen}");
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
    fn the_shadow_matches_tokens_css() {
        let css = include_str!("../../../design/guia/tokens.css");
        let first = |from: usize| {
            let at = from + css[from..].find("--shadow:").unwrap();
            css[at..]
                .split_whitespace()
                .nth(4)
                .unwrap()
                .trim_end_matches(',')
                .to_owned()
        };
        let dark_at = css.find("[data-theme=\"dark\"]").unwrap();
        assert_eq!(first(0), SHADOW.0);
        assert_eq!(first(dark_at), SHADOW.1);
        assert!(css.contains(&format!("--shadow: 0 {}px {}px", shadow::Y, shadow::BLUR)));
        let strong = |from: usize| {
            let at = from + css[from..].find("--shadow-strong:").unwrap();
            css[at..]
                .split_whitespace()
                .nth(4)
                .unwrap()
                .trim_end_matches(',')
                .to_owned()
        };
        // O anel, a última cor de cada uma, no claro e no escuro.
        for name in ["--shadow:", "--shadow-strong:"] {
            for (from, want) in [(0, SHADOW_RING.0), (dark_at, SHADOW_RING.1)] {
                let at = from + css[from..].find(name).unwrap();
                let line = &css[at..at + css[at..].find(';').unwrap()];
                assert!(line.ends_with(&format!("0 0 0 1px {want}")), "{line}");
            }
        }
        assert_eq!(strong(0), SHADOW_STRONG.0);
        assert_eq!(strong(dark_at), SHADOW_STRONG.1);
        assert!(css.contains(&format!(
            "--shadow-strong: 0 {}px {}px",
            shadow::STRONG_Y,
            shadow::STRONG_BLUR
        )));
    }

    #[test]
    fn theme_builds_both_appearances_from_the_hex_values() {
        assert_eq!(theme(false).text.hex(), "#1b1c1dff");
        assert_eq!(theme(true).border.hex(), "#ecedee26");
        assert_eq!(theme(true).on_primary.hex(), "#1b1c1dff");
    }
}
