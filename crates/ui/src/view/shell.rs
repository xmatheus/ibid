//! O que toda tela além da de erro mostra: a barra lateral (ou a faixa de cima, na janela
//! estreita), a faixa do modelo, a tela e o campo de escrever, um só para a janela. Os ajustes
//! não têm o campo: a página vai até o fim da janela.

use rune::{Cx, El, col, row};

use super::{banner, composer, sidebar};
use crate::i18n::T;
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space};

/// Quantos caracteres do nome do projeto a dica do campo mostra: com a frase, cabe numa linha
/// do campo na janela mais estreita (720).
const NAME_IN_HINT: usize = 40;

pub(crate) fn frame(s: &State, t: &Theme, tr: &T, cx: &mut Cx<State>, main: El) -> El {
    let chat = &s.chat;
    let narrow = cx.window_width() < size::NARROW;
    // Numa página de projeto, a nota vai marcada com ele, e o campo diz isso.
    // O leitor de tela ouve o nome inteiro; a dica corta o nome longo para caber numa linha.
    let (label, placeholder) = match &s.screen {
        Screen::Project(p) if !p.inbox() => {
            let name = p.stored_name();
            // shortcut: corta por caracteres, não pela largura medida; trocar se a dica quebrar.
            let short = if name.chars().count() > NAME_IN_HINT {
                format!(
                    "{}…",
                    name.chars().take(NAME_IN_HINT - 1).collect::<String>()
                )
            } else {
                name.to_owned()
            };
            (tr.write_in(name), tr.write_in(&short))
        }
        _ => (tr.placeholder().to_owned(), tr.placeholder().to_owned()),
    };
    // Numa página de projeto: o resultado da nota escrita nela e, com o foco fora do campo, as
    // teclas das linhas no lugar das de marcar.
    let (sent, hints) = match &s.screen {
        Screen::Project(p) => (
            super::project::sent::line(s, p, t, tr),
            super::project::hints(s, p, t, tr),
        ),
        _ => (None, None),
    };
    let settings = matches!(s.screen, Screen::Settings(_));
    let column = col()
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .children(narrow.then(|| sidebar::topbar(t, tr, chat)))
        // Nos ajustes, ou com o cartão da primeira abertura no chat, a faixa de configurar
        // repetiria o que já está na tela.
        .children(banner::view(
            chat,
            t,
            tr,
            settings || (matches!(s.screen, Screen::Chat) && s.settings.first_run.is_some()),
        ))
        .child(main)
        .children((!settings).then(|| {
            col()
                .items_center()
                .px(space::S24)
                .pt(space::S8)
                .pb(space::S16)
                .children(sent.map(|l| col().w_full().max_w(size::CONTENT).child(l)))
                .child(composer::view(
                    chat,
                    t,
                    tr,
                    cx,
                    (&label, &placeholder, hints),
                    super::model_menu::button(s, t, tr),
                ))
        }));
    // Arquivos soltos em qualquer lugar da janela vão para o campo (nos ajustes, não há campo).
    let mut frame = row().w_full().h_full();
    if !settings {
        frame = frame
            .on_drop_files(crate::attach::dropped)
            .on_drop_hover(crate::attach::hover);
    }
    frame
        .children((!narrow).then(|| sidebar::view(t, tr, s, false, cx.window_size().1)))
        .child(column)
        // `.split`: o painel do item, na janela larga, numa coluna de 384 à direita.
        .children(
            s.panel
                .as_ref()
                .filter(|_| !narrow)
                .map(|p| super::item::view(s, p, t, tr, false)),
        )
}
