//! The item panel in headless mode (board `item/01`): the `item…` scenes with a worker that
//! only records the requests, and the real worker where the action writes.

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

/// Scene `name` in a window of `size`, with a worker that only records the requests.
fn scene(name: &str, size: (f32, f32)) -> (Runtime<State>, Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES.iter().find(|(n, _)| *n == name).expect("scene");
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

/// The labels of the foot actions, from left to right.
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
    // A button that kept only its icon says its name to the screen reader and on hover.
    found
        .into_iter()
        .map(|(_, k)| match text_of(rt, &k) {
            t if t.is_empty() => crate::testing::el(rt, &k).label.unwrap_or_default(),
            t => t,
        })
        .collect()
}

/// The requests to read the panel since the last look.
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
    assert_eq!(panel.rect[2], size::PANEL, "384 wide");
    assert!(
        (panel.rect[0] + panel.rect[2] - SIZE.0).abs() < 0.5,
        "on the right edge"
    );
    assert_eq!(panel.rect[3], SIZE.1, "the window's height");
    let head = el(&rt, "page-head").rect;
    assert!(
        head[0] + head[2] <= panel.rect[0] + 0.5,
        "the list gets narrower, beside it"
    );
    let field = el(&rt, "field").rect;
    assert!(field[0] + field[2] <= panel.rect[0] + 0.5, "the field too");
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
        "item-actions",
    ] {
        assert!(rt.find(k).is_some(), "«{k}» in the panel");
    }
    assert_eq!(el(&rt, "item-bar").rect[3], 48.0);
    assert_eq!(text_of(&rt, "item-kind"), "Tarefa");
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
    assert_eq!(
        text_of(&rt, "item-text"),
        "Remover o Google Analytics de todas as páginas"
    );
    assert_eq!(text_of(&rt, "item-notice-tag"), "Possivelmente vencido");
    assert_eq!(text_of(&rt, "item-fact-projects-label"), "Projeto");
    assert_eq!(text_of(&rt, "item-fact-people"), "Rafael");
    assert_eq!(text_of(&rt, "item-origin-see"), "Ver no chat");
    assert_eq!(panel.role, "complementary");
    // No primary button: only the three bordered ones, in the core's order.
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
    // The GitHub step says when the repository was read.
    let host: Vec<String> = (0..8)
        .filter_map(|i| {
            rt.find(&format!("item-step-{i}-who"))
                .map(|_| text_of(&rt, &format!("item-step-{i}-who")))
        })
        .filter(|w| w.contains("GitHub"))
        .collect();
    assert_eq!(host, ["lido do GitHub às 13h08"]);
}

#[test]
fn board_item_01_narrow_over_the_list() {
    let (mut rt, _) = scene("item-estreita", (720.0, 480.0));
    assert!(rt.find("item-scrim").is_some(), "the scrim behind");
    let panel = el(&rt, "item-panel");
    assert_eq!(panel.role, "dialog");
    assert!(
        (panel.rect[0] + panel.rect[2] - 720.0).abs() < 0.5,
        "from the right edge"
    );
    for k in ["item-bar", "item-actions", "item-act-complete"] {
        let r = el(&rt, k).rect;
        assert!(r[1] >= 0.0 && r[1] + r[3] <= 480.5, "«{k}» in view");
    }
    rt.update(|_, tx| tx.focus("item-panel", false));
    rt.frame(0.016);
    for _ in 0..12 {
        press(&mut rt, Key::Tab, Mods::default());
        let f = focused(&rt).unwrap_or_default();
        assert!(f.starts_with("item-"), "focus stays in the panel: {f}");
    }
    let row = rt.state.panel.as_ref().unwrap().back_to.clone();
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none(), "Esc closes");
    assert_eq!(focused(&rt), Some(row), "the row has focus again");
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
    assert!(matches!(rt.state.screen, Screen::Chat), "the screen stays");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("item-panel"),
        "focus in the panel"
    );
    assert_eq!(text_of(&rt, "item-text"), card.lines[0].claim.text);
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none());
    assert_eq!(
        focused(&rt),
        Some(key),
        "focus goes back to the card's text"
    );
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
    assert_ne!(next, first, "the panel went to the item below");
    assert_eq!(item_asks(&inbox), [next], "and asked for that item");
    let Screen::Project(p) = &rt.state.screen else {
        panic!("the page");
    };
    assert_eq!(p.selected, Some(RowKey::Item(next)), "the row follows");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("item-panel"),
        "focus stays in the panel"
    );
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(panel_id(&rt), Some(first));
}

