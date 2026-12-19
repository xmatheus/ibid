//! Para onde a janela vai: o único código que troca `State::screen` depois de abrir, e o `Esc`
//! da janela inteira.

use ibid_core::ids::{EntityId, MessageId};
use rune::{Key, KeyEvent, Tx};

use crate::screens::project::{self, ProjectScreen};
use crate::state::{Screen, State};

/// Um destino da barra lateral (ou de um link que leva a uma tela).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest {
    Chat,
    /// O chat, com o foco nesta mensagem.
    ChatAt(MessageId),
    /// A página de "Notas sem projeto".
    Inbox,
    Project(EntityId),
}

/// Vai para `to`: fecha a barra lateral aberta por cima, o menu, o diálogo e a lista de `#`,
/// pede a página ao trabalhador e põe o foco no campo de escrever (que está em toda tela), não
/// de volta no botão da barra. Da tela de erro do banco, nada.
pub fn go(s: &mut State, tx: &mut Tx, to: Dest) {
    if !s.screen.live() {
        return;
    }
    let c = &mut s.chat;
    c.shell.drawer = false;
    c.stream.menu = None;
    c.stream.purge = None;
    c.composer.popup = None;
    s.screen = match to {
        Dest::Chat | Dest::ChatAt(_) => Screen::Chat,
        Dest::Inbox => Screen::Project(Box::new(ProjectScreen::new(None, String::new()))),
        Dest::Project(id) => {
            let name = c
                .shell
                .projects
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            Screen::Project(Box::new(ProjectScreen::new(Some(id), name)))
        }
    };
    project::refresh(s);
    match to {
        Dest::ChatAt(id) => tx.focus_when_shown(format!("msg-{}", id.0), true),
        _ => tx.focus("field", false),
    }
}

/// `Esc` da janela inteira, depois dos atalhos que já existem: o que está aberto por cima (o
/// menu "mais", o diálogo, a barra lateral) fecha sozinho e devolve o foco a quem o abriu; a
/// lista de `#` e `@` fecha até a consulta mudar; o campo de uma resposta volta às opções. Com
/// nada disso, o cursor vai para o campo de escrever.
pub fn escape(s: &mut State, tx: &mut Tx) -> bool {
    if !s.screen.live() {
        return false;
    }
    let c = &mut s.chat;
    // Abertos por cima, com o Esc deles: o Rune os fecha e devolve o foco.
    if c.stream.menu.is_some() || c.stream.purge.is_some() || c.shell.drawer {
        return false;
    }
    // Outro campo (a resposta de uma pergunta) tem o seu Esc.
    if tx.text_focused() && tx.focused() != Some("field") {
        return false;
    }
    if crate::view::popup::shown(c).is_some() {
        if let Some(p) = &mut c.composer.popup {
            p.closed_at = Some(p.at.query.clone());
        }
        return true;
    }
    tx.focus("field", false);
    true
}

