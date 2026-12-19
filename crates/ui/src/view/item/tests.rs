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
    // As palavras da nota, não as do item que ela gravou.
    assert_eq!(text_of(&rt, "item-notice-link"), "certificado SSL trocado");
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

    // E move de verdade: o item vai para api, e o painel segue a cópia lá.
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    let was = panel_id(&rt).unwrap();
    click(&mut rt, "item-act-move");
    crate::testing::typ(&mut rt, "api");
    press(&mut rt, Key::Enter, Mods::default());
    settle(&mut rt, "movido, o painel na cópia", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id != was && p.page.as_ref().is_some_and(|pg| pg.line.claim.id == p.id)
        })
    });
    assert_eq!(text_of(&rt, "item-fact-projects"), "api");
    assert_eq!(focused(&rt).as_deref(), Some("item-act-move"));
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

// ---- Fix round 1 ----

/// A página do painel aberto (as cenas trazem o item já lido).
fn page_of(rt: &Runtime<State>) -> ibid_core::item_page::ItemPage {
    rt.state
        .panel
        .as_ref()
        .and_then(|p| p.page.clone())
        .expect("o painel lido")
}

/// Os pedidos de ação do painel desde a última olhada.
fn acts(inbox: &Receiver<(Seq, Job)>) -> Vec<(Seq, ibid_core::item_page::ItemAction)> {
    inbox
        .try_iter()
        .filter_map(|(s, j)| match j {
            Job::ItemAct(_, a) => Some((s, a)),
            _ => None,
        })
        .collect()
}

/// «Concluir» apertado na cena `item`: o pedido que saiu.
fn completing(rt: &mut Runtime<State>, inbox: &Receiver<(Seq, Job)>) -> Seq {
    inbox.try_iter().count();
    click(rt, "item-act-complete");
    let sent = acts(inbox);
    assert_eq!(sent.len(), 1, "um pedido");
    sent[0].0
}

#[test]
fn a_reply_for_an_older_read_is_dropped() {
    let (mut rt, inbox) = scene("item", SIZE);
    rt.update(|s, _| crate::screens::item::ask(s));
    rt.update(|s, _| crate::screens::item::ask(s));
    let asked: Vec<Seq> = inbox
        .try_iter()
        .filter(|(_, j)| matches!(j, Job::Item(_)))
        .map(|(s, _)| s)
        .collect();
    let (old, new) = (asked[asked.len() - 2], asked[asked.len() - 1]);
    let mut other = page_of(&rt);
    other.line.claim.text = "Texto de uma leitura antiga".into();
    tell(&mut rt, Event::Item(old, Some(Box::new(other.clone()))));
    assert_ne!(text_of(&rt, "item-text"), "Texto de uma leitura antiga");
    other.line.claim.text = "Texto da leitura nova".into();
    tell(&mut rt, Event::Item(new, Some(Box::new(other))));
    assert_eq!(text_of(&rt, "item-text"), "Texto da leitura nova");
}

#[test]
fn pressing_twice_sends_one_action_and_unoffered_ones_none() {
    let (mut rt, inbox) = scene("item", SIZE);
    inbox.try_iter().count();
    click(&mut rt, "item-act-complete");
    rt.update(|s, tx| crate::screens::item::act(s, tx, ibid_core::item_page::ItemAction::Complete));
    assert_eq!(acts(&inbox).len(), 1, "um aperto só");

    let (mut rt, inbox) = scene("item-pendente", SIZE);
    inbox.try_iter().count();
    for a in [
        ibid_core::item_page::ItemAction::Complete,
        ibid_core::item_page::ItemAction::Undo,
        ibid_core::item_page::ItemAction::Redo,
    ] {
        rt.update(move |s, tx| crate::screens::item::act(s, tx, a));
    }
    assert!(acts(&inbox).is_empty(), "o core não ofereceu nada");
}

#[test]
fn done_failed_and_the_sidebar_read_the_panel_again() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    tell(&mut rt, Event::Done(seq));
    assert_eq!(item_asks(&inbox).len(), 1, "depois de dar certo");

    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            crate::worker::JobError::Item(ibid_core::usecases::ItemError::NotCurrent),
        ),
    );
    assert_eq!(item_asks(&inbox).len(), 1, "depois de uma recusa");
    assert_eq!(
        text_of(&rt, "item-error-why"),
        "O item mudou; o painel mostra como ele está agora."
    );

    let (mut rt, inbox) = scene("item", SIZE);
    inbox.try_iter().count();
    let rows = rt.state.chat.shell.projects.clone();
    tell(&mut rt, Event::Sidebar(0, rows));
    assert!(!item_asks(&inbox).is_empty(), "a barra lateral mudou");
}

