use rune::{App, AppHandle, AppSpec};

use crate::compose::OpenError;
use crate::state::{Screen, State};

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
    #[cfg(any(test, feature = "scenes"))]
    ("padrao", padrao),
    #[cfg(any(test, feature = "scenes"))]
    ("estados", estados),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-lista", campo_lista),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-issues", campo_issues),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-criar", campo_criar),
    #[cfg(any(test, feature = "scenes"))]
    ("campo-marcacoes", campo_marcacoes),
];

#[cfg(any(test, feature = "scenes"))]
/// O board 01 com `texto` no campo, o cursor no fim e a lista de exemplo.
fn com_campo(s: &mut State, texto: &str) {
    let mut chat = crate::sample::board_01().chat();
    chat.source = crate::sample::mentions();
    chat.field = rune::TextEdit::new(texto).rich();
    chat.field.set_caret(texto.len());
    chat.field.focused = true;
    crate::view::composer::sync_popup(&mut chat);
    s.screen = Screen::Chat(Box::new(chat));
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com resultados": a lista de `#` aberta acima do cursor.
fn campo_lista(s: &mut State) {
    com_campo(s, "reunião do #");
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# com resultados": dois projetos, as issues e o PR.
fn campo_issues(s: &mut State) {
    com_campo(s, "rever o #");
    if let Screen::Chat(chat) = &mut s.screen {
        chat.source.projects.truncate(2);
        chat.popup = None;
        crate::view::composer::sync_popup(chat);
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "# sem resultado".
fn campo_criar(s: &mut State) {
    com_campo(s, "levantamento para o #relat");
}

#[cfg(any(test, feature = "scenes"))]
/// Board 07, "Várias linhas, com marcações".
fn campo_marcacoes(s: &mut State) {
    use crate::sample::{MARIA, SITE};
    com_campo(s, "reunião com a ");
    if let Screen::Chat(chat) = &mut s.screen {
        let f = &mut chat.field;
        f.insert_pill(format!("@{MARIA}"), &format!("@{MARIA}"));
        f.insert(":\n- lançamento em março no ");
        f.insert_pill(format!("#{SITE}"), &format!("#{SITE}"));
        f.insert("\n- formulário antigo fica no ar até lá");
        chat.popup = None;
    }
}

#[cfg(any(test, feature = "scenes"))]
/// Parte do board 07: texto longo cortado, os 12 itens abertos com 3 e a substituída.
fn estados(s: &mut State) {
    let mut chat = crate::sample::sheet_07().chat();
    let ata = chat
        .cards
        .iter()
        .find(|c| c.lines.len() == 12)
        .map(|c| c.message.id);
    chat.expanded.extend(ata);
    s.screen = Screen::Chat(Box::new(chat));
}

fn vazio(s: &mut State) {
    s.screen = Screen::Chat(Box::default());
}

#[cfg(any(test, feature = "scenes"))]
/// Board 01, das notas de exemplo em memória.
fn padrao(s: &mut State) {
    s.screen = Screen::Chat(Box::new(crate::sample::board_01().chat()));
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
        assert_eq!(
            names,
            [
                "vazio",
                "banco-nao-abre",
                "padrao",
                "estados",
                "campo-lista",
                "campo-issues",
                "campo-criar",
                "campo-marcacoes"
            ]
        );
    }
}