#[test]
fn an_item_in_two_projects_lists_both() {
    let (rt, _) = scene("item-dois-projetos", SIZE);
    assert_eq!(text_of(&rt, "item-fact-projects-label"), "Projetos");
    assert_eq!(text_of(&rt, "item-fact-projects"), "notas\napi");
    assert_eq!(text_of(&rt, "item-state"), "Valendo");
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
    assert_eq!(panel_id(&rt), Some(new), "opens the new one in the panel");
    assert_eq!(item_asks(&inbox), [new]);
}

#[test]
fn a_completed_item_names_the_note_and_offers_to_reopen() {
    let (rt, _) = scene("item-concluida", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Concluída em 14/12");
    assert_eq!(text_of(&rt, "item-notice-text"), "Concluída pela nota");
    // The words of the note, not those of the item it recorded.
    assert_eq!(text_of(&rt, "item-notice-link"), "certificado SSL trocado");
    assert_eq!(actions(&rt), ["Desfazer a conclusão"]);
}

#[test]
fn an_undone_item_offers_redo() {
    let (rt, _) = scene("item-desfeita", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Excluída em 14/12");
    assert_eq!(
        text_of(&rt, "item-notice-text"),
        "Você excluiu este item. A nota continua no chat."
    );
    assert_eq!(actions(&rt), ["Restaurar"]);
}

#[test]
fn a_pending_item_says_what_it_waits_for_and_has_no_action() {
    let (rt, _) = scene("item-pendente", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Aguardando resposta");
    assert_eq!(
        text_of(&rt, "item-notice-text"),
        "Espera sua resposta: «O prazo de 15/01 deixa de valer?»"
    );
    assert_eq!(text_of(&rt, "item-notice-link"), "Responder no chat");
    assert!(rt.find("item-actions").is_none(), "no action");
}

#[test]
fn a_long_item_scrolls_inside_with_the_bar_on_top_and_the_actions_under_the_text() {
    for (w, h) in [SIZE, (720.0, 480.0)] {
        let (rt, _) = scene("item-longo", (w, h));
        let body = el(&rt, "item-body").rect;
        let bar = el(&rt, "item-bar").rect;
        let foot = el(&rt, "item-actions").rect;
        assert!(
            bar[1] >= -0.5 && bar[1] + bar[3] <= body[1] + 0.5,
            "the bar on top"
        );
        let text = el(&rt, "item-text").rect;
        assert!(
            foot[1] >= text[1] + text[3] - 0.5 && foot[1] - (text[1] + text[3]) < 64.0,
            "the actions right under the text (and the notice), scrolling with it"
        );
        assert!(
            el(&rt, "item-history").rect[1] > body[1] + body[3],
            "the history stays at the bottom, scrolling"
        );
        assert_eq!(text_of(&rt, "item-history-count"), " · 30 passos");
        assert_eq!(
            actions(&rt),
            ["Concluir", "Editar", "Mover de projeto", "Excluir"]
        );
        assert!(
            rt.find("item-origin-more").is_some(),
            "the long note with «Mostrar tudo»"
        );
    }
}

#[test]
fn eight_steps_count_in_the_title_newest_first() {
    let (rt, _) = scene("item-historico", SIZE);
    assert_eq!(text_of(&rt, "item-history-count"), " · 8 passos");
    assert_eq!(text_of(&rt, "item-step-0-what"), "Restaurada");
    assert_eq!(text_of(&rt, "item-step-7-what"), "Nota escrita");
    assert!(rt.find("item-step-8").is_none());
}

/// The chat of `board_09` with the worker over `store` and the panel open on the domain task
/// (the newest), opened by the text of the card's row.
fn domain_on<S>(notes: &crate::sample::Notes, store: std::sync::Arc<S>) -> Runtime<State>
where
    TestBackend<S>: crate::worker::Backend,
{
    use ibid_core::ports::Clock;
    let clock = FixedClock::at(&notes.clock().now().to_rfc3339());
    let mut rt = crate::testing::started(worker_rt(
        notes.chat(),
        TestBackend::new(store, clock, None),
    ));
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
    // The row keeps what the item offers (nothing, while the 8 s strip at the foot offers to
    // take the completion back).
    assert!(actions(&rt).is_empty());
    assert_eq!(text_of(&rt, "item-strip-what"), "Concluída agora");
    assert_eq!(text_of(&rt, "item-strip-undo"), "Desfazer");
    assert_eq!(text_of(&rt, "item-strip-note"), "some em 8 s");
    // Completed with a click: «Desfazer» holds the focus (the pressed button is gone) but draws
    // no ring, which is only for the keyboard.
    let undo = el(&rt, "item-strip-undo");
    assert!(undo.focused && !undo.focus_visible, "focus without a ring");
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a.contains("Concluída agora")),
        "the screen reader hears the result"
    );
    rt.frame(7.9);
    rt.frame(0.0);
    assert!(rt.find("item-strip").is_some(), "7.9 s: still there");
    rt.frame(0.2);
    rt.frame(0.0);
    assert!(rt.find("item-strip").is_none(), "8.1 s: gone");
    assert_eq!(
        actions(&rt),
        ["Desfazer a conclusão"],
        "8.1 s: the reopen action"
    );
    assert!(text_of(&rt, "item-state").starts_with("Concluída em"));
}

#[test]
fn undo_within_eight_seconds_reopens_the_item() {
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    click(&mut rt, "item-act-complete");
    settle(&mut rt, "concluída", |rt| rt.state.moved.is_some());
    click(&mut rt, "item-strip-undo");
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
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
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
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
    assert_eq!(
        actions(&rt),
        ["Tentar de novo", "Editar", "Mover de projeto", "Excluir"]
    );
    assert!(
        rt.state.chat.composer.send_error.is_none(),
        "the failure stays in the panel, never in the field"
    );
}

#[test]
fn move_from_the_panel_uses_the_same_list() {
    let (mut rt, _) = scene("item", SIZE);
    click(&mut rt, "item-act-move");
    let p = rt.state.picker.as_ref().expect("the project list");
    assert_eq!(p.anchor, "item-act-move", "attached to the button");
    assert!(rt.find("picker").is_some());
    press(&mut rt, Key::Escape, Mods::default());
    assert!(
        rt.state.picker.is_none(),
        "Esc closes the list before the panel"
    );
    assert!(rt.state.panel.is_some());

    // And it really moves: the item goes to api, and the panel follows the copy there.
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
    assert!(rt.state.panel.is_none(), "the panel closes");
    assert_eq!(focused(&rt), Some(row));

    // A read that comes back without an item (deleted by another path) also closes.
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
        "the note is not loaded"
    );
    rt.update(move |s, tx| crate::screens::item::open(s, tx, claim, "field"));
    settle(&mut rt, "o painel leu", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| p.page.is_some())
    });
    click(&mut rt, "item-origin-see");
    assert!(
        rt.state.panel.is_none(),
        "going to the chat closes the panel"
    );
    let key = format!("msg-{}", third.0);
    settle(&mut rt, "a nota no chat, com o foco", |rt| {
        focused(rt).as_deref() == Some(key.as_str())
    });
    assert!(rt.state.chat.stream.seeking.is_none());
}

