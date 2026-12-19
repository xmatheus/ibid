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
    /// Os ajustes.
    Settings,
    /// «Novo projeto», aberto por cima da tela atual (a tela não muda).
    NewProject,
}

/// Vai para `to`: fecha a barra lateral aberta por cima, o menu, o diálogo e a lista de `#`,
/// pede a página ao trabalhador e põe o foco no campo de escrever (que está em toda tela), não
/// de volta no botão da barra. Da tela de erro do banco, nada.
pub fn go(s: &mut State, tx: &mut Tx, to: Dest) {
    if !s.screen.live() {
        return;
    }
    s.picker = None;
    s.panel = None;
    // O menu do botão ao lado de «Enviar» não fica aberto sem o botão (os ajustes não o têm).
    s.settings
        .model_menu
        .take_if(|m| *m == crate::screens::settings::MenuFrom::Field);
    // «Ver no chat» de antes para de procurar: a pessoa foi para outro lugar.
    s.chat.stream.seeking = None;
    let c = &mut s.chat;
    c.shell.drawer = false;
    c.stream.menu = None;
    c.stream.purge = None;
    c.composer.popup = None;
    if to == Dest::NewProject {
        crate::screens::new_project::open(s, tx, crate::screens::new_project::Purpose::Create);
        return;
    }
    // A página que já está aberta fica como está (o que foi lido, a nota escrita nela): só pede
    // de novo.
    let same = match (&s.screen, to) {
        (Screen::Project(p), Dest::Project(id)) => p.id == Some(id),
        (Screen::Project(p), Dest::Inbox) => p.id.is_none(),
        (Screen::Settings(_), Dest::Settings) => true,
        _ => false,
    };
    if same {
        project::refresh(s);
        if to == Dest::Settings {
            crate::screens::settings::refresh(s);
        }
        focus_home(s, tx);
        return;
    }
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
        Dest::Settings => Screen::Settings(Box::default()),
        Dest::NewProject => return,
    };
    project::refresh(s);
    if to == Dest::Settings {
        crate::screens::settings::open(s);
    }
    match to {
        Dest::ChatAt(id) => seek(s, tx, id),
        _ => focus_home(s, tx),
    }
}

/// Onde o foco volta (abrir uma tela, Esc): o campo de escrever; nos ajustes, que não têm
/// campo, o primeiro controle da página.
pub(crate) fn focus_home(s: &State, tx: &mut Tx) {
    if matches!(s.screen, Screen::Settings(_)) {
        tx.focus_next_in("page", false);
    } else {
        tx.focus("field", false);
    }
}

/// O foco na mensagem `id`, à vista. Mais antiga que as carregadas: as anteriores são pedidas,
/// página a página (`seek_more`), até ela chegar.
fn seek(s: &mut State, tx: &mut Tx, id: MessageId) {
    let key = format!("msg-{}", id.0);
    tx.focus_when_shown(key.clone(), true);
    tx.scroll_into_view(key);
    let stream = &mut s.chat.stream;
    if stream.cards.iter().any(|c| c.message.id == id) || !stream.more_above {
        stream.seeking = None;
        return;
    }
    stream.seeking = Some(id);
    let first = stream.cards.first().map(|c| c.message.id);
    if let (false, Some(first), Some(w)) = (stream.loading_older, first, &s.worker)
        && w.send(crate::worker::Job::LoadOlder(first)).is_ok()
    {
        stream.loading_older = true;
    }
}

/// Chegaram as mensagens anteriores: se «Ver no chat» procura uma delas, pede mais ou a mostra.
pub fn seek_more(s: &mut State, tx: &mut Tx) {
    if let Some(id) = s.chat.stream.seeking {
        seek(s, tx, id);
    }
}

/// Vai para os ajustes com o foco em `key`: o controle que resolve o que a faixa disse.
pub fn settings_at(s: &mut State, tx: &mut Tx, key: &str) {
    go(s, tx, Dest::Settings);
    tx.focus_when_shown(key, true);
}

