//! A página de projeto (boards `projeto/01` e `projeto/02`) conferida sem janela, sobre as notas
//! de exemplo de `sample::project_01`.

use ibid_core::model::ClaimKind;
use rune::{ElementInfo, Key, Mods, Runtime};

use crate::app::SIZE;
use crate::scenes::SCENES;
use crate::screens::project::{ProjectScreen, RowKey, listed, rows};
use crate::state::{Screen, State};
use crate::testing::{chat_state, click, el, press, rt_sized, text_of};
use crate::theme::size::MIN_WINDOW;
use crate::worker::{Job, Seq, Worker};

/// A cena `name` numa janela de `size`, com um trabalhador que só anota os pedidos.
fn scene(name: &str, size: (f32, f32)) -> (Runtime<State>, std::sync::mpsc::Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES.iter().find(|(n, _)| *n == name).expect("cena");
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    // A leitura do GitHub de quando a janela abre fica para depois: a cena já foi lida.
    s.host_at = Some(1e9);
    (rt_sized(s, size, false), inbox)
}

/// Rola até `key` e aperta.
fn click_seen(rt: &mut Runtime<State>, key: &str) {
    let k = key.to_owned();
    rt.update(move |_, tx| tx.scroll_into_view(k));
    rt.frame(0.5);
    rt.frame(0.5);
    click(rt, key);
}

fn page(rt: &Runtime<State>) -> &ProjectScreen {
    match &rt.state.screen {
        Screen::Project(p) => p,
        _ => panic!("sem página de projeto"),
    }
}

fn find_key(rt: &Runtime<State>, f: impl Fn(&str) -> bool) -> Vec<ElementInfo> {
    rt.elements()
        .into_iter()
        .filter(|e| e.key.as_deref().is_some_and(&f))
        .collect()
}

/// As linhas de item (`row-<uuid>`) que a árvore montou.
fn item_rows(rt: &Runtime<State>) -> usize {
    find_key(rt, |k| {
        k.starts_with("row-") && k.len() == "row-".len() + 36
    })
    .len()
}

fn inside(r: [f32; 4], (w, h): (f32, f32)) -> bool {
    r[0] >= -0.5 && r[1] >= -0.5 && r[0] + r[2] <= w + 0.5 && r[1] + r[3] <= h + 0.5
}

#[test]
fn board_projeto_01_the_top() {
    let (rt, _) = scene("projeto", SIZE);
    for k in [
        "page-head",
        "page-standing",
        "unorganized",
        "section-decision-head",
    ] {
        assert!(inside(el(&rt, k).rect, SIZE), "«{k}» na janela");
    }
    assert_eq!(text_of(&rt, "section-decision-head-count"), "9");
    assert_eq!(text_of(&rt, "section-task-head-count"), "14");
    assert_eq!(text_of(&rt, "section-question-head-count"), "5");
    assert_eq!(text_of(&rt, "section-decision-replaced"), "3 substituídas");
    assert_eq!(text_of(&rt, "section-task-completed"), "9 concluídas");
    assert_eq!(text_of(&rt, "section-task-undone"), "1 desfeita");
    assert_eq!(
        text_of(&rt, "page-open-on-host"),
        "4 issues e 2 PRs abertos"
    );
    assert_eq!(text_of(&rt, "page-read"), "lidos há 12 min");
    // A nota sem organizar, sem a marcação do próprio projeto no fim.
    assert_eq!(
        text_of(&rt, "unorganized-says"),
        "\"orçamento da Locaweb chegou, 3x o atual\" ficou sem organizar"
    );
    // A decisão pendente: a pergunta, e não «substitui» (ainda não substituiu nada).
    let pending = find_key(&rt, |k| k.ends_with("-sub-pending"));
    assert_eq!(pending.len(), 1);
    let row = pending[0]
        .key
        .as_deref()
        .unwrap()
        .trim_end_matches("-sub-pending");
    assert_eq!(
        text_of(&rt, &format!("{row}-pending-why")),
        "espera sua resposta a uma pergunta"
    );
    assert!(
        rt.find(&format!("{row}-sub-replaces")).is_none(),
        "pendente não diz que substitui"
    );
    // O PR #43 entrou ontem: a tarefa que o cita pode estar vencida.
    let stale = find_key(&rt, |k| k.ends_with("-stale") && !k.ends_with("-sub-stale"));
    assert_eq!(stale.len(), 1);
    let said = text_of(&rt, stale[0].key.as_deref().unwrap());
    assert!(said.ends_with(": possivelmente vencido"), "{said}");
}