// ---- Fix round 1 ----

/// The open panel's page (the scenes bring the item already read).
fn page_of(rt: &Runtime<State>) -> ibid_core::item_page::ItemPage {
    rt.state
        .panel
        .as_ref()
        .and_then(|p| p.page.clone())
        .expect("the panel read")
}

/// The panel's action requests since the last look.
fn acts(inbox: &Receiver<(Seq, Job)>) -> Vec<(Seq, ibid_core::item_page::ItemAction)> {
    inbox
        .try_iter()
        .filter_map(|(s, j)| match j {
            Job::ItemAct(_, a) => Some((s, a)),
            _ => None,
        })
        .collect()
}

/// «Concluir» pressed in scene `item`: the request that went out.
fn completing(rt: &mut Runtime<State>, inbox: &Receiver<(Seq, Job)>) -> Seq {
    inbox.try_iter().count();
    click(rt, "item-act-complete");
    let sent = acts(inbox);
    assert_eq!(sent.len(), 1, "one request");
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
    assert_eq!(acts(&inbox).len(), 1, "a single press");

    let (mut rt, inbox) = scene("item-pendente", SIZE);
    inbox.try_iter().count();
    for a in [
        ibid_core::item_page::ItemAction::Complete,
        ibid_core::item_page::ItemAction::Undo,
        ibid_core::item_page::ItemAction::Redo,
    ] {
        rt.update(move |s, tx| crate::screens::item::act(s, tx, a));
    }
    assert!(acts(&inbox).is_empty(), "the core offered nothing");
}

