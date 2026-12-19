//! A janela: escolhe a tela; o chat e as páginas ficam dentro da moldura de `shell`.

pub(crate) mod actions;
pub(crate) mod ask;
pub(crate) mod attach;
pub(crate) mod banner;
pub(crate) mod button;
pub(crate) mod composer;
pub(crate) mod dialog;
pub mod empty;
pub mod fatal;
pub(crate) mod first_run;
pub(crate) mod item;
pub(crate) mod message;
pub(crate) mod model_menu;
pub(crate) mod new_project;
pub(crate) mod palette;
pub(crate) mod parts;
pub(crate) mod picker;
pub(crate) mod popup;
pub(crate) mod project;
pub(crate) mod result;
pub(crate) mod settings;
pub(crate) mod shell;
pub(crate) mod sidebar;
pub mod stream;

use rune::{Cx, El, col, memo};

use crate::i18n::T;
use crate::state::{Screen, State};
use crate::theme::{size, space, theme};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = theme(cx.system_dark());
    let tr = T(s.lang);
    // Abaixo de 960, a faixa do topo no lugar da barra lateral, que abre por cima. A barra
    // aberta só é desenhada aqui; ao sair (fechar ou alargar) o `on_unmount` dela zera
    // `chat.drawer`, que é o que `undo_key_acts` lê: os dois dizem o mesmo.
    let narrow = cx.window_width() < size::NARROW;
    let screen = match &s.screen {
        Screen::Fatal(e) => fatal::view(s, e, &t, &tr),
        Screen::Chat => {
            let main = chat(s, &t, &tr, cx);
            shell::frame(s, &t, &tr, cx, main)
        }
        Screen::Project(p) => {
            let main = project::view(s, p, &t, &tr, narrow);
            shell::frame(s, &t, &tr, cx, main)
        }
        Screen::Settings(p) => {
            let main = settings::view(s, p, &t, &tr);
            shell::frame(s, &t, &tr, cx, main)
        }
    };
    let mut root = col().w_full().h_full().fill(t.surface).child(screen);
    if s.screen.live() {
        let chat = &s.chat;
        if chat.shell.drawer && narrow {
            root = root.child(sidebar::drawer(&t, &tr, s, cx.window_size().1));
        }
        if let Some(d) = &chat.stream.purge {
            root = root.child(dialog::layers(chat, d, &t, &tr));
        }
        if let Some(from) = s.settings.model_menu {
            root = root.child(model_menu::menu(s, from, &t, &tr));
        }
        if let (Some(p), true) = (&s.panel, narrow) {
            root = root.child(item::view(s, p, &t, &tr, true));
        }
        if let Some(p) = &s.palette {
            root = root.child(palette::view(s, p, &t, &tr, narrow));
        }
        if let Some(p) = &s.picker {
            root = root.child(picker::view(s, p, &t, &tr));
        }
        if let Some(n) = &s.new_project {
            root = root.child(new_project::view(s, n, &t, &tr));
        }
    }
    root
}