#[test]
fn board_projeto_01_scrolled_to_issues() {
    let (rt, _) = scene("projeto-issues", SIZE);
    assert!(inside(el(&rt, "section-host-head").rect, SIZE));
    let at = format!("issue-{}#41", crate::sample::REPO);
    assert_eq!(text_of(&rt, &format!("{at}-num")), "#41");
    assert_eq!(text_of(&rt, &format!("{at}-cited")), "2 itens");
    assert_eq!(text_of(&rt, "host-read"), "Ler agora");
    assert_eq!(text_of(&rt, "host-closed"), "2 fecharam nesta semana");
}

#[test]
fn board_projeto_01_created_by_hand() {
    let (rt, _) = scene("projeto-a-mao", SIZE);
    for k in ["section-host", "page-open-on-host", "page-read"] {
        assert!(rt.find(k).is_none(), "sem «{k}»");
    }
    assert!(rt.find("page-icon-folder").is_some());
    assert_eq!(text_of(&rt, "section-task-head-count"), "14");
}

#[test]
fn a_project_with_300_open_tasks_builds_few_rows() {
    let (notes, id) = crate::sample::project_300();
    let mut p = ProjectScreen::new(Some(id), crate::sample::SITE.into());
    p.page = Some(crate::sample::page(&notes, id));
    p.answered = true;
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, SIZE, false);
    assert_eq!(item_rows(&rt), 4);
    assert_eq!(text_of(&rt, "section-task-more"), "Mostrar mais 50 tarefas");
    click(&mut rt, "section-task-more");
    assert_eq!(item_rows(&rt), 54);
    let all = rows(page(&rt));
    click(&mut rt, &all[0].key());
    for _ in 0..60 {
        press(&mut rt, Key::Down, Mods::default());
    }
    rt.frame(0.5);
    assert_eq!(page(&rt).selected.as_ref(), Some(&all[53]));
    assert!(
        inside(el(&rt, &all[53].key()).rect, SIZE),
        "a linha 54 à vista"
    );
}

#[test]
fn past_rows_open_under_the_ones_in_effect_and_say_why() {
    let (mut rt, _) = scene("projeto", SIZE);
    click(&mut rt, "section-decision-replaced");
    assert_eq!(text_of(&rt, "section-decision-past"), "Não valem mais");
    assert_eq!(text_of(&rt, "section-decision-hide"), "Esconder");
    let p = page(&rt);
    let sec = p
        .page
        .as_ref()
        .unwrap()
        .sections
        .iter()
        .find(|s| s.kind == ClaimKind::Decision);
    let sec = sec.unwrap();
    let last_in_effect = RowKey::Item(listed(sec)[3].claim.id).key();
    let replaced = RowKey::Item(sec.replaced[0].claim.id).key();
    assert!(
        el(&rt, &replaced).rect[1] > el(&rt, &last_in_effect).rect[1],
        "embaixo"
    );
    assert!(text_of(&rt, &format!("{replaced}-tag")).starts_with("Substituída em "));
    assert!(text_of(&rt, &format!("{replaced}-why")).starts_with("por \""));
    click_seen(&mut rt, "section-task-completed");
    let whys: Vec<String> = find_key(&rt, |k| k.ends_with("-why"))
        .into_iter()
        .filter_map(|e| e.text)
        .collect();
    assert!(whys.iter().any(|w| w == "por você"), "{whys:?}");
    assert!(
        whys.iter()
            .any(|w| w == "pela nota \"O certificado SSL do site foi trocado\""),
        "{whys:?}"
    );
    let tags: Vec<String> = find_key(&rt, |k| k.starts_with("row-") && k.ends_with("-tag"))
        .into_iter()
        .map(|e| text_of(&rt, e.key.as_deref().unwrap()))
        .collect();
    assert!(tags.iter().any(|t| t == "Desfeita"), "{tags:?}");
    click_seen(&mut rt, "section-decision-hide");
    assert!(rt.find("section-decision-past").is_none());
}

#[test]
fn a_failed_reading_keeps_the_list_and_says_when_it_was_read() {
    let (rt, _) = scene("projeto-estados", SIZE);
    let why = text_of(&rt, "host-why");
    assert!(why.contains("o gh demorou demais para responder"), "{why}");
    assert!(
        why.ends_with("A lista abaixo é a leitura de hoje, 13h08."),
        "{why}"
    );
    assert_eq!(text_of(&rt, "host-read"), "Tentar de novo");
    let issues = find_key(&rt, |k| k.starts_with("issue-") && k.ends_with("-num"));
    assert_eq!(issues.len(), 6, "a lista fica");
}

