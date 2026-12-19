//! O painel do item no modo headless (board `item/01`): as cenas `item…` com um trabalhador que
//! só anota os pedidos, e o trabalhador de verdade onde a ação grava.

use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;

use ibid_core::ids::{ClaimId, MessageId};
use ibid_core::testing::FixedClock;
use rune::{Key, Mods, Runtime};

use crate::app::SIZE;
use crate::scenes::SCENES;
use crate::screens::project::RowKey;
use crate::state::{Screen, State};
use crate::testing::{
    SlowSearch, TestBackend, chat_state, click, el, press, rt_sized, settle, text_of, worker_rt,
};
use crate::theme::size;
use crate::worker::{Event, Job, Seq, Worker};

/// A cena `name` numa janela de `size`, com um trabalhador que só anota os pedidos.
fn scene(name: &str, size: (f32, f32)) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES.iter().find(|(n, _)| *n == name).expect("cena");
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    s.host_at = Some(1e9);
    let mut rt = rt_sized(s, size, false);
    rt.frame(0.0);
    (rt, inbox)
}

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn panel_id(rt: &Runtime<State>) -> Option<ClaimId> {
    rt.state.panel.as_ref().map(|p| p.id)
}

/// Os rótulos das ações do pé, da esquerda para a direita.
fn actions(rt: &Runtime<State>) -> Vec<String> {
    let mut found: Vec<(f32, String)> = rt
        .elements()
        .into_iter()
        .filter_map(|e| Some((e.rect[0], e.key?)))
        .filter(|(_, k)| {
            k.starts_with("item-act-") && !k.ends_with("-note") && !k.ends_with("-cap")
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, k)| text_of(rt, &k)).collect()
}

/// Os pedidos de ler o painel desde a última olhada.
fn item_asks(inbox: &Receiver<(Seq, Job)>) -> Vec<ClaimId> {
    inbox
        .try_iter()
        .filter_map(|(_, j)| match j {
            Job::Item(id) => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn board_item_01_on_the_project_page() {
    let (rt, _) = scene("item", SIZE);
    let panel = el(&rt, "item-panel");
    assert_eq!(panel.rect[2], size::PANEL, "384 de largura");
    assert!(
        (panel.rect[0] + panel.rect[2] - SIZE.0).abs() < 0.5,
        "na borda direita"
    );
    assert_eq!(panel.rect[3], SIZE.1, "da altura da janela");
    let head = el(&rt, "page-head").rect;
    assert!(
        head[0] + head[2] <= panel.rect[0] + 0.5,
        "a lista fica mais estreita, ao lado"
    );
    let field = el(&rt, "field").rect;
    assert!(field[0] + field[2] <= panel.rect[0] + 0.5, "o campo também");
    for k in [
        "item-bar",
        "item-kind",
        "item-state",
        "item-close",
        "item-body",
        "item-text",
        "item-notice",
        "item-facts",
        "item-origin",
        "item-origin-see",
        "item-history",
        "item-step-0",
        "item-foot",
    ] {
        assert!(rt.find(k).is_some(), "«{k}» no painel");
    }
    assert_eq!(el(&rt, "item-bar").rect[3], 48.0);
    assert_eq!(text_of(&rt, "item-kind"), "Tarefa");
    assert_eq!(text_of(&rt, "item-state"), "aberta");
    assert_eq!(
        text_of(&rt, "item-text"),
        "Remover o Google Analytics de todas as páginas"
    );
    assert_eq!(text_of(&rt, "item-notice-tag"), "Possivelmente vencido");
    assert_eq!(text_of(&rt, "item-fact-projects-label"), "Projeto");
    assert_eq!(text_of(&rt, "item-fact-people"), "Rafael");
    assert_eq!(text_of(&rt, "item-origin-see"), "Ver no chat");
    assert_eq!(panel.role, "complementary");
    // Sem botão principal: só os três com borda, na ordem do core.
    assert_eq!(actions(&rt), ["Concluir", "Mover", "Desfazer"]);
}

#[test]
fn board_item_01_narrow_over_the_list() {
    let (mut rt, _) = scene("item-estreita", (720.0, 480.0));
    assert!(rt.find("item-scrim").is_some(), "o véu atrás");
    let panel = el(&rt, "item-panel");
    assert_eq!(panel.role, "dialog");
    assert!(
        (panel.rect[0] + panel.rect[2] - 720.0).abs() < 0.5,
        "a partir da borda direita"
    );
    for k in ["item-bar", "item-foot", "item-act-complete"] {
        let r = el(&rt, k).rect;
        assert!(r[1] >= 0.0 && r[1] + r[3] <= 480.5, "«{k}» à vista");
    }
    rt.update(|_, tx| tx.focus("item-panel", false));
    rt.frame(0.016);
    for _ in 0..12 {
        press(&mut rt, Key::Tab, Mods::default());
        let f = focused(&rt).unwrap_or_default();
        assert!(f.starts_with("item-"), "o foco fica no painel: {f}");
    }
    let row = rt.state.panel.as_ref().unwrap().back_to.clone();
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none(), "Esc fecha");
    assert_eq!(focused(&rt), Some(row), "a linha tem o foco de novo");
}

#[test]
fn board_item_01_from_a_result_card_in_the_chat() {
    let notes = crate::sample::board_09();
    let (mut rt, _model) = crate::testing::with_model(&notes);
    let card = rt.state.chat.stream.cards.last().unwrap().clone();
    let key = format!("what-{}-0", card.message.id.0);
    assert_eq!(el(&rt, &key).role, "link");
    click(&mut rt, &key);
    assert_eq!(panel_id(&rt), Some(card.lines[0].claim.id));
    settle(&mut rt, "o painel leu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    assert!(matches!(rt.state.screen, Screen::Chat), "a tela fica");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("item-panel"),
        "o foco no painel"
    );
    assert_eq!(text_of(&rt, "item-text"), card.lines[0].claim.text);
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none());
    assert_eq!(focused(&rt), Some(key), "o foco volta ao texto do cartão");
}

#[test]
fn arrows_walk_the_list_and_the_panel_follows() {
    let (mut rt, inbox) = scene("item", SIZE);
    let first = panel_id(&rt).unwrap();
    rt.update(|_, tx| tx.focus("item-panel", false));
    rt.frame(0.016);
    item_asks(&inbox);
    press(&mut rt, Key::Down, Mods::default());
    let next = panel_id(&rt).unwrap();
    assert_ne!(next, first, "o painel foi para o item de baixo");
    assert_eq!(item_asks(&inbox), [next], "e pediu esse item");
    let Screen::Project(p) = &rt.state.screen else {
        panic!("a página");
    };
    assert_eq!(p.selected, Some(RowKey::Item(next)), "a linha acompanha");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("item-panel"),
        "o foco fica no painel"
    );
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(panel_id(&rt), Some(first));
}

