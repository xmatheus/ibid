//! Colours, spaces and type from `design/guia/tokens.css`. No other file in the crate writes
//! a colour: all of them come out of `theme(dark)`.

use rune::Color;
use rune::tok::TextStyle;

macro_rules! roles {
    ($($field:ident = $light:literal, $dark:literal;)*) => {
        /// One field per `--color-*` role in `tokens.css`, same name, and the shadow colour.
        #[derive(Clone, Copy, Debug)]
        pub struct Theme {
            $(pub $field: Color,)*
            /// The colour of the first layer of `--shadow`; the 1 px ring takes the border colour.
            pub shadow: Color,
            /// That of `--shadow-strong`, for the layers that float (the `#` and `@` list).
            pub shadow_strong: Color,
            /// The 1 px ring of both shadows (`0 0 0 1px <colour>`).
            pub shadow_ring: Color,
        }

        pub fn theme(dark: bool) -> Theme {
            let c = |light: &str, dark_hex: &str| {
                rune::hex(if dark { dark_hex } else { light }).expect("valid colour in tokens")
            };
            Theme { $($field: c($light, $dark),)* shadow: c(SHADOW.0, SHADOW.1), shadow_strong: c(SHADOW_STRONG.0, SHADOW_STRONG.1), shadow_ring: c(SHADOW_RING.0, SHADOW_RING.1) }
        }

        /// (field, light, dark), so the test can compare with `tokens.css`.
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
    code_bg = "#dfdfdb", "#000000";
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
    // `--color-project-default` is `var(--color-text-muted)`.
    project_default = "#5a5f64", "#a3a8ad";
    project_amber = "#9f6700", "#c68b39";
    project_olive = "#857501", "#aa9935";
    project_moss = "#5d822f", "#7fa754";
    project_green = "#1f8959", "#4dae7b";
    project_teal = "#028779", "#0eb09e";
    project_indigo = "#686bb9", "#8a8fe1";
    project_violet = "#8a5fa9", "#af82d0";
    project_plum = "#a2568a", "#c97aaf";
}

impl Theme {
    /// The stroke of a project's icon in the colour the person chose.
    pub fn project(&self, c: ibid_core::model::ProjectColor) -> Color {
        use ibid_core::model::ProjectColor::*;
        match c {
            Default => self.project_default,
            Amber => self.project_amber,
            Olive => self.project_olive,
            Moss => self.project_moss,
            Green => self.project_green,
            Teal => self.project_teal,
            Indigo => self.project_indigo,
            Violet => self.project_violet,
            Plum => self.project_plum,
            Custom(c) => chosen(c),
        }
    }
}

/// The one way a colour that is not a token reaches the screen: a colour the person chose
/// («Outra cor…»), used exactly as chosen, and the picker that makes it. Every other colour is a
/// token of `tokens.css`.
pub fn chosen(c: ibid_core::model::Rgb) -> Color {
    Color::srgb_u8(c.r, c.g, c.b)
}

/// A gradient's stops: where along it (0–1) and the colour there.
pub type Stops = Vec<(f32, Color)>;

/// The hue strip of «Outra cor…»: the hues at full saturation, left to right.
pub fn hue_stops() -> Stops {
    (0..=6)
        .map(|i| {
            let h = i as f32 * 60.0;
            (
                i as f32 / 6.0,
                chosen(ibid_core::model::Rgb::from_hsl(h, 1.0, 0.5)),
            )
        })
        .collect()
}

/// The area of «Outra cor…» for hue `h`: across, grey to the full hue (saturation); over it, top
/// to bottom, white to clear to black (lightness). Together they are exactly the HSL plane.
pub fn area_stops(h: f32) -> (Stops, Stops) {
    let grey = chosen(ibid_core::model::Rgb::from_hsl(h, 0.0, 0.5));
    let pure = chosen(ibid_core::model::Rgb::from_hsl(h, 1.0, 0.5));
    let white = chosen(ibid_core::model::Rgb::new(255, 255, 255));
    let black = chosen(ibid_core::model::Rgb::new(0, 0, 0));
    (
        vec![(0.0, grey), (1.0, pure)],
        vec![
            (0.0, white),
            (0.5, white.alpha(0.0)),
            (0.5, black.alpha(0.0)),
            (1.0, black),
        ],
    )
}

/// The preview tiles of «Outra cor…» show the icon in each theme: that theme's own colours.
pub fn preview(dark: bool) -> Theme {
    theme(dark)
}

/// `--shadow: 0 4px 8px <colour>, …` from `tokens.css`, light and dark.
const SHADOW: (&str, &str) = ("#1b1c1d1f", "#00000066");

/// `--shadow` and `--shadow-strong` end in the same ring: `0 0 0 1px <colour>`.
const SHADOW_RING: (&str, &str) = ("#1b1c1d14", "#ecedee1a");

/// `--shadow-strong: 0 16px 32px <colour>, …`.
const SHADOW_STRONG: (&str, &str) = ("#1b1c1d33", "#00000099");

/// `--shadow` and `--shadow-strong`: offset and blur of the first layer.
pub mod shadow {
    pub const Y: f32 = 4.0;
    pub const BLUR: f32 = 8.0;
    pub const STRONG_Y: f32 = 16.0;
    pub const STRONG_BLUR: f32 = 32.0;
}

/// `--space-1` to `--space-7`.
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

/// Measures from `tokens.css`, then those that are not tokens (each says where it is from).
pub mod size {
    pub const CONTROL: f32 = 32.0;
    pub const ROW: f32 = 32.0;
    pub const SIDEBAR: f32 = 240.0;
    pub const CONTENT: f32 = 640.0;
    pub const PANEL: f32 = 384.0;
    pub const STROKE: f32 = 1.0;
    pub const FOCUS_RING: f32 = 2.0;
    // Not tokens:
    /// `.is-focus { outline-offset: 2px }` from `components.css`.
    pub const FOCUS_OFFSET: f32 = 2.0;
    /// `.ibid svg.ic` from `components.css`.
    pub const ICON: f32 = 16.0;
    /// `.sidebar .brand svg` from `components.css`.
    pub const BRAND: f32 = 24.0;
    /// `.nav-item { margin-bottom: 2px }` from `components.css`.
    pub const NAV_GAP: f32 = 2.0;
    /// `.composer .input { min-height: 48px }` from `components.css`.
    pub const INPUT_MIN: f32 = 48.0;
    /// `.empty { max-width: 56ch }` measured in Atkinson at 15 px.
    pub const EMPTY: f32 = 544.0;
    /// `.popup { width: 320px }` from `components.css`.
    pub const POPUP: f32 = 320.0;
    /// `.popup .list.is-scroll { max-height: 272px }`.
    pub const POPUP_LIST: f32 = 272.0;
    /// `.composer` grows up to 8 lines and then scrolls.
    pub const FIELD_LINES: usize = 8;
    /// `.btn.sm { height: 24px }` from `components.css`.
    pub const CONTROL_SM: f32 = 24.0;
    /// The narrowest content column the person can drag to: the field's widest bar (the three
    /// tagging hints, «Escolher modelo» and «Enviar», 605 measured) still fits on one line.
    pub const CONTENT_MIN: f32 = 608.0;
    /// `--bar-strip`: the chat's scroll bar, the strip the pointer hovers.
    pub const BAR_STRIP: f32 = 16.0;
    /// `--bar-thumb` at rest and `--bar-thumb-wide` under the pointer.
    pub const BAR_THUMB: f32 = 4.0;
    pub const BAR_THUMB_WIDE: f32 = 8.0;
    /// `--bar-thumb-min`: the shortest thumb, still easy to take.
    pub const BAR_THUMB_MIN: f32 = 32.0;
    /// `--bar-marks`: the room the month marks need right of the content column; with less, none.
    pub const BAR_MARKS: f32 = 96.0;
    /// `.width-handle { width: 8px }`: the hit area of each edge of the content column.
    pub const WIDTH_HANDLE: f32 = 8.0;
    /// `.msg { grid-template-columns: 48px … }`: the time column.
    pub const TIME: f32 = 48.0;
    /// `.nav-item .count { width: 32px }`.
    pub const COUNT: f32 = 32.0;
    /// `.spin { width: 12px }`.
    pub const SPIN: f32 = 12.0;
    /// `.thumb { width: 96px; height: 64px }`.
    pub const THUMB_W: f32 = 96.0;
    pub const THUMB_H: f32 = 64.0;
    /// The thumbnail of an image an item's row cites: the same 3:2, half the size.
    pub const SHOT_W: f32 = 48.0;
    pub const SHOT_H: f32 = 32.0;
    /// `.thumb .x { width: 20px; top: -8px; right: -8px }`, with the × at 12.
    pub const THUMB_X: f32 = 20.0;
    pub const THUMB_X_OUT: f32 = 8.0;
    pub const THUMB_X_ICON: f32 = 12.0;
    /// `.sidebar .status { line-height: 24px }`: the status line.
    pub const STATUS: f32 = 24.0;
    /// `.banner`: minimum height.
    pub const BANNER: f32 = 40.0;
    /// `.diff > div { padding: 2px … }`.
    pub const DIFF_PAD: f32 = 2.0;
    /// `.topbar { height: 48px }`: the top strip of the narrow window.
    pub const TOPBAR: f32 = 48.0;
    /// Below this width the sidebar turns into the top strip (plan 3, step 10).
    pub const NARROW: f32 = 960.0;
    /// The smallest window: 720×480.
    pub const MIN_WINDOW: (f32, f32) = (720.0, 480.0);
    /// `.scrim.is-top { padding-top: 96px }`: the search list pinned to the top.
    pub const SCRIM_TOP: f32 = 96.0;
    /// `.field.is-area { height: 192px }`: the text area.
    pub const AREA: f32 = 192.0;
    /// `.field.is-area.is-tall { height: 400px }` (160 in `.settings-narrow`): the guidance editor.
    pub const AREA_TALL: f32 = 400.0;
    pub const AREA_TALL_NARROW: f32 = 160.0;
    /// `.settings-split > .sections { width: 192px }` and `> .body { width: 560px }`.
    pub const SECTIONS: f32 = 192.0;
    pub const SETTINGS_BODY: f32 = 560.0;
    /// `.ffield .seg { width: 320px }`: the model toggle in settings.
    pub const TOGGLE: f32 = 320.0;
    /// `.page-head h1 .ic`: the icon next to the project name.
    pub const PAGE_ICON: f32 = 20.0;
    /// `.item .meta { max-width: 40% }`: the end of an item row.
    pub const ITEM_META: f32 = 0.4;
    /// The kind column under an open issue (`.item .kindw`, 56 on board `projeto/02`).
    pub const KIND_COL: f32 = 56.0;
    /// `.pick .list { height: 320px }`: the repository list of «Novo projeto».
    pub const PICK_LIST: f32 = 320.0;
    /// «Novo projeto» (both tabs, every state) and «Vincular repositórios»: one height each, so
    /// nothing under the title moves; the list takes what the failures leave.
    pub const NP_DIALOG: f32 = 632.0;
    /// The bar under the guidance field: room for the two-line «Não salvo» row.
    pub const GUIDANCE_BAR: f32 = 48.0;
    pub const GUIDANCE_SAVE: f32 = 160.0;
    /// «Salvar» of the item's edit, in every state and both languages.
    pub const EDIT_SAVE: f32 = 160.0;
    pub const NP_LINK_DIALOG: f32 = 580.0;
    /// `.seg { height: 40px }`: the control for the two ways of «Novo projeto».
    pub const SEG: f32 = 40.0;
    /// The page's «Por tipo» | «Por data» toggle: both labels whole in either language.
    pub const ORDER_SEG: f32 = 176.0;
    /// The colour popover (board `projeto/cor`): one width with the swatches and with «Outra cor…».
    pub const COLORS: f32 = 376.0;
    /// The list «2 repositórios» opens.
    pub const REPO_LIST: f32 = 376.0;
    /// The box for what failed in «Novo projeto»: scrolls past this, and the list stays in view.
    pub const FAILS: f32 = 120.0;
    /// `.popup.is-palette .filter { height: 48px }`: the search field.
    pub const PALETTE_FILTER: f32 = 48.0;
    /// `.popup.is-palette .list.is-scroll { max-height: 416px }`.
    pub const PALETTE_LIST: f32 = 416.0;
    /// `.popup.is-palette .opt .kindw { width: 80px }`: the item kind column.
    pub const KIND_W: f32 = 80.0;
    /// The kind tag at the start of a «Por data» row: the widest word in either language fits.
    pub const KIND_SLOT: f32 = 96.0;
    /// `.popup.is-palette .opt .meta { max-width: 200px }`: the projects of an item.
    pub const PALETTE_META: f32 = 200.0;
}

/// `--motion-*`, in milliseconds (the runtime zeroes them under "reduce motion").
pub mod motion {
    pub const QUICK: f32 = 89.0;
    pub const FAST: f32 = 144.0;
    pub const MEDIUM: f32 = 233.0;
}

/// Size/line height; weights only 400 and 600.
pub mod type_ {
    use super::TextStyle;
    pub const REGULAR: f32 = 400.0;
    pub const STRONG: f32 = 600.0;
    pub const SMALL: TextStyle = TextStyle::new(13.0, REGULAR).lh(20.0);
    pub const BODY: TextStyle = TextStyle::new(15.0, REGULAR).lh(24.0);
    pub const TITLE: TextStyle = TextStyle::new(20.0, STRONG).lh(32.0);
    pub const DISPLAY: TextStyle = TextStyle::new(32.0, STRONG).lh(40.0);
    pub const MONO: TextStyle = TextStyle::new(13.0, REGULAR).mono().lh(20.0);
    // Sizes specific to `components.css`.
    /// `.kbd`, `.nav-item .count`: 11/16 mono.
    pub const KBD: TextStyle = TextStyle::new(11.0, REGULAR).mono().lh(16.0);
    /// `.tag`: 12/20.
    pub const TAG: TextStyle = TextStyle::new(12.0, REGULAR).lh(20.0);
    /// `.hint`, `.day`: 12/16.
    pub const HINT: TextStyle = TextStyle::new(12.0, REGULAR).lh(16.0);
    /// `.item .meta`: 13/24, on the line of a 15/24 name.
    pub const META: TextStyle = TextStyle::new(13.0, REGULAR).lh(24.0);
    /// `.sidebar .status`: 12/24.
    pub const STATUS: TextStyle = TextStyle::new(12.0, REGULAR).lh(24.0);
    /// `.popup .opt .num`: 12/20 mono.
    pub const NUM: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(20.0);
    /// `.msg .time`: 12/24 mono.
    pub const TIME: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(24.0);
    /// `.nav-group`: 11/16, upper case, .04em spacing.
    pub const GROUP: TextStyle = TextStyle::new(11.0, REGULAR).lh(16.0);
    /// `.nav-group` in upper case: `letter-spacing: .04em` at 11 px.
    pub const GROUP_UPPER: TextStyle = GROUP.tracking(11.0 * 0.04);
    /// `.item .meta`, `.item .kindw`: 13 on the 24 line of the text next to them.
    pub const ITEM_META: TextStyle = TextStyle::new(13.0, REGULAR).lh(24.0);
    /// `.item .num`: 12/24 mono.
    pub const ITEM_NUM: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(24.0);
    /// `.group-head .count`: 12/20 mono.
    pub const COUNT: TextStyle = TextStyle::new(12.0, REGULAR).mono().lh(20.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each `--name: value;` of a stretch of `tokens.css`, without comments.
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

    /// `--color-x-y: #hex;` of a block, as (`x_y`, `#hex`).
    fn colors(block: &str) -> Vec<(String, String)> {
        decls(block)
            .into_iter()
            .filter_map(|(n, v)| Some((n.strip_prefix("color-")?.replace('-', "_"), v)))
            .collect()
    }

    /// A role written as `var(--color-x)` takes the value of `x` in the same block.
    fn resolved(roles: Vec<(String, String)>) -> Vec<(String, String)> {
        roles
            .iter()
            .map(|(n, v)| {
                let target = v
                    .strip_prefix("var(--color-")
                    .and_then(|r| r.strip_suffix(')'))
                    .map(|r| r.replace('-', "_"));
                let v = match target {
                    Some(t) => roles
                        .iter()
                        .find(|(m, _)| *m == t)
                        .unwrap_or_else(|| panic!("--color-{n} points to a missing role"))
                        .1
                        .clone(),
                    None => v.clone(),
                };
                (n.clone(), v)
            })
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
            ("bar-strip", size::BAR_STRIP),
            ("bar-thumb", size::BAR_THUMB),
            ("bar-thumb-wide", size::BAR_THUMB_WIDE),
            ("bar-thumb-min", size::BAR_THUMB_MIN),
            ("bar-marks", size::BAR_MARKS),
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
            "bar-",
            "stroke",
            "focus-ring",
            "motion-",
        ];
        let mut css: Vec<(String, f32)> = Vec::new();
        for (name, value) in decls(include_str!("../../../design/guia/tokens.css")) {
            // The first one counts: the second is the "reduce motion" block.
            if prefixes.iter().any(|p| name.starts_with(p)) && !css.iter().any(|(n, _)| *n == name)
            {
                let number = value.trim_end_matches("px").trim_end_matches("ms");
                css.push((
                    name,
                    number
                        .parse()
                        .unwrap_or_else(|_| panic!("number in {value}")),
                ));
            }
        }
        assert_eq!(css.len(), ours.len(), "tokens in the CSS: {css:?}");
        for (name, value) in &css {
            let mine = ours
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("no constant for --{name}"));
            assert_eq!(mine.1, *value, "--{name}");
        }
    }

    /// The colour pattern the code writes, if it writes one. `from_rgba(` and
    /// `raster_rgba_contain(` are image bytes, not colour, and `ProjectColor` is the core's name
    /// of a choice (its colour comes from `Theme::project`): they are removed before searching.
    fn writes_colour(code: &str) -> Option<&'static str> {
        let code = code
            .replace("from_rgba(", "")
            .replace("raster_rgba_contain(", "")
            .replace("ProjectColor", "");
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
            "t.project(ProjectColor::Teal)",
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
                    let code = crate::tests::code_outside_tests(&text);
                    if let Some(pattern) = writes_colour(code) {
                        panic!("{} writes a colour ({pattern})", path.display());
                    }
                }
            }
        }
        assert!(seen > 3, "read the files in src: {seen}");
    }

    #[test]
    fn every_colour_role_of_tokens_css_is_a_field_with_the_same_value() {
        let css = include_str!("../../../design/guia/tokens.css");
        let dark_at = css.find("[data-theme=\"dark\"]").expect("dark block");
        let (light, dark) = css.split_at(dark_at);
        let dark = &dark[..dark.find('}').unwrap()];
        let (light, dark) = (resolved(colors(light)), resolved(colors(dark)));
        assert_eq!(light.len(), ROLES.len(), "roles in light: {light:?}");
        assert_eq!(dark.len(), ROLES.len(), "roles in dark: {dark:?}");
        for (role, hex) in &light {
            let field = ROLES
                .iter()
                .find(|r| r.0 == role)
                .unwrap_or_else(|| panic!("no field for --color-{role}"));
            assert_eq!(field.1, hex, "light: {role}");
        }
        for (role, hex) in &dark {
            let field = ROLES
                .iter()
                .find(|r| r.0 == role)
                .unwrap_or_else(|| panic!("no field for --color-{role}"));
            assert_eq!(field.2, hex, "dark: {role}");
        }
    }

    /// WCAG relative luminance of an opaque `#rrggbb`.
    fn luminance(hex: &str) -> f64 {
        let c = |i: usize| {
            let v = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * c(1) + 0.7152 * c(3) + 0.0722 * c(5)
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The command block reads as code: its ground is darker than the page in both themes and
    /// clearly apart from it (1.25:1 in light; in dark, darker than the page cannot reach 1.25 —
    /// black is 1.18 — so at least 1.15), with the command at 7:1 or more.
    #[test]
    fn the_code_ground_stands_apart_from_the_page() {
        let role = |name: &str| ROLES.iter().find(|r| r.0 == name).unwrap();
        let (code, page, ink) = (role("code_bg"), role("surface"), role("text"));
        assert!(luminance(code.1) < luminance(page.1) && luminance(code.2) < luminance(page.2));
        assert!(
            contrast(code.1, page.1) >= 1.25,
            "light: {}",
            contrast(code.1, page.1)
        );
        assert!(
            contrast(code.2, page.2) >= 1.15,
            "dark: {}",
            contrast(code.2, page.2)
        );
        assert!(contrast(code.1, ink.1) >= 7.0 && contrast(code.2, ink.2) >= 7.0);
    }

    #[test]
    fn each_project_colour_is_its_own_token_of_tokens_css() {
        let css = include_str!("../../../design/guia/tokens.css");
        let dark_at = css.find("[data-theme=\"dark\"]").expect("dark block");
        let (light, dark) = css.split_at(dark_at);
        let dark = &dark[..dark.find('}').unwrap()];
        for (is_dark, block) in [(false, light), (true, dark)] {
            let roles = resolved(colors(block));
            for c in ibid_core::model::ProjectColor::ALL {
                let name = format!("project_{}", c.word());
                let hex = &roles
                    .iter()
                    .find(|(n, _)| *n == name)
                    .unwrap_or_else(|| panic!("no --color-project-{}", c.word()))
                    .1;
                assert_eq!(
                    theme(is_dark).project(c).hex(),
                    rune::hex(hex).unwrap().hex(),
                    "{c:?}, dark: {is_dark}"
                );
            }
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
        // The ring, the last colour of each, in light and dark.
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