#[test]
fn done_failed_and_the_sidebar_read_the_panel_again() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    tell(&mut rt, Event::Done(seq));
    assert_eq!(item_asks(&inbox).len(), 1, "after success");

    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            crate::worker::JobError::Item(ibid_core::usecases::ItemError::NotCurrent),
        ),
    );
    assert_eq!(item_asks(&inbox).len(), 1, "after a refusal");
    assert_eq!(
        text_of(&rt, "item-error-why"),
        "O item mudou; o painel mostra como ele está agora."
    );

    let (mut rt, inbox) = scene("item", SIZE);
    inbox.try_iter().count();
    let rows = rt.state.chat.shell.projects.clone();
    tell(&mut rt, Event::Sidebar(0, rows));
    assert!(!item_asks(&inbox).is_empty(), "the sidebar changed");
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
    assert_eq!(panel_id(&rt), Some(by), "opens the item in the way");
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
    assert_eq!(panel_id(&rt), Some(now), "the panel follows the copy");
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
        "the history cites the note: {}",
        text_of(&rt, "item-step-0-what")
    );
    click(&mut rt, "item-notice-link");
    assert!(
        matches!(rt.state.screen, Screen::Chat),
        "goes to the note in the chat"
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
        assert!(when.contains("2026"), "the date says the year: {when}");
        for i in 0..8 {
            let key = format!("item-step-{i}-when");
            let w = el(&rt, &key).rect;
            let what = el(&rt, &format!("item-step-{i}-what")).rect;
            // The whole date, as Rune measures it, fits before the step's text.
            let (ink, _) =
                rune::text::measure(&text_of(&rt, &key), &[], crate::theme::type_::NUM, None);
            assert!(
                w[0] + ink <= what[0] + 0.5 && ink <= w[2] + 0.5,
                "{lang:?} step {i}: the date ({ink} in {w:?}) runs over the text ({what:?})"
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
    // Concluded: the row leaves the open ones.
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
    assert_eq!(focused(&rt), Some(next), "the row that came after");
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
    // 130 narrow letters fit in three lines of 304: no «Mostrar tudo».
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
    assert_eq!(rt.state.chat.stream.seeking, None, "went to another screen");
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::ChatAt(first)));
    tell(&mut rt, Event::Removed(first));
    assert_eq!(rt.state.chat.stream.seeking, None, "the note was deleted");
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
        "no «No lugar dela: [ele mesmo]»"
    );
    // The move is taken back from the 8 s strip only; afterwards the item is moved again.
    assert!(rt.find("item-act-unreplace").is_none());
}

/// With the move undone, the item is valid again on site, with no «Você desfez» or strikethrough.
#[test]
fn after_undoing_the_move_the_item_is_open_where_it_was() {
    let (rt, _) = scene("item-movimento-desfeito", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
    assert!(rt.find("item-notice").is_none());
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
    let (rt, _) = scene("item-copia-movida", SIZE);
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
    assert_eq!(text_of(&rt, "item-fact-projects"), "financeiro");
}

/// The 8 s strip's «Desfazer» after a move takes it back: the panel goes back to the item, which is
/// valid again in the earlier project. On the real database.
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
    // A real move, through the same list.
    click(&mut rt, "item-act-move");
    crate::testing::typ(&mut rt, "api");
    press(&mut rt, Key::Enter, Mods::default());
    settle(&mut rt, "o painel na cópia", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id != original && p.page.as_ref().is_some_and(|pg| pg.line.claim.id == p.id)
        })
    });
    let copy = panel_id(&rt).unwrap();
    // On the copy the row is the usual one; the strip at the foot takes the move back.
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
    assert_eq!(text_of(&rt, "item-strip-what"), "Movido para api");
    rt.take_announcements();
    click(&mut rt, "item-strip-undo");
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
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
    assert_eq!(text_of(&rt, "item-fact-projects"), "notas");
    assert!(
        rt.find("item-notice").is_none(),
        "no «Você desfez este item»"
    );
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Movimento desfeito: o item voltou para notas."),
        "the screen reader hears that the move was undone"
    );
}

/// Finding 11: the item deleted forever while the action was in flight: the panel closes quietly.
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
        "no failure"
    );
    assert!(rt.take_announcements().is_empty(), "nothing to hear");
    let seq = rt
        .state
        .panel
        .as_ref()
        .and_then(|p| p.asked)
        .expect("reads again");
    tell(&mut rt, Event::Item(seq, None));
    assert!(rt.state.panel.is_none());
}

/// Finding 13: the answer to an action that arrives with the panel closed does not leave the 8 s
/// up; concluding does not erase a move's 8 s.
#[test]
fn a_late_reply_and_a_pending_move_undo_are_left_alone() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = completing(&mut rt, &inbox);
    press(&mut rt, Key::Escape, Mods::default());
    tell(&mut rt, Event::Done(seq));
    assert!(rt.state.moved.is_none(), "panel closed: no 8 s");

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