#[test]
fn a_failure_of_another_request_is_not_the_panels() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    tell(
        &mut rt,
        Event::Failed(
            Some(seq + 1000),
            crate::worker::JobError::Item(ibid_core::usecases::ItemError::NotCurrent),
        ),
    );
    assert!(rt.state.panel.as_ref().unwrap().error.is_none());
    assert!(rt.state.panel.as_ref().unwrap().acting.is_some());
}

#[test]
fn a_blocked_action_says_why_with_the_same_words_and_opens_the_blocker() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    let by = ClaimId::new(chrono::Utc::now());
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            crate::worker::JobError::Item(ibid_core::usecases::ItemError::Blocked { by }),
        ),
    );
    assert_eq!(
        text_of(&rt, "item-error-why"),
        "outra nota já substituiu ou concluiu um item desta"
    );
    click(&mut rt, "item-error-link");
    assert_eq!(panel_id(&rt), Some(by), "abre o item no caminho");
}

#[test]
fn a_move_follows_the_copy_and_focuses_move() {
    let (mut rt, inbox) = scene("item", SIZE);
    let was = panel_id(&rt).unwrap();
    let now = ClaimId::new(chrono::Utc::now());
    let mut copy = page_of(&rt);
    copy.line.claim.id = now;
    tell(
        &mut rt,
        Event::Moved {
            seq: 999_999,
            was,
            now,
        },
    );
    assert_eq!(panel_id(&rt), Some(now), "o painel segue a cópia");
    assert_eq!(item_asks(&inbox).last(), Some(&now));
    let seq = rt.state.panel.as_ref().unwrap().asked.unwrap();
    tell(&mut rt, Event::Item(seq, Some(Box::new(copy))));
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("item-act-move"));
}

#[test]
fn completed_by_a_note_quotes_the_note_and_leads_to_it() {
    let (mut rt, _) = scene("item-concluida", SIZE);
    assert_eq!(text_of(&rt, "item-notice-link"), "certificado SSL trocado");
    assert!(
        text_of(&rt, "item-step-0-what").contains("certificado SSL trocado"),
        "o histórico cita a nota: {}",
        text_of(&rt, "item-step-0-what")
    );
    click(&mut rt, "item-notice-link");
    assert!(
        matches!(rt.state.screen, Screen::Chat),
        "vai à nota no chat"
    );
}

#[test]
fn completed_by_hand_says_you_once() {
    let (rt, _) = scene("item-concluida-agora", SIZE);
    assert_eq!(text_of(&rt, "item-step-0-what"), "Concluída");
    assert_eq!(text_of(&rt, "item-step-0-who"), "você");
}

#[test]
fn a_cited_pr_says_its_state_without_repeating_its_number() {
    let (rt, _) = scene("item", SIZE);
    assert_eq!(text_of(&rt, "item-cite-0-state"), " · foi mesclado");
}

#[test]
fn another_years_dates_fit_beside_the_steps() {
    for lang in [crate::i18n::Lang::Pt, crate::i18n::Lang::En] {
        let (mut rt, _) = scene("item-historico-ano-que-vem", SIZE);
        rt.update(move |s, _| s.lang = lang);
        rt.frame(0.016);
        let when = text_of(&rt, "item-step-7-when");
        assert!(when.contains("2026"), "a data diz o ano: {when}");
        for i in 0..8 {
            let key = format!("item-step-{i}-when");
            let w = el(&rt, &key).rect;
            let what = el(&rt, &format!("item-step-{i}-what")).rect;
            // A data inteira, como o Rune a mede, cabe antes do texto do passo.
            let (ink, _) =
                rune::text::measure(&text_of(&rt, &key), &[], crate::theme::type_::NUM, None);
            assert!(
                w[0] + ink <= what[0] + 0.5 && ink <= w[2] + 0.5,
                "{lang:?} passo {i}: a data ({ink} em {w:?}) passa por cima do texto ({what:?})"
            );
        }
    }
}

#[test]
fn the_tag_date_is_when_the_item_ended() {
    let (mut rt, _) = scene("item-substituida", SIZE);
    rt.update(|s, _| {
        let p = s.panel.as_mut().unwrap().page.as_mut().unwrap();
        p.line.ended_at = Some(
            chrono::DateTime::parse_from_rfc3339("2026-12-11T15:00:00Z")
                .unwrap()
                .to_utc(),
        );
    });
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "item-state"), "Substituída em 11/12");
}

