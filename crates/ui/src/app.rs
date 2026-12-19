use rune::{App, AppHandle, AppSpec};

use crate::scenes::SCENES;
use crate::state::State;

pub use crate::view::view;

pub const SIZE: (f32, f32) = (1280.0, 800.0);

/// Atkinson Hyperlegible Next e Mono, 400 e 600 (SIL OFL 1.1, `assets/fonts/OFL.txt`).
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
    // As cores de tokens.css têm alfa pensado como no CSS.
    .srgb_blend(true)
    // Ctrl Z e Ctrl Shift Z: do campo de escrever, ou da mensagem mais nova (`undo_key`); Esc
    // volta ao campo de escrever.
    .on_key_capture(crate::nav::keys)
    // Fechar com uma nota ainda sendo guardada espera por ela.
    .on_quit_request_with_reason(crate::events::quit_request)
    // Ao fechar, as notas já enviadas são gravadas antes de o processo sair.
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
                "pergunta",
                "pergunta-texto",
                "desfeita",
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
                "projeto-issues",
                "projeto-a-mao",
                "projeto-estreita",
                "projeto-estados",
                "projeto-cancelando",
                "sem-projeto",
                "ajustes",
                "ajustes-estreita",
                "ajustes-nenhum-programa",
                "ajustes-orientacoes-mudou",
                "ajustes-orientacoes-guardado",
                "ajustes-orientacoes-falhou",
                "ajustes-sem-gh",
                "ajustes-sem-conta",
                "ajustes-copiado",
                "ajustes-carregando",
                "ajustes-procurando",
                "modelo-menu",
                "modelo-menu-organizando",
                "modelo-sem-programa",
                "primeira-abertura",
                "primeira-abertura-nenhum",
                "rodape-sem-rede",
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
                "item-historico-ano-que-vem",
                "ligar-desmarcado",
                "novo-projeto-falhas-10",
                "ligar-sumido",
                "novo-projeto-mesmo-nome",
            ]
        );
    }
}