/// O fluxo do chat, só montado de novo quando o que ele mostra muda, não a cada tecla: a chave
/// tem tudo o que ele lê fora dos cartões; os cartões mudam com `stream_rev`.
fn chat(s: &State, t: &crate::theme::Theme, tr: &T, cx: &mut Cx<State>) -> El {
    let chat = &s.chat;
    memo(
        "stream-pane",
        (
            chat.stream.stream_rev,
            s.lang,
            cx.system_dark(),
            chat.shell.provider.clone(),
            s.settings.first_run.clone(),
            s.settings.first_run_looking,
            chat.shell.now,
            chat.shell.tz,
            // O "Ctrl Z" do botão Desfazer some enquanto a pessoa escreve.
            actions::undo_key_acts(chat),
            // O «Desfazer» de 8 s depois de mover um item.
            s.moved.as_ref().map(|m| m.now),
            s.picker.is_some(),
            // As respostas em texto ficam no fluxo: cada tecla e o cursor delas o redesenham.
            chat.stream
                .drafts
                .iter()
                .map(|(id, a)| {
                    (
                        *id,
                        a.field.text.clone(),
                        a.field.anchor,
                        a.field.focus,
                        a.field.focused,
                    )
                })
                .collect::<Vec<_>>(),
        ),
        || {
            // A primeira abertura: o cartão no alto. Com notas, fica fora do que rola e o chat
            // rola embaixo dele; sem notas, rola junto com a orientação do chat vazio, para não
            // cobrir nada numa janela baixa.
            let card = s.settings.first_run.as_ref().map(|f| {
                col()
                    .w_full()
                    .max_w(size::CONTENT)
                    .pt(space::S24)
                    .pb(space::S16)
                    .child(first_run::card(f, s.settings.first_run_looking, t, tr))
            });
            if !chat.stream.cards.is_empty() {
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .children(card.map(|c| col().w_full().px(space::S24).items_center().child(c)))
                    .child(stream::view(
                        chat,
                        crate::screens::picker::OnCards {
                            moved: s.moved.as_ref(),
                            open: s.picker.is_some(),
                        },
                        t,
                        tr,
                    ))
            } else if chat.shell.loaded {
                empty::stream(t, tr, card)
            } else {
                col()
                    .grow(1.0)
                    .min_h(0.0)
                    .items_center()
                    .px(space::S24)
                    .children(card)
                    .child(empty::not_loaded(chat, t, tr))
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use rune::{Key, KeyEvent, Mods};

    use crate::compose::OpenError;
    use crate::state::Screen;
    use crate::testing::{chat_state, el, rt, state};

    use crate::testing::drawn_ring;

    #[test]
    fn a_button_draws_the_focus_ring_after_tab_and_not_after_a_pointer_press() {
        let mut keyboard = rt(state(Screen::Fatal(OpenError::Newer)));
        assert!(
            !drawn_ring(&keyboard, "fatal-retry"),
            "sem anel antes do Tab"
        );
        keyboard.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        keyboard.frame(0.016);
        let retry = el(&keyboard, "fatal-retry");
        assert!(retry.focused && retry.focus_visible, "foco depois do Tab");
        assert!(
            drawn_ring(&keyboard, "fatal-retry"),
            "anel desenhado depois do Tab"
        );

        let mut pointer = rt(state(Screen::Fatal(OpenError::Newer)));
        let (x, y) = pointer.find("fatal-copy").unwrap();
        pointer.pointer_down(x, y);
        pointer.pointer_up(x, y);
        pointer.frame(0.016);
        assert!(el(&pointer, "fatal-copy").focused, "o clique foca");
        assert!(
            !drawn_ring(&pointer, "fatal-copy"),
            "sem anel depois do clique"
        );
    }

    #[test]
    fn the_selected_sidebar_item_differs_only_by_its_fill() {
        let rt = rt(chat_state(Default::default()));
        let all = rt.elements();
        let parts = |key: &str| {
            let item = el(&rt, key);
            // O número de abertas é a única peça a mais, e só nas linhas que contam.
            let inside: Vec<_> = all
                .iter()
                .filter(|e| e.path.starts_with(&format!("{}/", item.path)))
                .filter(|e| !e.key.as_deref().is_some_and(|k| k.ends_with("-count")))
                .cloned()
                .collect();
            (item, inside)
        };
        let ((chat, chat_in), (inbox, inbox_in)) = (parts("nav-chat"), parts("nav-inbox"));
        assert_ne!(chat.fill.hex(), inbox.fill.hex(), "a selecionada tem fundo");
        assert_eq!(
            chat_in.len(),
            inbox_in.len(),
            "nenhuma peça a mais, nem barra ao lado"
        );
        assert_eq!(chat.border_color, None);
        assert_eq!(inbox.border_color, None);
        assert_eq!(chat.rect[0], inbox.rect[0]);
        assert_eq!(chat.rect[2], inbox.rect[2]);
        let weight = |v: &[rune::ElementInfo]| {
            v.iter()
                .find_map(|e| e.text_style.as_ref().map(|s| s.weight))
                .unwrap()
        };
        assert_eq!(weight(&chat_in), weight(&inbox_in), "o peso não muda");
        for e in chat_in.iter().chain(&inbox_in) {
            assert_eq!(e.border_color, None, "sem borda em nenhuma peça");
        }
    }

    /// A janela estreita: a faixa de cima e a barra lateral por cima do chat (boards 05 e 10).
    mod narrow {
        use rune::{Key, KeyEvent, Mods};

        use crate::sample::board_01;
        use crate::state::{Chat, State};
        use crate::testing::{CTRL, chat_of, chat_state, click, el, press, rt_sized};

        fn at(chat: Chat, size: (f32, f32)) -> rune::Runtime<State> {
            rt_sized(chat_state(chat), size, false)
        }

        fn focused(rt: &rune::Runtime<State>) -> Option<String> {
            rt.elements()
                .into_iter()
                .find(|e| e.focused)
                .and_then(|e| e.key)
        }

        /// A peça `key` está dentro da barra lateral.
        fn in_sidebar(rt: &rune::Runtime<State>, key: &str) -> bool {
            let side = el(rt, "sidebar").path;
            rt.elements()
                .iter()
                .any(|e| e.key.as_deref() == Some(key) && e.path.starts_with(&format!("{side}/")))
        }

        #[test]
        fn below_960_the_sidebar_gives_way_to_a_48_px_top_bar_with_a_button_that_opens_it() {
            let rt = at(board_01().chat(), (959.0, 700.0));
            assert!(rt.find("sidebar").is_none(), "sem barra lateral");
            let bar = el(&rt, "topbar").rect;
            assert_eq!(bar, [0.0, 0.0, 959.0, 48.0]);
            let open = el(&rt, "drawer-open");
            assert_eq!(open.role, "button");
            assert_eq!(open.label.as_deref(), Some("Abrir a barra lateral"));
            assert!(open.focusable);
            // O fluxo e o campo ocupam a janela inteira abaixo da faixa.
            assert!(el(&rt, "composer").rect[1] > 48.0);

            let rt = at(board_01().chat(), (960.0, 700.0));
            assert_eq!(el(&rt, "sidebar").rect[2], 240.0);
            assert!(rt.find("topbar").is_none());
        }

        #[test]
        fn the_open_sidebar_lies_over_the_stream_with_focus_inside_and_escape_gives_focus_back() {
            let mut rt = at(board_01().chat(), (720.0, 480.0));
            click(&mut rt, "drawer-open");
            let side = el(&rt, "sidebar").rect;
            assert_eq!(side, [0.0, 0.0, 240.0, 480.0], "por cima, na altura toda");
            assert_eq!(el(&rt, "drawer-scrim").rect, [0.0, 0.0, 720.0, 480.0]);
            assert!(el(&rt, "composer").inert, "o chat atrás não recebe nada");
            assert_eq!(
                focused(&rt).as_deref(),
                Some("nav-chat"),
                "o foco entra nela"
            );
            // O Tab dá a volta dentro dela.
            for _ in 0..8 {
                press(&mut rt, Key::Tab, Mods::default());
                let k = focused(&rt).expect("algo em foco");
                assert!(in_sidebar(&rt, &k), "«{k}» fora da barra lateral");
            }
            press(&mut rt, Key::Escape, Mods::default());
            assert!(rt.find("sidebar").is_none(), "Esc fecha");
            assert!(rt.find("drawer-scrim").is_none());
            assert_eq!(
                focused(&rt).as_deref(),
                Some("drawer-open"),
                "o foco volta ao botão"
            );
            assert!(
                el(&rt, "drawer-open").focus_visible,
                "pelo teclado, com o anel"
            );
        }

        #[test]
        fn a_click_outside_the_close_button_or_choosing_chat_closes_it() {
            let mut rt = at(board_01().chat(), (720.0, 480.0));
            click(&mut rt, "drawer-open");
            rt.pointer_down(600.0, 240.0);
            rt.pointer_up(600.0, 240.0);
            rt.frame(0.016);
            assert!(rt.find("sidebar").is_none(), "um clique fora fecha");
            assert!(!chat_of(&rt).shell.drawer);

            click(&mut rt, "drawer-open");
            assert_eq!(
                el(&rt, "drawer-close").label.as_deref(),
                Some("Fechar a barra lateral")
            );
            click(&mut rt, "drawer-close");
            assert!(
                rt.find("sidebar").is_none(),
                "o botão ao lado do nome fecha"
            );

            click(&mut rt, "drawer-open");
            press(&mut rt, Key::Enter, Mods::default());
            assert!(rt.find("sidebar").is_none(), "escolher Chat fecha");
            // O foco vai para a tela escolhida (o campo de escrever), não de volta ao botão.
            assert_eq!(focused(&rt).as_deref(), Some("field"));
        }

        /// A lista de `#` aberta e a barra aberta por cima: a lista fecha, e ao fechar a barra o
        /// foco volta ao botão que a abriu.
        #[test]
        fn opening_the_sidebar_closes_the_hash_list_and_closing_it_gives_focus_to_the_opener() {
            let mut chat = board_01().chat();
            chat.composer.source = crate::sample::mentions();
            let mut rt = at(chat, (720.0, 480.0));
            click(&mut rt, "field");
            crate::testing::typ(&mut rt, "rever a migração #");
            assert!(rt.find("popup").is_some(), "a lista abriu");
            click(&mut rt, "drawer-open");
            assert!(rt.find("popup").is_none(), "a lista fechou");
            press(&mut rt, Key::Escape, Mods::default());
            assert!(rt.find("drawer-scrim").is_none());
            assert_eq!(focused(&rt).as_deref(), Some("drawer-open"));
            assert!(rt.find("popup").is_none(), "nem volta sozinha");
        }

        /// Estreita e fechada, a barra não mostra a linha do GitHub: o botão dela leva o aviso.
        #[test]
        fn a_github_failure_marks_the_button_of_the_closed_sidebar() {
            let rt = at(board_01().chat(), (720.0, 480.0));
            assert!(
                rt.find("drawer-open-warn").is_none(),
                "sem falha, sem aviso"
            );
            let mut chat = board_01().chat();
            chat.shell.host =
                crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
            let rt = at(chat, (720.0, 480.0));
            assert!(
                el(&rt, "drawer-open-warn").rect[2] > 0.0,
                "o ícone de aviso"
            );
            assert_eq!(
                el(&rt, "drawer-open").label.as_deref(),
                Some("Abrir a barra lateral: issues e PRs não lidos")
            );
        }

        #[test]
        fn widening_past_960_with_the_sidebar_open_closes_it() {
            let mut rt = at(board_01().chat(), (720.0, 480.0));
            click(&mut rt, "drawer-open");
            rt.set_viewport((1280.0, 800.0), 1.0);
            rt.frame(0.016);
            assert!(rt.find("drawer-scrim").is_none());
            assert!(!chat_of(&rt).shell.drawer, "fechou");
            assert!(!el(&rt, "composer").inert);
            rt.set_viewport((720.0, 480.0), 1.0);
            rt.frame(0.016);
            assert!(
                rt.find("sidebar").is_none(),
                "estreita de novo, continua fechada"
            );
        }

        #[test]
        fn the_github_line_and_try_stay_reachable_in_the_open_sidebar() {
            let mut chat = board_01().chat();
            chat.shell.host =
                crate::sample::failed_read(ibid_core::ports::HostError::Offline, None);
            let mut rt = at(chat, (720.0, 480.0));
            click(&mut rt, "drawer-open");
            crate::testing::tab_to(&mut rt, "host-retry");
            let side = el(&rt, "sidebar").rect;
            for k in ["host-status", "host-retry", "host-detail"] {
                let r = el(&rt, k).rect;
                assert!(
                    r[1] + r[3] <= side[3] + 0.5 && r[0] + r[2] <= side[2] + 0.5,
                    "{k} {r:?}"
                );
            }
        }

        #[test]
        fn ctrl_z_leaves_the_cards_alone_while_the_sidebar_is_open() {
            let (notes, _old, new) = crate::sample::replaced(false);
            let (mut rt, _model) = crate::testing::with_model(&notes);
            rt.set_viewport((720.0, 480.0), 1.0);
            rt.frame(0.016);
            click(&mut rt, "drawer-open");
            rt.key(KeyEvent {
                key: Key::Command('z'),
                mods: CTRL,
            });
            rt.frame(0.016);
            std::thread::sleep(std::time::Duration::from_millis(100));
            rt.frame(0.016);
            assert!(
                chat_of(&rt).stream.acting.is_empty(),
                "nenhum pedido de desfazer"
            );
            let card = chat_of(&rt)
                .stream
                .cards
                .iter()
                .find(|c| c.message.id == new)
                .unwrap();
            assert!(!card.undone);
        }
    }

    /// Com notas no chat, o cartão da primeira abertura fica no alto, fora do que rola: rolar o
    /// chat até a nota mais antiga ou a mais nova não o tira do lugar nem da vista.
    #[test]
    fn the_first_run_card_stays_above_a_chat_with_notes() {
        let notes = crate::sample::Notes::new();
        let ids: Vec<_> = (0..30)
            .map(|i| {
                let reply = crate::sample::reply(&[], &[], None);
                notes.note(
                    &format!("nota {i}: a migração não é só trocar o banco"),
                    Some(Ok(reply)),
                )
            })
            .collect();
        let mut s = chat_state(notes.chat());
        s.settings.first_run = Some(crate::state::FirstRun::NoneInstalled);
        let mut rt = crate::testing::rt_sized(s, crate::app::SIZE, false);
        let whole = |rt: &rune::Runtime<crate::state::State>| {
            let card = el(rt, "first-run");
            assert!(card.rect[3] > 0.0);
            assert!(
                (card.visible[3] - card.rect[3]).abs() < 0.5,
                "o cartão inteiro à vista: {:?} de {:?}",
                card.visible,
                card.rect
            );
            card.rect
        };
        let at = whole(&rt);
        for id in [ids[0], ids[29]] {
            let key = format!("msg-{}", id.0);
            rt.update(move |_, tx| tx.scroll_into_view(key));
            for _ in 0..4 {
                rt.frame(0.5);
            }
            assert_eq!(whole(&rt), at, "no mesmo lugar");
        }
    }
}