#[test]
fn esc_after_the_row_left_the_list_goes_to_a_row_never_to_attach() {
    let (mut rt, inbox) = scene("item", SIZE);
    let id = panel_id(&rt).unwrap();
    let rows = |rt: &Runtime<State>| match &rt.state.screen {
        Screen::Project(p) => crate::screens::project::rows(p),
        _ => Vec::new(),
    };
    let all = rows(&rt);
    let at = all.iter().position(|r| *r == RowKey::Item(id)).unwrap();
    let next = all[at + 1].key();
    completing(&mut rt, &inbox);
    // Concluída: a linha sai das abertas.
    rt.update(move |s, _| {
        if let Screen::Project(p) = &mut s.screen {
            for x in &mut p.page.as_mut().unwrap().sections {
                x.current.retain(|l| l.claim.id != id);
            }
        }
    });
    rt.frame(0.016);
    rt.update(|_, tx| tx.focus("item-panel", false));
    rt.frame(0.016);
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none());
    assert_eq!(focused(&rt), Some(next), "a linha que vinha depois");
}

#[test]
fn a_panel_opened_from_inside_the_panel_keeps_the_first_opener() {
    let (mut rt, _) = scene("item", SIZE);
    let row = rt.state.panel.as_ref().unwrap().back_to.clone();
    let other = ClaimId::new(chrono::Utc::now());
    rt.update(move |s, tx| crate::screens::item::open(s, tx, other, "item-panel"));
    assert_eq!(rt.state.panel.as_ref().unwrap().back_to, row);
}

#[test]
fn a_short_origin_has_no_show_all_and_a_long_one_does() {
    let (rt, _) = scene("item", SIZE);
    assert!(rt.find("item-origin-more").is_none());
    let (rt, _) = scene("item-longo", SIZE);
    assert!(rt.find("item-origin-more").is_some());
    // 130 letras estreitas cabem em três linhas de 304: sem «Mostrar tudo».
    let (mut rt, _) = scene("item", SIZE);
    rt.update(|s, _| {
        let p = s.panel.as_mut().unwrap().page.as_mut().unwrap();
        p.origin.text = "a ".repeat(65);
    });
    rt.frame(0.016);
    assert!(rt.find("item-origin-more").is_none());
}

#[test]
fn leaving_the_chat_stops_seeking_and_a_purged_target_too() {
    use ibid_core::ports::Clock;
    let notes = crate::sample::Notes::new();
    notes.project("notas");
    let mut first = None;
    for i in 0..120 {
        let id = notes.note(&format!("nota {i} #notas"), None);
        first.get_or_insert(id);
    }
    let first = first.unwrap();
    let _ = notes.clock().now();
    let mut s = chat_state(notes.chat());
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    let mut rt = rt_sized(s, SIZE, false);
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(first)));
    assert_eq!(rt.state.chat.stream.seeking, Some(first));
    rt.update(|s, tx| crate::nav::go(s, tx, crate::nav::Dest::Inbox));
    assert_eq!(rt.state.chat.stream.seeking, None, "foi para outra tela");
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(first)));
    tell(&mut rt, Event::Removed(first));
    assert_eq!(rt.state.chat.stream.seeking, None, "a nota foi apagada");
    drop(inbox);
}

#[test]
fn recents_follow_a_move() {
    let (mut rt, _) = scene("item", SIZE);
    let page = page_of(&rt);
    let was = page.line.claim.id;
    rt.update(move |s, _| s.recent = vec![crate::state::Recent::Item(Box::new(page.line.clone()))]);
    let now = ClaimId::new(chrono::Utc::now());
    tell(
        &mut rt,
        Event::Moved {
            seq: 999_999,
            was,
            now,
        },
    );
    assert!(matches!(
        rt.state.recent.as_slice(),
        [crate::state::Recent::Item(l)] if l.claim.id == now
    ));
}

#[test]
fn a_moved_original_says_where_it_went_never_replaced_by_itself() {
    let (rt, _) = scene("item-movida", SIZE);
    let notice = text_of(&rt, "item-notice-text");
    assert_eq!(
        notice,
        "Saiu de site-institucional-da-cooperativa-2027; fica em financeiro"
    );
    assert!(
        rt.find("item-notice-link").is_none(),
        "nada de «No lugar dela: [ele mesmo]»"
    );
    assert_eq!(text_of(&rt, "item-act-unreplace"), "Desfazer o movimento");
    assert!(rt.find("item-act-unreplace-note").is_none());
}

/// Desfeito o movimento, o item vale de novo no site, sem «Você desfez» nem risco.
#[test]
fn after_undoing_the_move_the_item_is_open_where_it_was() {
    let (rt, _) = scene("item-movimento-desfeito", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "aberta");
    assert!(rt.find("item-notice").is_none());
    assert_eq!(actions(&rt), ["Concluir", "Mover", "Desfazer"]);
    let (rt, _) = scene("item-copia-movida", SIZE);
    assert_eq!(actions(&rt), ["Concluir", "Mover", "Desfazer o movimento"]);
    assert_eq!(text_of(&rt, "item-fact-projects"), "financeiro");
}