#[test]
fn an_item_in_two_projects_lists_both() {
    let (rt, _) = scene("item-dois-projetos", SIZE);
    assert_eq!(text_of(&rt, "item-fact-projects-label"), "Projetos");
    assert_eq!(text_of(&rt, "item-fact-projects"), "notas\napi");
    assert_eq!(text_of(&rt, "item-state"), "valendo");
}

#[test]
fn a_replaced_item_links_to_the_one_in_effect() {
    let (mut rt, inbox) = scene("item-substituida", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Substituída em 18/12");
    assert_eq!(
        text_of(&rt, "item-notice-text"),
        "Não vale mais. No lugar dela:"
    );
    assert_eq!(
        text_of(&rt, "item-notice-link"),
        "Lançamento passa para março de 2027"
    );
    assert_eq!(actions(&rt), ["Desfazer a troca"]);
    let new = rt
        .state
        .panel
        .as_ref()
        .and_then(|p| p.page.as_ref())
        .and_then(|p| p.line.replaced_by.as_ref())
        .unwrap()
        .id;
    item_asks(&inbox);
    click(&mut rt, "item-notice-link");
    assert_eq!(panel_id(&rt), Some(new), "abre a nova no painel");
    assert_eq!(item_asks(&inbox), [new]);
}

#[test]
fn a_completed_item_names_the_note_and_offers_to_reopen() {
    let (rt, _) = scene("item-concluida", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Concluída em 14/12");
    assert_eq!(text_of(&rt, "item-notice-text"), "Concluída pela nota");
    assert_eq!(
        text_of(&rt, "item-notice-link"),
        "O certificado SSL do site foi trocado"
    );
    assert_eq!(actions(&rt), ["Desfazer a conclusão"]);
}

#[test]
fn an_undone_item_offers_redo() {
    let (rt, _) = scene("item-desfeita", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Desfeita em 14/12");
    assert_eq!(
        text_of(&rt, "item-notice-text"),
        "Você desfez este item. A nota continua no chat."
    );
    assert_eq!(actions(&rt), ["Refazer"]);
}

#[test]
fn a_pending_item_says_what_it_waits_for_and_has_no_action() {
    let (rt, _) = scene("item-pendente", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Pendente");
    assert_eq!(
        text_of(&rt, "item-notice-text"),
        "Espera sua resposta: \"O prazo de 15/01 deixa de valer?\""
    );
    assert_eq!(text_of(&rt, "item-notice-link"), "Responder no chat");
    assert!(rt.find("item-foot").is_none(), "nenhuma ação");
}

#[test]
fn a_long_item_scrolls_inside_and_keeps_the_bar_and_the_actions() {
    for (w, h) in [SIZE, (720.0, 480.0)] {
        let (rt, _) = scene("item-longo", (w, h));
        let body = el(&rt, "item-body").rect;
        let bar = el(&rt, "item-bar").rect;
        let foot = el(&rt, "item-foot").rect;
        assert!(
            bar[1] >= -0.5 && bar[1] + bar[3] <= body[1] + 0.5,
            "a barra em cima"
        );
        assert!(
            foot[1] + foot[3] <= h + 0.5 && foot[1] >= body[1] + body[3] - 0.5,
            "o pé embaixo, à vista"
        );
        assert!(
            el(&rt, "item-history").rect[1] > body[1] + body[3],
            "o histórico fica embaixo, rolando"
        );
        assert_eq!(text_of(&rt, "item-history-count"), " · 30 passos");
        assert_eq!(actions(&rt), ["Concluir", "Mover", "Desfazer"]);
        assert!(
            rt.find("item-origin-more").is_some(),
            "a nota longa com «Mostrar tudo»"
        );
    }
}

#[test]
fn eight_steps_count_in_the_title_newest_first() {
    let (rt, _) = scene("item-historico", SIZE);
    assert_eq!(text_of(&rt, "item-history-count"), " · 8 passos");
    assert_eq!(text_of(&rt, "item-step-0-what"), "Refeita");
    assert_eq!(text_of(&rt, "item-step-7-what"), "Nota escrita");
    assert!(rt.find("item-step-8").is_none());
}

/// O chat de `board_09` com o trabalhador sobre `store` e o painel aberto na tarefa do domínio
/// (a mais nova), aberta pelo texto da linha do cartão.
fn domain_on<S>(notes: &crate::sample::Notes, store: std::sync::Arc<S>) -> Runtime<State>
where
    TestBackend<S>: crate::worker::Backend,
{
    use ibid_core::ports::Clock;
    let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
    let mut rt = worker_rt(notes.chat(), TestBackend::new(store, clock, None));
    let card = rt.state.chat.stream.cards.last().unwrap().clone();
    click(&mut rt, &format!("what-{}-0", card.message.id.0));
    settle(&mut rt, "o painel leu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    rt
}

#[test]
fn completing_shows_undo_for_eight_seconds_then_the_reopen_action() {
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    rt.take_announcements();
    click(&mut rt, "item-act-complete");
    settle(&mut rt, "concluída", |rt| {
        rt.state.moved.is_some() && rt.state.panel.as_ref().is_some_and(|p| p.asked.is_none())
    });
    assert_eq!(text_of(&rt, "item-state"), "Concluída agora");
    assert_eq!(actions(&rt), ["Desfazer"]);
    assert_eq!(text_of(&rt, "item-act-reopen-note"), "some em 8 s");
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a.contains("Concluída agora")),
        "o leitor de tela ouve o resultado"
    );
    rt.frame(7.9);
    rt.frame(0.0);
    assert_eq!(actions(&rt), ["Desfazer"], "7,9 s: ainda");
    rt.frame(0.2);
    rt.frame(0.0);
    assert_eq!(
        actions(&rt),
        ["Desfazer a conclusão"],
        "8,1 s: a ação de reabrir"
    );
    assert!(text_of(&rt, "item-state").starts_with("Concluída em"));
}

#[test]
fn undo_within_eight_seconds_reopens_the_item() {
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    click(&mut rt, "item-act-complete");
    settle(&mut rt, "concluída", |rt| rt.state.moved.is_some());
    click(&mut rt, "item-act-reopen");
    settle(&mut rt, "reaberta", |rt| {
        rt.state.moved.is_none()
            && rt.state.panel.as_ref().is_some_and(|p| {
                p.asked.is_none()
                    && p.acting.is_none()
                    && p.page
                        .as_ref()
                        .is_some_and(|pg| pg.line.standing == ibid_core::state::Standing::Current)
            })
    });
    assert_eq!(text_of(&rt, "item-state"), "aberta");
    assert_eq!(actions(&rt), ["Concluir", "Mover", "Desfazer"]);
}

#[test]
fn a_failed_completion_keeps_the_item_open_and_offers_to_try_again() {
    let notes = crate::sample::board_09();
    let (slow, release) = SlowSearch::new(notes.shared());
    drop(release);
    slow.fail_writes.store(true, Ordering::SeqCst);
    let mut rt = domain_on(&notes, slow);
    click(&mut rt, "item-act-complete");
    settle(&mut rt, "não deu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.error.is_some())
    });
    assert_eq!(text_of(&rt, "item-error"), "Não concluída");
    assert_eq!(
        text_of(&rt, "item-error-why"),
        "O banco de notas não respondeu. O item continua aberto."
    );
    assert_eq!(text_of(&rt, "item-state"), "aberta");
    assert_eq!(actions(&rt), ["Tentar de novo", "Mover", "Desfazer"]);
    assert!(
        rt.state.chat.composer.send_error.is_none(),
        "a falha fica no painel, nunca no campo"
    );
}

#[test]
fn move_from_the_panel_uses_the_same_list() {
    let (mut rt, _) = scene("item", SIZE);
    click(&mut rt, "item-act-move");
    let p = rt.state.picker.as_ref().expect("a lista de projetos");
    assert_eq!(p.anchor, "item-act-move", "presa ao botão");
    assert!(rt.find("picker").is_some());
    press(&mut rt, Key::Escape, Mods::default());
    assert!(
        rt.state.picker.is_none(),
        "Esc fecha a lista antes do painel"
    );
    assert!(rt.state.panel.is_some());
}

#[test]
fn the_panel_closes_when_its_note_is_deleted_forever() {
    let (mut rt, _) = scene("item", SIZE);
    let (origin, row) = {
        let p = rt.state.panel.as_ref().unwrap();
        (p.page.as_ref().unwrap().origin.id, p.back_to.clone())
    };
    tell(&mut rt, Event::Removed(origin));
    assert!(rt.state.panel.is_none(), "o painel fecha");
    assert_eq!(focused(&rt), Some(row));

    // A leitura que volta sem item (apagado por outro caminho) também fecha.
    let (mut rt, inbox) = scene("item", SIZE);
    rt.update(|s, _| crate::screens::item::ask(s));
    let seq = inbox
        .try_iter()
        .filter(|(_, j)| matches!(j, Job::Item(_)))
        .last()
        .unwrap()
        .0;
    tell(&mut rt, Event::Item(seq, None));
    assert!(rt.state.panel.is_none());
}

#[test]
fn see_in_chat_reaches_a_note_outside_the_loaded_page() {
    use ibid_core::ports::Clock;
    let notes = crate::sample::Notes::new();
    notes.project("notas");
    let mut third: Option<MessageId> = None;
    for i in 0..120 {
        let text = format!("Fazer a parte {i}");
        let id = notes.note(
            &format!("tarefa número {i} #notas"),
            Some(Ok(crate::sample::reply(
                &[crate::sample::item("task", &text, &["notas"])],
                &[],
                None,
            ))),
        );
        if i == 2 {
            third = Some(id);
        }
    }
    let third = third.unwrap();
    let claim = pollster::block_on(ibid_core::usecases::card_of(notes.store(), third))
        .unwrap()
        .unwrap()
        .lines[0]
        .claim
        .id;
    let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
    let mut rt = worker_rt(notes.chat(), TestBackend::new(notes.shared(), clock, None));
    assert!(
        !rt.state
            .chat
            .stream
            .cards
            .iter()
            .any(|c| c.message.id == third),
        "a nota não está carregada"
    );
    rt.update(move |s, tx| crate::screens::item::open(s, tx, claim, "field"));
    settle(&mut rt, "o painel leu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    click(&mut rt, "item-origin-see");
    assert!(rt.state.panel.is_none(), "ir ao chat fecha o painel");
    let key = format!("msg-{}", third.0);
    settle(&mut rt, "a nota no chat, com o foco", |rt| {
        focused(rt).as_deref() == Some(key.as_str())
    });
    assert!(rt.state.chat.stream.seeking.is_none());
}