// ---- «Editar» ----

fn ctrl() -> Mods {
    Mods {
        ctrl: true,
        ..Mods::default()
    }
}

fn editing(rt: &Runtime<State>) -> bool {
    rt.state.panel.as_ref().is_some_and(|p| p.editing.is_some())
}

fn field_text(rt: &Runtime<State>) -> String {
    rt.state
        .panel
        .as_ref()
        .and_then(|p| p.editing.as_ref())
        .map(|e| e.field.text.clone())
        .expect("the field")
}

fn save_disabled(rt: &Runtime<State>) -> bool {
    el(rt, "item-edit-save").disabled
}

#[test]
fn edit_saves_a_new_item_and_offers_to_undo_the_edit() {
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    let was = panel_id(&rt).unwrap();
    let old = page_of(&rt).line.claim.text;
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
    click(&mut rt, "item-act-edit");
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("item-edit-field"));
    assert_eq!(field_text(&rt), old);
    assert!(rt.find("item-actions").is_none(), "the other actions hide");
    assert!(save_disabled(&rt), "unchanged: nothing to save");
    assert_eq!(text_of(&rt, "item-edit-save-cap"), "Ctrl ↵");
    crate::testing::typ(&mut rt, " até 10/01");
    assert_eq!(
        field_text(&rt),
        format!("{old} até 10/01"),
        "caret at the end"
    );
    assert!(!save_disabled(&rt));
    rt.take_announcements();
    press(&mut rt, Key::Enter, ctrl());
    settle(&mut rt, "guardado, o painel no novo item", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id != was
                && p.editing.is_none()
                && p.page.as_ref().is_some_and(|pg| pg.line.claim.id == p.id)
        })
    });
    assert_eq!(text_of(&rt, "item-text"), format!("{old} até 10/01"));
    assert!(text_of(&rt, "item-notice-text").starts_with("Editada por você às "));
    assert!(text_of(&rt, "item-step-0-what").starts_with("Editada. Antes: «"));
    assert_eq!(text_of(&rt, "item-step-0-who"), "você");
    assert_eq!(
        actions(&rt),
        ["Concluir", "Editar", "Mover de projeto", "Excluir"]
    );
    assert_eq!(text_of(&rt, "item-strip-what"), "Item editado");
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Item editado"),
        "the screen reader hears it"
    );
    let m = rt.state.moved.clone().expect("the 8 s undo");
    assert_eq!((m.was, m.what), (was, crate::screens::picker::Took::Edit));
    // The card in the chat shows the new text and «Desfazer a edição» in the link's place.
    let msg = rt
        .state
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.lines.iter().any(|l| l.claim.id == m.now))
        .map(|c| c.message.id)
        .expect("the card has the new item");
    let undo = crate::screens::picker::undo_key(m.now, msg);
    assert_eq!(text_of(&rt, &undo), "Desfazer a edição");
    assert!(
        rt.find(&format!("{undo}-cap")).is_none(),
        "a button without a key"
    );
    // The strip's «Desfazer» in the panel: the old text is back.
    click(&mut rt, "item-strip-undo");
    settle(&mut rt, "edição desfeita", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.id == was && p.page.as_ref().is_some_and(|pg| pg.line.claim.id == was)
        })
    });
    assert_eq!(text_of(&rt, "item-text"), old);
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
}

#[test]
fn esc_closes_the_edit_first_then_the_panel() {
    let (mut rt, inbox) = scene("item", SIZE);
    click(&mut rt, "item-act-edit");
    crate::testing::typ(&mut rt, " não");
    press(&mut rt, Key::Escape, Mods::default());
    assert!(!editing(&rt), "Esc closes the edit");
    assert!(rt.state.panel.is_some(), "the panel stays");
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("item-act-edit"));
    assert_eq!(
        text_of(&rt, "item-text"),
        "Remover o Google Analytics de todas as páginas",
        "nothing saved"
    );
    assert!(
        !inbox.try_iter().any(|(_, j)| matches!(j, Job::Edit { .. })),
        "no request"
    );
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.panel.is_none(), "then the panel closes");
}