#[test]
fn read_now_asks_one_reading_and_shows_the_ring() {
    let (mut rt, inbox) = scene("projeto-issues", SIZE);
    click(&mut rt, "host-read");
    click(&mut rt, "host-read");
    let asked = inbox
        .try_iter()
        .filter(|(_, j)| *j == Job::ReadHost)
        .count();
    assert_eq!(asked, 1);
    assert!(rt.find("host-read-spin").is_some(), "o anel enquanto lê");
}

#[test]
fn enter_on_an_issue_shows_the_items_that_cite_it() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    let at = format!("issue-{}#41", crate::sample::REPO);
    click(&mut rt, &at);
    let cites = find_key(&rt, |k| {
        k.starts_with(&format!("{at}-cites-")) && k.len() == at.len() + 8
    });
    assert_eq!(cites.len(), 2, "os dois itens que citam a #41");
    let before = crate::testing::opened().len();
    press(
        &mut rt,
        Key::Enter,
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    );
    let opened = crate::testing::opened();
    assert_eq!(
        opened[before..],
        [format!(
            "https://github.com/{}/issues/41",
            crate::sample::REPO
        )]
    );
    press(&mut rt, Key::Enter, Mods::default());
    assert!(rt.find(&format!("{at}-cites-0")).is_none(), "Enter fecha");
}

#[test]
fn a_note_sent_here_shows_its_result_above_the_field() {
    let (mut rt, inbox) = scene("projeto", SIZE);
    let id_of = |rt: &Runtime<State>, text: &str| {
        rt.state
            .chat
            .stream
            .cards
            .iter()
            .find(|c| c.message.text.starts_with(text))
            .map(|c| c.message.id)
            .expect("a nota")
    };
    // Organizando.
    let organized = id_of(&rt, "sai do ar só depois");
    let card = |s: &mut State| {
        s.chat
            .stream
            .cards
            .iter_mut()
            .find(|c| c.message.id == organized)
            .expect("o cartão")
            .state
    };
    let done = card(&mut rt.state);
    rt.update(move |s, _| {
        if let Screen::Project(p) = &mut s.screen {
            p.sent_here = Some(organized);
        }
        for c in s
            .chat
            .stream
            .cards
            .iter_mut()
            .filter(|c| c.message.id == organized)
        {
            c.state = ibid_core::model::MessageState::Waiting;
        }
        s.chat.stream.started.insert(organized, s.chat.shell.clock);
    });
    rt.frame(0.016);
    assert!(text_of(&rt, "sent").contains("Organizando"));
    // Organizada: o resultado, «ver» escolhe a linha nova.
    rt.update(move |s, _| {
        s.chat.stream.started.remove(&organized);
        for c in s
            .chat
            .stream
            .cards
            .iter_mut()
            .filter(|c| c.message.id == organized)
        {
            c.state = done;
        }
    });
    rt.frame(0.016);
    assert_eq!(
        text_of(&rt, "sent-says"),
        format!("Guardada como decisão em {}", crate::sample::SITE)
    );
    click(&mut rt, "sent-see");
    let p = page(&rt);
    let sec = p
        .page
        .as_ref()
        .unwrap()
        .sections
        .iter()
        .find(|s| s.kind == ClaimKind::Decision);
    let new = listed(sec.unwrap())
        .into_iter()
        .find(|l| l.claim.message == organized)
        .map(|l| RowKey::Item(l.claim.id));
    assert_eq!(p.selected, new);
    // Não organizada: «Tentar de novo».
    let failed = id_of(&rt, "orçamento da Locaweb");
    rt.update(move |s, _| {
        if let Screen::Project(p) = &mut s.screen {
            p.sent_here = Some(failed);
        }
    });
    rt.frame(0.016);
    assert!(text_of(&rt, "sent-says").ends_with("; a nota está guardada"));
    click(&mut rt, "sent-retry");
    assert!(inbox.try_iter().any(|(_, j)| j == Job::Retry(failed)));
}

