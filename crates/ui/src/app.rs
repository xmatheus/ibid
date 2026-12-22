use rune::{App, AppHandle, AppSpec};

use crate::scenes::SCENES;
use crate::state::State;

pub use crate::view::view;

pub const SIZE: (f32, f32) = (1280.0, 800.0);

/// Atkinson Hyperlegible Next and Mono, 400 and 600 (SIL OFL 1.1, `assets/fonts/OFL.txt`).
pub(crate) const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleNext-SemiBold.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-Regular.ttf"),
    include_bytes!("../assets/fonts/AtkinsonHyperlegibleMono-SemiBold.ttf"),
];
pub const SANS: &str = "Atkinson Hyperlegible Next";
pub const MONO: &str = "Atkinson Hyperlegible Mono";

pub fn app(init: impl FnOnce(Option<AppHandle<State>>) -> State + 'static) -> App<State> {
    let app = App::new(AppSpec {
        scenes: SCENES,
        fonts: FONTS,
        families: (SANS, MONO),
        poll: Some(crate::events::poll),
        min_size: Some(crate::theme::size::MIN_WINDOW),
        ..AppSpec::without_init("ibid", SIZE, view)
    })
    // The colors of tokens.css have alpha meant as in CSS.
    .srgb_blend(true)
    // Ctrl Z and Ctrl Shift Z: from the compose field, or from the newest message (`undo_key`); Esc
    // goes back to the compose field.
    .on_key_capture(crate::nav::keys)
    // Closing while a note is still being saved waits for it.
    .on_quit_request_with_reason(crate::events::quit_request)
    // On close, the notes already sent are written before the process exits.
    .on_quit_cleanup(crate::events::QUIT_WAIT, crate::events::close_worker);
    let handle = app.handle();
    app.init(move || init(Some(handle)))
}

#[cfg(test)]
mod tests {
    use crate::scenes::SCENES;

    #[test]
    fn the_snapshot_scenes_exist() {
        let names: Vec<_> = SCENES.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            [
                "vazio",
                "banco-nao-abre",
                "ja-aberto",
                "padrao",
                "estados",
                "campo-lista",
                "campo-issues",
                "campo-criar",
                "campo-marcacoes",
                "organizando",
                "campo-imagens",
                "campo-soltar",
                "imagem-enviada",
                "imagem-aberta",
                "imagem-aberta-varias",
                "pergunta",
                "pergunta-texto",
                "desfeita",
                "excluidos",
                "excluidos-vazio",
                "pendencias",
                "pendencias-vazia",
                "pendencias-lendo",
                "pendencias-nao-lida",
                "pendencias-concluida",
                "pendencias-responder",
                "nao-desfeita",
                "apagar",
                "descartada",
                "github-lendo",
                "github-lido",
                "github-falhou",
                "github-renomeado",
                "sem-modelo",
                "deslogado",
                "sem-resposta",
                "sem-programa",
                "sem-rede",
                "vencida",
                "campo-github-fora",
                "barra-aberta",
                "barra-aberta-faixa",
                "barra-aberta-renomeados",
                "campo-renomeados",
                "fechando",
                "projeto-vazio",
                "projeto-a-mao-vazio",
                "projeto",
                "projeto-carregando",
                "projeto-issues",
                "projeto-issue-menu",
                "projeto-por-data",
                "projeto-imagens",
                "projeto-menu",
                "projeto-repo-menu",
                "projeto-repo-lista",
                "projeto-concluida",
                "projeto-responder",
                "projeto-vencida",
                "projeto-renomear",
                "projeto-excluir",
                "projeto-a-mao",
                "projeto-estreita",
                "projeto-estados",
                "projeto-cancelando",
                "sem-projeto",
                "ajustes-modelo",
                "ajustes-orientacoes",
                "ajustes-github",
                "ajustes-dados",
                "ajustes-aparencia",
                "ajustes-carregando",
                "ajustes-procurando",
                "ajustes-nenhum-programa",
                "ajustes-deslogado",
                "ajustes-orientacoes-guardado",
                "ajustes-orientacoes-falhou",
                "ajustes-sem-gh",
                "ajustes-sem-conta",
                "modelo-menu",
                "ajustes-modelo-longa",
                "modelo-menu-organizando",
                "modelo-sem-programa",
                "primeira-abertura",
                "primeira-abertura-nenhum",
                "rodape-sem-rede",
                "rodape-gh-quebrado",
                "ainda-organizando",
                "cancelando",
                "cancelada",
                "busca",
                "busca-vazia",
                "busca-estreita",
                "busca-nada",
                "busca-muitos",
                "busca-pessoa",
                "busca-nao-valem",
                "mover",
                "mover-filtro",
                "mover-criar",
                "mover-muitos",
                "mover-dois-1",
                "mover-dois-2",
                "movido",
                "nao-movido",
                "desfeita-depois-de-mover",
                "novo-projeto",
                "novo-projeto-nome-errado",
                "novo-projeto-existe",
                "novo-projeto-github",
                "novo-projeto-escolhidos",
                "novo-projeto-contas",
                "novo-projeto-lendo",
                "novo-projeto-sem-gh",
                "novo-projeto-sem-conta",
                "novo-projeto-falhou",
                "novo-projeto-parcial",
                "novo-projeto-falhas-6",
                "novo-projeto-falhas-30",
                "ligar-repositorios",
                "item",
                "item-estreita",
                "item-no-chat",
                "item-dois-projetos",
                "item-substituida",
                "item-concluida",
                "item-desfeita",
                "item-pendente",
                "item-longo",
                "item-historico",
                "item-mover",
                "item-nao-concluida",
                "item-concluida-agora",
                "item-movida",
                "item-copia-movida",
                "item-movimento-desfeito",
                "item-editando",
                "item-editada-agora",
                "item-pagina-longa",
                "item-pagina-editando",
                "item-pagina-editada-agora",
                "item-excluida-agora",
                "item-pagina",
                "item-historico-ano-que-vem",
                "ligar-desmarcado",
                "novo-projeto-falhas-10",
                "ligar-sumido",
                "novo-projeto-mesmo-nome",
                "cores-barra",
                "cor-projeto",
                "cor-outra",
                "cor-projeto-estreita",
                "menu-projeto-barra",
                "barra-recolhida",
                "barra-recolhida-item",
                "projeto-grupo-fechado",
                "ajustes-procurando-de-novo",
                "largura-arrastando",
                "largura-minima",
                "largura-maxima",
                "barra-datas",
                "barra-datas-marcas",
                "barra-datas-arrastando",
                "barra-datas-cabe",
            ]
        );
    }
}