/// As teclas da janela inteira (`App::on_key_capture`): `Ctrl Z` e `Ctrl Shift Z`, depois `Esc`.
pub fn keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if crate::view::actions::undo_key(s, ev, tx) {
        return true;
    }
    if !ev.mods.is_empty() {
        return false;
    }
    match ev.key {
        Key::Escape => escape(s, tx),
        // Enter na mensagem com o foco (não num controle dela) abre ou fecha o cartão.
        Key::Enter => {
            let id = s
                .screen
                .live()
                .then_some(s.chat.stream.on_message)
                .flatten();
            id.is_some_and(|id| crate::view::stream::toggle(&mut s.chat, id))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use ibid_core::ids::EntityId;
    use rune::{Key, Mods, Runtime};

    use super::{Dest, go};
    use crate::sample::{Notes, board_01, page};
    use crate::state::{Screen, State};
    use crate::testing::{
        CTRL, chat_of, chat_rt, chat_state, click, el, press, rt_sized, tab_to, text_of, typ,
    };
    use crate::worker::{Event, Job, Worker};

    fn focused(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    fn to(rt: &mut Runtime<State>, dest: Dest) {
        rt.update(move |s, tx| go(s, tx, dest));
        rt.frame(0.016);
    }

    fn project_named(rt: &Runtime<State>, name: &str) -> EntityId {
        chat_of(rt)
            .shell
            .projects
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("sem o projeto {name}"))
            .id
    }

    fn open_project(rt: &Runtime<State>) -> Option<Option<EntityId>> {
        match &rt.state.screen {
            Screen::Project(p) => Some(p.id),
            _ => None,
        }
    }

    #[test]
    fn clicking_a_project_opens_it_and_selects_its_row() {
        let mut rt = chat_rt(board_01().chat());
        let api = project_named(&rt, "api");
        let row = format!("project-{}", api.0);
        assert!(
            el(&rt, "nav-chat").effective_fill.is_some(),
            "o chat aberto"
        );
        click(&mut rt, &row);
        // O fundo da linha que deixou de ser a aberta some com a transição.
        rt.frame(0.5);
        assert_eq!(open_project(&rt), Some(Some(api)));
        assert_eq!(
            text_of(&rt, "page-name"),
            "api",
            "o nome antes de a página chegar"
        );
        assert!(
            el(&rt, &row).effective_fill.is_some(),
            "a linha dele selecionada"
        );
        assert_eq!(
            el(&rt, "nav-chat").effective_fill,
            None,
            "só uma selecionada"
        );
        assert_eq!(
            focused(&rt).as_deref(),
            Some("field"),
            "o foco no campo da página"
        );
        assert!(rt.find("composer").is_some(), "o campo em toda tela");
        click(&mut rt, "nav-chat");
        rt.frame(0.5);
        assert!(matches!(rt.state.screen, Screen::Chat));
        assert_eq!(el(&rt, &row).effective_fill, None);
    }

    #[test]
    fn in_the_narrow_window_choosing_a_destination_closes_the_drawer() {
        let mut rt = rt_sized(chat_state(board_01().chat()), (720.0, 480.0), false);
        let api = format!("project-{}", project_named(&rt, "api").0);
        click(&mut rt, "drawer-open");
        click(&mut rt, &api);
        assert!(rt.find("drawer-scrim").is_none(), "o clique fecha a barra");
        assert!(!chat_of(&rt).shell.drawer);
        assert_eq!(
            focused(&rt).as_deref(),
            Some("field"),
            "o foco vai para a página"
        );
        assert!(!el(&rt, "composer").inert);

        // Pelo teclado: o foco começa na linha da tela aberta; Enter na de "Notas sem projeto".
        click(&mut rt, "drawer-open");
        assert_eq!(focused(&rt).as_deref(), Some(api.as_str()));
        tab_to(&mut rt, "nav-inbox");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find("drawer-scrim").is_none());
        assert_eq!(open_project(&rt), Some(None));
        assert_eq!(focused(&rt).as_deref(), Some("field"));
    }

    #[test]
    fn the_inbox_row_opens_the_page_titled_notas_sem_projeto() {
        let mut rt = chat_rt(board_01().chat());
        click(&mut rt, "nav-inbox");
        rt.frame(0.5);
        assert_eq!(open_project(&rt), Some(None));
        assert_eq!(text_of(&rt, "page-name"), "Notas sem projeto");
        assert!(rt.find("page-icon-folder").is_some());
        assert!(rt.find("page-meta").is_none(), "sem linha de repositório");
        assert!(el(&rt, "nav-inbox").effective_fill.is_some());
        assert_eq!(el(&rt, "nav-chat").effective_fill, None);
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some("Escreva uma nota"),
            "nada é marcado nela"
        );
    }

    #[test]
    fn a_reply_for_a_project_already_left_is_dropped() {
        let notes = board_01();
        let mut rt = chat_rt(notes.chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let (api, infra) = (project_named(&rt, "api"), project_named(&rt, "infra"));
        to(&mut rt, Dest::Project(api));
        to(&mut rt, Dest::Project(infra));
        let asked: Vec<_> = inbox
            .try_iter()
            .filter(|(_, j)| matches!(j, Job::Project(_)))
            .collect();
        assert_eq!(
            asked.iter().map(|(_, j)| j.clone()).collect::<Vec<_>>(),
            [Job::Project(api), Job::Project(infra)]
        );
        let (first, second) = (asked[0].0, asked[1].0);
        let api_page = Box::new(page(&notes, api));
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Project(first, Some(api_page))));
        rt.frame(0.016);
        assert_eq!(
            text_of(&rt, "page-name"),
            "infra",
            "a página de api não entra"
        );
        assert!(rt.find("page-meta").is_none(), "nem a data dela");
        let infra_page = Box::new(page(&notes, infra));
        rt.update(move |s, tx| {
            crate::events::apply(s, tx, Event::Project(second, Some(infra_page)))
        });
        rt.frame(0.016);
        assert_eq!(text_of(&rt, "page-created"), "Criado em 20/11");
    }

    #[test]
    fn escape_with_nothing_open_focuses_the_field() {
        let mut rt = chat_rt(board_01().chat());
        tab_to(&mut rt, "nav-inbox");
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some("field"), "no chat");
        let api = project_named(&rt, "api");
        to(&mut rt, Dest::Project(api));
        tab_to(&mut rt, "nav-chat");
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some("field"), "numa página");
        // No campo, Esc não tira o foco dele.
        press(&mut rt, Key::Escape, Mods::default());
        assert_eq!(focused(&rt).as_deref(), Some("field"));
    }

    #[test]
    fn escape_closes_the_hash_list_first_and_the_field_keeps_the_caret() {
        let mut chat = board_01().chat();
        chat.composer.source = crate::sample::mentions();
        let mut rt = chat_rt(chat);
        click(&mut rt, "field");
        typ(&mut rt, "rever #");
        assert!(rt.find("popup").is_some());
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("popup").is_none(), "a lista fecha");
        assert_eq!(focused(&rt).as_deref(), Some("field"));
        assert_eq!(chat_of(&rt).composer.field.text, "rever #");
    }

    /// 56 mensagens: o Tab entra no fluxo uma vez só, na mais nova, passa pelos controles dela
    /// e vai para o campo; as setas andam entre as mensagens, Home e End vão às pontas e Enter
    /// abre ou fecha o cartão.
    #[test]
    fn the_stream_is_one_tab_stop_and_arrows_walk_it() {
        let notes = Notes::new();
        notes.project("notas");
        for i in 0..56 {
            let reply = crate::sample::reply(
                &[crate::sample::item(
                    "task",
                    &format!("tarefa {i}: migração"),
                    &["notas"],
                )],
                &[],
                None,
            );
            notes.note(&format!("nota {i}: ação #notas"), Some(Ok(reply)));
        }
        let mut rt = chat_rt(notes.chat());
        let cards = &chat_of(&rt).stream.cards;
        let (first, prev, newest) = (
            cards[0].message.id,
            cards[cards.len() - 2].message.id,
            cards[cards.len() - 1].message.id,
        );
        let msg = |id: ibid_core::ids::MessageId| format!("msg-{}", id.0);
        // Do fim da barra lateral até o campo.
        let last_row = format!("project-{}", project_named(&rt, "notas").0);
        tab_to(&mut rt, &last_row);
        let mut walk = Vec::new();
        for _ in 0..60 {
            press(&mut rt, Key::Tab, Mods::default());
            let k = focused(&rt).expect("algo em foco");
            if k == "field" {
                break;
            }
            walk.push(k);
        }
        let newest_id = newest.0.to_string();
        assert_eq!(
            walk.first(),
            Some(&msg(newest)),
            "entra na mais nova: {walk:?}"
        );
        assert!(
            walk[1..].iter().all(|k| k.ends_with(&newest_id)),
            "depois, só os controles dela: {walk:?}"
        );
        assert!(walk.len() > 1 && walk.len() < 8, "{walk:?}");
        // Shift+Tab do campo volta à mensagem mais nova.
        press(
            &mut rt,
            Key::Tab,
            rune::Mods {
                shift: true,
                ..Mods::NONE
            },
        );
        assert_eq!(focused(&rt), Some(msg(newest)));
        assert!(
            crate::testing::drawn_ring(&rt, &format!("body-{newest_id}")),
            "o anel em volta do corpo"
        );
        press(&mut rt, Key::Up, Mods::default());
        assert_eq!(focused(&rt), Some(msg(prev)));
        press(&mut rt, Key::Home, Mods::default());
        assert_eq!(focused(&rt), Some(msg(first)));
        press(&mut rt, Key::End, Mods::default());
        assert_eq!(focused(&rt), Some(msg(newest)));
        // Enter fecha o cartão aberto da mais nova e abre de novo.
        let card = format!("result-{newest_id}");
        assert!(rt.find(&card).is_some(), "aberto");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find(&card).is_none(), "Enter fecha");
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find(&card).is_some(), "Enter abre");
        // Uma mais antiga abre com Enter.
        press(&mut rt, Key::Up, Mods::default());
        let older = format!("result-{}", prev.0);
        assert!(rt.find(&older).is_none());
        press(&mut rt, Key::Enter, Mods::default());
        assert!(rt.find(&older).is_some());
        let _ = CTRL;
    }

    #[test]
    fn a_selected_row_has_no_bar_on_its_side() {
        let mut rt = chat_rt(board_01().chat());
        let api = format!("project-{}", project_named(&rt, "api").0);
        let infra = format!("project-{}", project_named(&rt, "infra").0);
        click(&mut rt, &api);
        let row = el(&rt, &api);
        let [x, y, _, h] = row.rect;
        let on_edge: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| e.path != row.path && !row.path.starts_with(&format!("{}/", e.path)))
            .filter(|e| {
                let [ex, ey, ew, eh] = e.rect;
                ex < x + 4.0 && ex + ew > x && ey < y + h && ey + eh > y
            })
            .map(|e| (e.path, e.rect))
            .collect();
        assert!(on_edge.is_empty(), "{on_edge:?}");
        assert_eq!(row.border_color, None);
        let weight = |k: &str| el(&rt, &format!("{k}-label")).text_style.unwrap().weight;
        assert_eq!(weight(&api), weight(&infra), "o peso não muda");
        assert_eq!(el(&rt, &api).rect[0], el(&rt, &infra).rect[0]);
        assert_eq!(el(&rt, &api).rect[2], el(&rt, &infra).rect[2]);
    }
}