/// `Esc` da janela inteira, depois dos atalhos que já existem: a busca fecha primeiro; o que está aberto por cima (o
/// menu "mais", o diálogo, a barra lateral) fecha sozinho e devolve o foco a quem o abriu; a
/// lista de `#` e `@` fecha até a consulta mudar; o campo de uma resposta volta às opções. Com
/// nada disso, o cursor vai para o campo de escrever.
pub fn escape(s: &mut State, tx: &mut Tx) -> bool {
    if !s.screen.live() {
        return false;
    }
    // A lista de projetos fecha antes de tudo (ou volta ao primeiro passo).
    if s.picker.is_some() {
        return crate::screens::picker::escape(s, tx);
    }
    // Depois, «Novo projeto»: fecha (menos enquanto cria) e devolve o foco. Os dois nunca
    // estão abertos juntos: cada um prende as teclas e o clique enquanto está aberto.
    if s.new_project.is_some() {
        crate::screens::new_project::close(s, tx);
        return true;
    }
    // Depois, a busca: fecha e devolve o foco a quem o tinha.
    if s.palette.is_some() {
        crate::screens::palette::close(s, tx);
        return true;
    }
    let c = &mut s.chat;
    // Abertos por cima, com o Esc deles: o Rune os fecha e devolve o foco.
    if c.stream.menu.is_some()
        || c.stream.purge.is_some()
        || c.shell.drawer
        || s.settings.model_menu.is_some()
    {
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
    // O painel do item fecha, e o foco volta a quem o abriu.
    if s.panel.is_some() {
        crate::screens::item::close(s, tx);
        return true;
    }
    focus_home(s, tx);
    true
}

/// As teclas da janela inteira (`App::on_key_capture`): as de «Novo projeto» aberto, sozinhas;
/// `Ctrl K` e as da busca aberta; com a
/// busca fechada, `Ctrl Z` e `Ctrl Shift Z`, `Ctrl S` nos ajustes, ↑ ↓ e Enter na página de um
/// projeto; depois `Esc`.
pub fn keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Com a lista de projetos aberta, nenhuma tecla chega à página atrás dela.
    if s.picker.is_some() {
        return crate::screens::picker::on_key(s, ev, tx);
    }
    // Com «Novo projeto» aberto, só as teclas dele: nenhuma chega à tela de baixo.
    if s.new_project.is_some() {
        return crate::screens::new_project::on_key(s, ev, tx);
    }
    // Ctrl K abre ou fecha a busca, de qualquer tela menos a de erro; o texto de um campo fica.
    if ev.is_command('k') && !ev.mods.shift && !ev.mods.alt && s.screen.live() {
        if s.palette.is_some() {
            crate::screens::palette::close(s, tx);
        } else {
            crate::screens::palette::open(s, tx);
        }
        return true;
    }
    if crate::screens::palette::on_key(s, ev, tx) {
        return true;
    }
    // Com o painel do item aberto, ↑ ↓ andam pelos itens da página e ele acompanha; com o foco
    // nele, nenhuma tecla da página age atrás.
    if s.palette.is_none() && crate::screens::item::on_key(s, ev, tx) {
        return true;
    }
    if s.palette.is_none()
        && !crate::screens::item::has_focus(s, tx)
        && (crate::view::actions::undo_key(s, ev, tx)
            || crate::screens::settings::on_key(s, ev, tx)
            || project::on_key(s, ev, tx))
    {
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
    use crate::screens::project::ProjectScreen;
    use crate::state::{Screen, State};
    use crate::testing::{
        CTRL, chat_of, chat_rt, chat_state, click, el, press, rt_sized, tab_to, text_of, typ,
    };
    use crate::worker::JobError;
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

    /// Um pedido de página que falhou depois de sair dela (ou que outro pedido da mesma página
    /// já substituiu) não diz nada no campo de escrever.
    #[test]
    fn a_stale_failed_page_request_says_nothing_in_the_field() {
        let notes = board_01();
        let mut rt = chat_rt(notes.chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let api = project_named(&rt, "api");
        let asked = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| -> Vec<u64> {
            inbox
                .try_iter()
                .filter(|(_, j)| matches!(j, Job::Project(_) | Job::Inbox))
                .map(|(s, _)| s)
                .collect()
        };
        let busy = || JobError::Store(ibid_core::ports::StoreError::Backend("ocupado".into()));
        let fail = |rt: &mut Runtime<State>, seq: u64| {
            let e = busy();
            rt.update(move |s, tx| crate::events::apply(s, tx, Event::Failed(Some(seq), e)));
            rt.frame(0.016);
        };
        // Saiu da página.
        to(&mut rt, Dest::Project(api));
        let left = asked(&inbox)[0];
        to(&mut rt, Dest::Chat);
        fail(&mut rt, left);
        assert_eq!(chat_of(&rt).composer.send_error, None, "nada no campo");
        assert!(rt.find("send-error").is_none());
        // Um pedido mais antigo da mesma página, substituído pelo da barra lateral.
        to(&mut rt, Dest::Project(api));
        let older = asked(&inbox)[0];
        let (n, rows) = (
            chat_of(&rt).shell.inbox_open,
            chat_of(&rt).shell.projects.clone(),
        );
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(n, rows)));
        rt.frame(0.016);
        assert_eq!(asked(&inbox).len(), 1, "a barra lateral pede de novo");
        fail(&mut rt, older);
        assert_eq!(chat_of(&rt).composer.send_error, None);
        assert!(rt.find("page-error-row").is_none(), "nem erro na página");
    }

    #[test]
    fn a_sidebar_change_asks_the_open_page_once_and_never_on_the_chat() {
        let mut rt = chat_rt(board_01().chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let pages = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| {
            inbox
                .try_iter()
                .filter(|(_, j)| matches!(j, Job::Project(_) | Job::Inbox))
                .count()
        };
        let sidebar = |rt: &mut Runtime<State>| {
            let (n, rows) = (
                chat_of(rt).shell.inbox_open,
                chat_of(rt).shell.projects.clone(),
            );
            rt.update(move |s, tx| crate::events::apply(s, tx, Event::Sidebar(n, rows)));
            rt.frame(0.016);
        };
        sidebar(&mut rt);
        assert_eq!(pages(&inbox), 0, "no chat, nada");
        to(&mut rt, Dest::Inbox);
        assert_eq!(pages(&inbox), 1);
        sidebar(&mut rt);
        assert_eq!(pages(&inbox), 1, "uma vez");
    }

    /// `Ctrl Z` numa página só age na nota escrita nela (`sent_here`), guardada com o número do
    /// pedido; saindo e voltando, nada.
    #[test]
    fn ctrl_z_on_a_page_acts_only_on_the_note_sent_there() {
        let notes = crate::sample::Notes::new();
        notes.project("api");
        notes.note(
            "rever a migração #api",
            Some(Ok(crate::sample::reply(
                &[crate::sample::item("task", "Rever a migração", &["api"])],
                &[],
                None,
            ))),
        );
        let mut rt = chat_rt(notes.chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        let api = project_named(&rt, "api");
        let undos = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| -> Vec<Job> {
            inbox
                .try_iter()
                .map(|(_, j)| j)
                .filter(|j| matches!(j, Job::Undo(_)))
                .collect()
        };
        to(&mut rt, Dest::Project(api));
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(undos(&inbox).is_empty(), "nenhuma nota escrita aqui");
        // Uma nota escrita na página: guardada como a mais nova.
        typ(&mut rt, "ação");
        press(&mut rt, Key::Enter, Mods::default());
        let seq = inbox
            .try_iter()
            .find(|(_, j)| matches!(j, Job::Send { .. }))
            .map(|(s, _)| s)
            .expect("o envio");
        let newest = chat_of(&rt)
            .stream
            .cards
            .last()
            .expect("organizada")
            .clone();
        let id = newest.message.id;
        rt.update(move |s, tx| crate::events::apply(s, tx, Event::Captured(seq, newest)));
        rt.frame(0.016);
        press(&mut rt, Key::Command('z'), CTRL);
        assert_eq!(undos(&inbox), [Job::Undo(id)]);
        // Saindo e voltando, a página não lembra.
        to(&mut rt, Dest::Chat);
        to(&mut rt, Dest::Project(api));
        rt.update(|s, _| {
            s.chat.stream.acting.clear();
        });
        press(&mut rt, Key::Command('z'), CTRL);
        assert!(undos(&inbox).is_empty(), "nada depois de sair e voltar");
    }

    #[test]
    fn a_card_request_works_on_a_page() {
        let mut rt = chat_rt(board_01().chat());
        let (worker, inbox) = Worker::idle();
        rt.update(|s, _| s.worker = Some(worker));
        to(&mut rt, Dest::Inbox);
        let id = chat_of(&rt).stream.cards[0].message.id;
        rt.update(move |s, _| assert!(crate::view::message::act(s, id, Job::Undo(id))));
        assert!(inbox.try_iter().any(|(_, j)| j == Job::Undo(id)));
    }

    #[test]
    fn going_to_the_open_project_keeps_its_page_and_its_note() {
        let notes = board_01();
        let mut rt = chat_rt(notes.chat());
        let api = project_named(&rt, "api");
        let page = Box::new(page(&notes, api));
        rt.update(move |s, _| {
            let mut p = ProjectScreen::new(Some(api), "api".into());
            p.page = Some(*page);
            p.sent_here = Some(ibid_core::ids::MessageId::new(chrono::Utc::now()));
            s.screen = Screen::Project(Box::new(p));
        });
        rt.frame(0.016);
        to(&mut rt, Dest::Project(api));
        match &rt.state.screen {
            Screen::Project(p) => {
                assert!(p.page.is_some(), "a página lida fica");
                assert!(p.sent_here.is_some(), "e a nota escrita nela");
            }
            _ => panic!("na página"),
        }
    }

    /// A linha da tela aberta é a página atual para o leitor de tela (`aria-current`).
    #[test]
    fn the_open_row_is_the_current_page_for_assistive_tech() {
        let mut rt = chat_rt(board_01().chat());
        click(&mut rt, "nav-inbox");
        let tree = rt.accessibility_tree();
        let current: Vec<String> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.aria_current().is_some())
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect();
        assert_eq!(current, ["Notas sem projeto"]);
    }

    /// Sem trabalhador para pedir (fechando), a página não diz que o projeto não existe nem
    /// mostra o vazio: só o cabeçalho.
    #[test]
    fn a_page_that_could_not_be_asked_shows_only_its_header() {
        let mut rt = chat_rt(board_01().chat());
        let (worker, inbox) = Worker::idle();
        drop(inbox);
        rt.update(|s, _| s.worker = Some(worker));
        let api = project_named(&rt, "api");
        to(&mut rt, Dest::Project(api));
        assert!(rt.find("page-gone").is_none(), "não diz que não existe");
        assert!(rt.find("page-empty").is_none(), "nem o vazio");
        to(&mut rt, Dest::Inbox);
        assert!(rt.find("page-empty").is_none());
    }

    #[test]
    fn a_failed_reread_of_a_page_shows_the_error_without_the_empty_block() {
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        let id = crate::sample::project_id(&notes, "notas");
        let mut rt = chat_rt(notes.chat());
        let page = Box::new(page(&notes, id));
        rt.update(move |s, _| {
            let mut p = ProjectScreen::new(Some(id), "notas".into());
            p.page = Some(*page);
            p.failed = true;
            s.screen = Screen::Project(Box::new(p));
        });
        rt.frame(0.016);
        assert!(rt.find("page-error-row").is_some());
        assert!(rt.find("page-empty").is_none(), "um ou outro");
    }

    /// Um nome longo de projeto não faz o campo de escrever crescer: a dica fica numa linha.
    #[test]
    fn a_very_long_project_name_keeps_the_field_at_one_line() {
        let long = "relatórios trimestrais da diretoria e do conselho fiscal da cooperativa de água viva do sul, migração de 2027 incluída";
        let notes = crate::sample::Notes::new();
        notes.project("notas");
        notes.project(long);
        let mut rt = rt_sized(chat_state(notes.chat()), (720.0, 480.0), false);
        let short = el(&rt, "field").rect[3];
        let id = project_named(&rt, long);
        to(&mut rt, Dest::Project(id));
        assert_eq!(el(&rt, "field").rect[3], short, "uma linha");
        assert_eq!(
            el(&rt, "field").label.as_deref(),
            Some(format!("Escreva uma nota em {long}").as_str()),
            "o leitor de tela ouve o nome inteiro"
        );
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
        tab_to(&mut rt, "nav-settings");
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
            walk[1..].iter().all(|k| k.contains(&newest_id)),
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

        // De uma mensagem mais antiga, o Tab passa pelos controles DELA e vai para o campo.
        let walk_from = |rt: &mut Runtime<State>| {
            let mut walk = Vec::new();
            for _ in 0..20 {
                press(rt, Key::Tab, Mods::default());
                let k = focused(rt).expect("algo em foco");
                if k == "field" {
                    return walk;
                }
                walk.push(k);
            }
            panic!("o Tab não chega ao campo: {walk:?}");
        };
        let walk = walk_from(&mut rt);
        assert!(
            walk.iter().all(|k| k.contains(&prev.0.to_string())),
            "só os controles da anterior: {walk:?}"
        );
        // Da mais antiga, depois de Home.
        press(
            &mut rt,
            Key::Tab,
            rune::Mods {
                shift: true,
                ..Mods::NONE
            },
        );
        press(&mut rt, Key::Home, Mods::default());
        assert_eq!(focused(&rt), Some(msg(first)));
        let walk = walk_from(&mut rt);
        assert!(
            walk.iter()
                .all(|k| k.ends_with(&first.0.to_string()) || k == "jump"),
            "só os controles da mais antiga: {walk:?}"
        );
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