#[test]
fn save_is_disabled_while_the_text_is_empty_or_unchanged() {
    let (mut rt, inbox) = scene("item", SIZE);
    click(&mut rt, "item-act-edit");
    assert!(save_disabled(&rt));
    rt.update(|s, _| {
        let e = s.panel.as_mut().unwrap().editing.as_mut().unwrap();
        e.field = rune::TextEdit::new("   ");
    });
    rt.frame(0.016);
    assert!(save_disabled(&rt), "only spaces");
    press(&mut rt, Key::Enter, ctrl());
    rt.update(|s, _| {
        let e = s.panel.as_mut().unwrap().editing.as_mut().unwrap();
        e.field = rune::TextEdit::new(" Remover o Google Analytics de todas as páginas  ");
    });
    rt.frame(0.016);
    assert!(save_disabled(&rt), "the same text, trimmed");
    click(&mut rt, "item-edit-save");
    assert!(
        !inbox.try_iter().any(|(_, j)| matches!(j, Job::Edit { .. })),
        "nothing goes out"
    );
}

/// The edit request that went out from scene `item` with `text`.
fn sent_edit(rt: &mut Runtime<State>, inbox: &Receiver<(Seq, Job)>, text: &str) -> Seq {
    click(rt, "item-act-edit");
    crate::testing::typ(rt, text);
    inbox.try_iter().count();
    click(rt, "item-edit-save");
    let sent: Vec<Seq> = inbox
        .try_iter()
        .filter(|(_, j)| matches!(j, Job::Edit { .. }))
        .map(|(s, _)| s)
        .collect();
    assert_eq!(sent.len(), 1, "one request");
    sent[0]
}

#[test]
fn a_failed_save_keeps_the_text_and_offers_to_try_again() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = sent_edit(&mut rt, &inbox, " já");
    rt.take_announcements();
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            crate::worker::JobError::Edit(ibid_core::usecases::EditError::Store(
                ibid_core::ports::StoreError::Backend("ocupado".into()),
            )),
        ),
    );
    assert!(editing(&rt));
    assert!(field_text(&rt).ends_with(" já"), "the text stays");
    assert_eq!(text_of(&rt, "item-edit-error"), "Não guardado");
    assert_eq!(text_of(&rt, "item-edit-why"), "O texto continua aqui.");
    assert_eq!(text_of(&rt, "item-edit-save"), "Tentar de novo");
    assert!(!save_disabled(&rt));
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Não guardado O texto continua aqui."),
    );
}

#[test]
fn an_item_replaced_meanwhile_keeps_the_text_and_cannot_be_saved() {
    let (mut rt, inbox) = scene("item", SIZE);
    let seq = sent_edit(&mut rt, &inbox, " já");
    tell(
        &mut rt,
        Event::Failed(
            Some(seq),
            crate::worker::JobError::Edit(ibid_core::usecases::EditError::NotCurrent),
        ),
    );
    assert!(field_text(&rt).ends_with(" já"));
    assert_eq!(
        text_of(&rt, "item-edit-status"),
        "Este item não está mais valendo. O texto que você escreveu continua aqui."
    );
    assert!(save_disabled(&rt));
    // A read that arrives while the field is open and finds it replaced says the same.
    let (mut rt, _inbox) = scene("item", SIZE);
    click(&mut rt, "item-act-edit");
    rt.update(|s, _| crate::screens::item::ask(s));
    let seq = rt.state.panel.as_ref().unwrap().asked.unwrap();
    let mut gone = page_of(&rt);
    gone.line.standing = ibid_core::state::Standing::SupersededBy(ClaimId::new(chrono::Utc::now()));
    tell(&mut rt, Event::Item(seq, Some(Box::new(gone))));
    assert!(save_disabled(&rt));
    assert!(rt.find("item-edit-status").is_some());
}

#[test]
fn a_saved_reply_for_a_panel_that_moved_on_stays_there_and_still_says_it_was_saved() {
    let (mut rt, inbox) = scene("item", SIZE);
    let was = panel_id(&rt).unwrap();
    let seq = sent_edit(&mut rt, &inbox, " já");
    let other = ClaimId::new(chrono::Utc::now());
    rt.update(move |s, _| crate::screens::item::follow(s, other, None));
    rt.take_announcements();
    tell(
        &mut rt,
        Event::Edited {
            seq,
            was,
            now: ClaimId::new(chrono::Utc::now()),
        },
    );
    assert_eq!(
        panel_id(&rt),
        Some(other),
        "the panel stays where the person went"
    );
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Item editado")
    );
}

