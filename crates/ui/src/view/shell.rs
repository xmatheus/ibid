//! O que toda tela além da de erro mostra: a barra lateral (ou a faixa de cima, na janela
//! estreita), a faixa do modelo, a tela e o campo de escrever, um só para a janela.

use rune::{Cx, El, col, row};

use super::{banner, composer, sidebar};
use crate::i18n::T;
use crate::state::{Screen, State};
use crate::theme::{Theme, size, space};

pub(crate) fn frame(s: &State, t: &Theme, tr: &T, cx: &mut Cx<State>, main: El) -> El {
    let chat = &s.chat;
    let narrow = cx.window_width() < size::NARROW;
    // Numa página de projeto, a nota vai marcada com ele, e o campo diz isso.
    let placeholder = match &s.screen {
        Screen::Project(p) if !p.inbox() => tr.write_in(p.stored_name()),
        _ => tr.placeholder().to_owned(),
    };
    let column = col()
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .children(narrow.then(|| sidebar::topbar(t, tr, chat)))
        .children(banner::view(chat, t, tr))
        .child(main)
        .child(
            col()
                .items_center()
                .px(space::S24)
                .pt(space::S8)
                .pb(space::S16)
                .child(composer::view(chat, t, tr, cx, &placeholder)),
        );
    // Arquivos soltos em qualquer lugar da janela vão para o campo.
    row()
        .w_full()
        .h_full()
        .on_drop_files(crate::attach::dropped)
        .on_drop_hover(crate::attach::hover)
        .children((!narrow).then(|| sidebar::view(t, tr, s, false, cx.window_size().1)))
        .child(column)
}
