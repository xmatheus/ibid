use rune::{App, AppHandle, AppSpec};

use crate::compose::OpenError;
use crate::state::{Chat, Screen, State};

pub use crate::view::view;

pub const SIZE: (f32, f32) = (1280.0, 800.0);

/// Atkinson Hyperlegible Next e Mono, 400 e 600 (SIL OFL 1.1, `assets/fonts/OFL.txt`).
const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-SemiBold.ttf"),
];
pub const SANS: &str = "Atkinson Hyperlegible Next";
pub const MONO: &str = "Atkinson Hyperlegible Mono";

/// Estados com nome para `--snap --scene`, aplicados sobre o estado inicial.
type Scene = (&'static str, fn(&mut State));
const SCENES: &[Scene] = &[
    ("vazio", vazio),
    ("banco-nao-abre", banco_nao_abre),
    ("padrao", padrao),
    ("estados", estados),
];

/// Parte do board 07: substituída, texto longo cortado e 12 itens.
fn estados(s: &mut State) {
    s.screen = Screen::Chat(crate::sample::sheet_07().chat());
}

fn vazio(s: &mut State) {
    s.screen = Screen::Chat(Chat::default());
}

/// Board 01, das notas de exemplo em memória.
fn padrao(s: &mut State) {
    s.screen = Screen::Chat(crate::sample::board_01().chat());
}

fn banco_nao_abre(s: &mut State) {
    let path = (s.env)("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(".local/share/ibid/ibid.db");
    s.db = Some(path.clone());
    s.screen = Screen::Fatal(OpenError::NotADatabase {
        path,
        detail: "database disk image is malformed".into(),
    });
}

pub fn app(init: impl FnOnce(Option<AppHandle<State>>) -> State + 'static) -> App<State> {
    let app = App::new(AppSpec {
        scenes: SCENES,
        fonts: FONTS,
        families: (SANS, MONO),
        ..AppSpec::without_init("ibid", SIZE, view)
    })
    // As cores de tokens.css têm alfa pensado como no CSS.
    .srgb_blend(true);
    let handle = app.handle();
    app.init(move || init(Some(handle)))
}

#[cfg(test)]
mod tests {
    use super::SCENES;

    #[test]
    fn the_snapshot_scenes_exist() {
        let names: Vec<_> = SCENES.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, ["vazio", "banco-nao-abre", "padrao", "estados"]);
    }
}