#[test]
fn esc_while_the_save_is_on_its_way_does_nothing() {
    let (mut rt, inbox) = scene("item", SIZE);
    sent_edit(&mut rt, &inbox, " já");
    press(&mut rt, Key::Escape, Mods::default());
    let p = rt.state.panel.as_ref().expect("the panel stays");
    assert!(
        p.editing.as_ref().is_some_and(|e| e.asked.is_some()),
        "the field stays, waiting for the reply"
    );
}

#[test]
fn a_saved_reply_is_followed_while_the_panel_shows_that_item_even_without_the_field() {
    let (mut rt, inbox) = scene("item", SIZE);
    let was = panel_id(&rt).unwrap();
    let seq = sent_edit(&mut rt, &inbox, " já");
    rt.update(|s, _| s.panel.as_mut().unwrap().editing = None);
    rt.take_announcements();
    let now = ClaimId::new(chrono::Utc::now());
    tell(&mut rt, Event::Edited { seq, was, now });
    assert_eq!(panel_id(&rt), Some(now), "the panel follows the new item");
    assert!(rt.state.moved.is_some(), "the 8 s undo starts");
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Item editado")
    );
}

#[test]
fn save_keeps_its_width_in_every_state() {
    use ibid_core::usecases::EditError;
    for lang in [crate::i18n::Lang::Pt, crate::i18n::Lang::En] {
        let (mut rt, inbox) = scene("item", SIZE);
        rt.update(move |s, _| s.lang = lang);
        click(&mut rt, "item-act-edit");
        let w = |rt: &Runtime<State>| el(rt, "item-edit-save").rect[2];
        let unchanged = w(&rt);
        crate::testing::typ(&mut rt, " já");
        let ready = w(&rt);
        inbox.try_iter().count();
        click(&mut rt, "item-edit-save");
        let saving = w(&rt);
        let seq = inbox
            .try_iter()
            .find(|(_, j)| matches!(j, Job::Edit { .. }))
            .map(|(s, _)| s)
            .expect("the save");
        tell(
            &mut rt,
            Event::Failed(
                Some(seq),
                crate::worker::JobError::Edit(EditError::Store(
                    ibid_core::ports::StoreError::Backend("disco cheio".into()),
                )),
            ),
        );
        let failed = w(&rt);
        // «Tentar de novo» bordered, with nothing to save: the widest label with the widest key.
        rt.update(|s, _| {
            if let Some(e) = s.panel.as_mut().and_then(|p| p.editing.as_mut()) {
                e.field = rune::TextEdit::new(String::new());
            }
        });
        rt.frame(0.016);
        let emptied = w(&rt);
        assert_eq!(
            [unchanged, ready, saving, emptied],
            [failed; 4],
            "{lang:?}: unchanged, ready, saving, failed and failed with nothing to save"
        );
    }
}

#[test]
fn while_the_edit_is_open_send_is_not_a_primary() {
    let (mut rt, _inbox) = scene("item", SIZE);
    rt.update(|s, _| {
        s.chat.composer.field = rune::TextEdit::new("uma nota já escrita".to_owned());
    });
    rt.frame(0.016);
    let primary = crate::theme::theme(false).primary;
    assert_eq!(
        el(&rt, "send").fill,
        primary,
        "before: Enviar is the primary"
    );
    click(&mut rt, "item-act-edit");
    crate::testing::typ(&mut rt, " já");
    // The fills move to their colours over a few frames.
    settle(&mut rt, "as cores assentaram", |rt| {
        el(rt, "item-edit-save").fill == primary
    });
    let primaries: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "button" && e.fill == primary)
        .filter_map(|e| e.key)
        .collect();
    assert_eq!(primaries, ["item-edit-save"], "one primary on screen");
}

// ---- «Excluir», the 8 s strip, the state tag and the text that opens «Editar» ----

#[test]
fn delete_says_so_and_the_strip_brings_the_item_back() {
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    let id = panel_id(&rt).unwrap();
    rt.take_announcements();
    click(&mut rt, "item-act-undo");
    settle(&mut rt, "excluída", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.asked.is_none()
                && p.page
                    .as_ref()
                    .is_some_and(|pg| pg.line.standing == ibid_core::state::Standing::Retracted)
        })
    });
    assert!(
        rt.take_announcements()
            .iter()
            .any(|(a, _)| a == "Item excluído"),
        "the screen reader hears it"
    );
    assert_eq!(text_of(&rt, "item-strip-what"), "Item excluído");
    assert_eq!(text_of(&rt, "item-strip-undo"), "Desfazer");
    assert_eq!(focused(&rt).as_deref(), Some("item-strip-undo"));
    assert!(text_of(&rt, "item-state").starts_with("Excluída"));
    assert!(
        rt.find(crate::screens::item::TEXT_BOX).is_none(),
        "a deleted item's text is plain"
    );
    click(&mut rt, "item-strip-undo");
    settle(&mut rt, "restaurada", |rt| {
        rt.state.panel.as_ref().is_some_and(|p| {
            p.asked.is_none()
                && p.acting.is_none()
                && p.page
                    .as_ref()
                    .is_some_and(|pg| pg.line.standing == ibid_core::state::Standing::Current)
        })
    });
    assert_eq!(panel_id(&rt), Some(id));
    assert!(
        rt.find("item-strip").is_none(),
        "the strip goes with the undo"
    );
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
}