#[test]
fn a_long_item_wraps_and_a_long_name_ends_in_an_ellipsis() {
    for size in [SIZE, MIN_WINDOW] {
        let (rt, _) = scene("projeto", size);
        let meta = find_key(&rt, |k| k.ends_with("-meta"))
            .into_iter()
            .find(|e| {
                e.text
                    .as_deref()
                    .is_some_and(|t| t.contains("Maria Fernanda de Albuquerque Santos"))
            })
            .expect("a tarefa da Maria Fernanda");
        assert!(
            meta.truncate && meta.text_cut,
            "{size:?}: o nome termina em reticências"
        );
        let row = meta
            .key
            .as_deref()
            .unwrap()
            .trim_end_matches("-meta")
            .to_owned();
        let line = el(&rt, &row).rect;
        assert!(meta.rect[2] <= line[2] * 0.4 + 0.5, "{size:?}: até 40 %");
        let body = el(&rt, &format!("{row}-text"));
        assert!(
            body.rect[3] >= 47.5,
            "{size:?}: o texto quebra em duas linhas"
        );
    }
}

/// Uma leitura do GitHub que termina com a página aberta lê a página de novo (um pedido só):
/// as issues e PRs e o «lidos há» vêm do cache novo.
#[test]
fn a_finished_reading_reads_the_page_again() {
    let (mut rt, inbox) = scene("projeto", SIZE);
    let _ = inbox.try_iter().count();
    let id = page(&rt).id.expect("projeto");
    let at = rt.state.chat.shell.wall;
    rt.update(move |s, tx| {
        crate::events::apply(
            s,
            tx,
            crate::worker::Event::Host(crate::health::HostHealth::Read { at }),
        )
    });
    rt.frame(0.016);
    let asked: Vec<Job> = inbox.try_iter().map(|(_, j)| j).collect();
    assert_eq!(asked, [Job::Project(id)]);
    rt.update(|s, tx| {
        crate::events::apply(
            s,
            tx,
            crate::worker::Event::Host(crate::health::HostHealth::Reading),
        )
    });
    assert_eq!(inbox.try_iter().count(), 0, "lendo ainda: nada a reler");
}

#[test]
fn a_note_sent_here_can_be_cancelled_and_organized_again_from_the_result_line() {
    use ibid_core::model::{MessageState, StructureFailure};
    let (mut rt, inbox) = scene("projeto", SIZE);
    let id = rt
        .state
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.message.text.starts_with("sai do ar só depois"))
        .map(|c| c.message.id)
        .expect("a nota");
    let set = move |rt: &mut Runtime<State>, state: MessageState| {
        rt.update(move |s, _| {
            if let Screen::Project(p) = &mut s.screen {
                p.sent_here = Some(id);
            }
            for c in s
                .chat
                .stream
                .cards
                .iter_mut()
                .filter(|c| c.message.id == id)
            {
                c.state = state;
            }
        });
    };
    set(&mut rt, MessageState::Waiting);
    rt.update(move |s, _| {
        s.chat.stream.started.insert(id, s.chat.shell.clock);
    });
    rt.frame(9.9);
    let cancel = format!("cancel-{}", id.0);
    assert!(rt.find(&cancel).is_none(), "até 10 s, sem botão");
    rt.frame(2.1);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "sent-says"), "Ainda organizando · 12 s");
    assert_eq!(text_of(&rt, &cancel), "Cancelar");
    let before = rt.presented(&cancel).unwrap().0;
    // Apertado: «Cancelando…» e o botão desligado, no mesmo lugar.
    click(&mut rt, &cancel);
    assert!(rt.state.chat.stream.cancelling.contains(&id));
    assert_eq!(text_of(&rt, "sent-says"), "Cancelando…");
    assert!(el(&rt, &cancel).disabled);
    assert_eq!(rt.presented(&cancel).unwrap().0, before);
    // Cancelada: etiqueta neutra, «você cancelou» e «Organizar»; nunca «Tentar de novo».
    rt.update(move |s, _| {
        s.chat.stream.started.remove(&id);
        s.chat.stream.cancelling.remove(&id);
    });
    set(
        &mut rt,
        MessageState::Unstructured(StructureFailure::Cancelled),
    );
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "sent-failed"), "Não organizada");
    // Neutra, não o vermelho de erro: a pessoa cancelou.
    let t = crate::theme::theme(false);
    assert_eq!(el(&rt, "sent-failed").fill, t.fill_1);
    assert_ne!(el(&rt, "sent-failed").fill, t.danger_bg);
    assert_eq!(text_of(&rt, "sent-says"), "você cancelou");
    assert!(rt.find("sent-retry").is_none());
    assert!(rt.find(&cancel).is_none());
    click(&mut rt, "sent-organize");
    assert!(inbox.try_iter().any(|(_, j)| j == Job::Retry(id)));
}