/// Item 1: «Desfazer» numa cópia movida desfaz o movimento: o botão diz isso, e o painel volta
/// ao item, que vale de novo no projeto de antes. No banco de verdade.
#[test]
fn undoing_the_move_from_the_panel_follows_the_item_back() {
    use ibid_core::testing::FakeStructurer;
    use ibid_core::usecases::{capture, create_project, structure_next};
    let db = crate::testing::db();
    for p in ["notas", "api"] {
        pollster::block_on(create_project(&*db.store, &db.clock, p)).unwrap();
    }
    db.clock.advance(1);
    let msg = pollster::block_on(capture(
        &*db.store,
        &db.clock,
        "renovar o domínio #notas",
        vec![],
    ))
    .unwrap();
    let reply = crate::sample::reply(
        &[crate::sample::item("task", "Renovar o domínio", &["notas"])],
        &[],
        None,
    );
    let model = FakeStructurer::replying(vec![Ok(reply.as_str())]);
    pollster::block_on(structure_next(&*db.store, &model, &db.clock)).unwrap();
    db.clock.advance(1);
    let mut rt = crate::testing::on(&db);
    let original = pollster::block_on(ibid_core::usecases::card_of(&*db.store, msg))
        .unwrap()
        .unwrap()
        .lines[0]
        .claim
        .id;
    rt.update(move |s, tx| crate::screens::item::open(s, tx, original, "field"));
    settle(&mut rt, "o painel leu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    // Um movimento de verdade, pela mesma lista.
    click(&mut rt, "item-act-move");
    crate::testing::typ(&mut rt, "api");
    press(&mut rt, Key::Enter, Mods::default());
    settle(&mut rt, "o painel na cópia", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id != original && p.page.as_ref().is_some_and(|pg| pg.line.claim.id == p.id)
        })
    });
    let copy = panel_id(&rt).unwrap();
    // Item 18: «Desfazer o movimento» também no painel (na cópia, «Desfazer» é isso, e não
    // some depois de 8 s).
    assert_eq!(actions(&rt), ["Concluir", "Mover", "Desfazer o movimento"]);
    rt.take_announcements();
    click(&mut rt, "item-act-undo");
    settle(&mut rt, "o painel de volta no item", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id == original
                && p.asked.is_none()
                && p.page.as_ref().is_some_and(|pg| {
                    pg.line.claim.id == original
                        && pg.line.standing == ibid_core::state::Standing::Current
                })
        })
    });
    assert_ne!(copy, original);
    assert_eq!(text_of(&rt, "item-state"), "aberta");
    assert_eq!(text_of(&rt, "item-fact-projects"), "notas");
    assert!(
        rt.find("item-notice").is_none(),
        "nada de «Você desfez este item»"
    );
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a.contains("Movimento desfeito")),
        "o leitor de tela ouve que o movimento foi desfeito"
    );
}

/// Finding 11: o item apagado para sempre enquanto a ação ia: o painel fecha quieto.
#[test]
fn an_item_gone_while_acting_closes_the_panel_quietly() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    rt.take_announcements();
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            crate::worker::JobError::Item(ibid_core::usecases::ItemError::Store(
                ibid_core::ports::StoreError::NotFound,
            )),
        ),
    );
    assert!(
        rt.state.panel.as_ref().is_none_or(|p| p.error.is_none()),
        "sem falha"
    );
    assert!(rt.take_announcements().is_empty(), "nada a ouvir");
    let seq = rt
        .state
        .panel
        .as_ref()
        .and_then(|p| p.asked)
        .expect("lê de novo");
    tell(&mut rt, Event::Item(seq, None));
    assert!(rt.state.panel.is_none());
}

/// Finding 13: a resposta de uma ação que chega com o painel fechado não deixa os 8 s de pé;
/// concluir não apaga os 8 s de um movimento.
#[test]
fn a_late_reply_and_a_pending_move_undo_are_left_alone() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    press(&mut rt, Key::Escape, Mods::default());
    tell(&mut rt, Event::Done(seq));
    assert!(rt.state.moved.is_none(), "painel fechado: nada de 8 s");

    let (mut rt, inbox) = scene("item", SIZE);
    let id = panel_id(&rt).unwrap();
    let other = ClaimId::new(chrono::Utc::now());
    rt.update(move |s, _| {
        s.moved = Some(crate::screens::picker::Moved {
            was: other,
            now: other,
            until: 1e9,
            what: crate::screens::picker::Took::Move,
        })
    });
    let seq = completing(&mut rt, &inbox);
    tell(&mut rt, Event::Done(seq));
    let m = rt.state.moved.as_ref().unwrap();
    assert_eq!((m.now, m.what), (other, crate::screens::picker::Took::Move));
    let _ = id;
}