#[test]
fn ctrl_z_within_the_strip_takes_the_delete_back() {
    let notes = crate::sample::board_09();
    let mut rt = domain_on(&notes, notes.shared());
    click(&mut rt, "item-act-undo");
    settle(&mut rt, "a faixa", |rt| rt.find("item-strip").is_some());
    rt.update(|_, tx| tx.focus(crate::screens::item::KEY, false));
    rt.frame(0.016);
    press(&mut rt, Key::Command('z'), ctrl());
    settle(&mut rt, "restaurada", |rt| {
        rt.state.moved.is_none()
            && rt.state.panel.as_ref().is_some_and(|p| {
                p.acting.is_none()
                    && p.page
                        .as_ref()
                        .is_some_and(|pg| pg.line.standing == ibid_core::state::Standing::Current)
            })
    });
}

#[test]
fn the_state_is_a_tag_that_says_what_it_means() {
    let (rt, _) = scene("item", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Aberta");
    assert_eq!(
        el(&rt, "item-state").help.as_deref(),
        Some("Tarefa ainda por fazer.")
    );
    let (rt, _) = scene("item-pendente", SIZE);
    assert_eq!(text_of(&rt, "item-state"), "Aguardando resposta");
    assert!(el(&rt, "item-state").help.is_some());
}

#[test]
fn a_click_on_the_text_opens_the_edit_and_so_does_enter_on_it() {
    let (mut rt, _) = scene("item", SIZE);
    let boxed = el(&rt, crate::screens::item::TEXT_BOX);
    assert_eq!(boxed.label.as_deref(), Some("Editar o texto"));
    let words = el(&rt, "item-text").rect;
    click(&mut rt, crate::screens::item::TEXT_BOX);
    rt.frame(0.016);
    assert!(editing(&rt), "a click opens «Editar»");
    assert_eq!(focused(&rt).as_deref(), Some("item-edit-field"));
    press(&mut rt, Key::Escape, Mods::default());
    assert!(!editing(&rt));
    assert!(
        (el(&rt, "item-text").rect[0] - words[0]).abs() < 0.5,
        "the text did not move"
    );
    rt.update(|_, tx| tx.focus(crate::screens::item::TEXT_BOX, true));
    rt.frame(0.016);
    press(&mut rt, Key::Enter, Mods::default());
    rt.frame(0.016);
    assert!(editing(&rt), "Enter on the text opens it too");
}

#[test]
fn superseded_pending_and_deleted_text_does_not_open_the_edit() {
    for name in ["item-substituida", "item-pendente", "item-desfeita"] {
        let (rt, _) = scene(name, SIZE);
        assert!(
            rt.find(crate::screens::item::TEXT_BOX).is_none(),
            "{name}: plain, selectable text"
        );
        assert!(rt.find("item-text").is_some());
    }
}

#[test]
fn the_actions_stay_on_one_line_dropping_labels_from_the_end() {
    for (name, size) in [("item", SIZE), ("item-estreita", (720.0, 480.0))] {
        let (rt, _) = scene(name, size);
        let row = el(&rt, "item-actions").rect;
        assert!(
            (row[3] - size::CONTROL_SM).abs() < 0.5,
            "{name}: one line, never two"
        );
        // The panel has no room for every label: «Excluir» and «Mover de projeto» keep only their
        // icon, with their name on hover; «Concluir» and «Editar» keep theirs.
        assert_eq!(text_of(&rt, "item-act-complete"), "Concluir");
        assert_eq!(text_of(&rt, "item-act-edit"), "Editar");
        let undo = el(&rt, "item-act-undo");
        assert_eq!(undo.help.as_deref(), Some("Excluir"));
        assert!(
            undo.rect[0] + undo.rect[2] > row[0] + row[2] - 0.5,
            "{name}: «Excluir» last, at the end"
        );
    }
}
