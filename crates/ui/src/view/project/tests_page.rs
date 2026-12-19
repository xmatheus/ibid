//! A página de projeto (boards `projeto/01` e `projeto/02`) conferida sem janela, sobre as notas
//! de exemplo de `sample::project_01`.

use ibid_core::model::ClaimKind;
use std::sync::mpsc::Sender;

use rune::{ElementInfo, Key, Mods, Runtime};

use crate::app::SIZE;
use crate::scenes::SCENES;
use crate::screens::project::{ProjectScreen, RowKey, listed, rows};
use crate::state::{Screen, State};
use crate::testing::{Reply, chat_state, click, el, press, rt_sized, settle, text_of, typ};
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
            .any(|w| w == "por \"O certificado SSL do site foi trocado\""),
        "{whys:?}"
    );
    // Cada etiqueta com o dia em que deixou de valer: à mão em 17/12, pela nota em 14/12, e a
    // desfeita em 14/12.
    let tags: Vec<String> = find_key(&rt, |k| k.starts_with("row-") && k.ends_with("-tag"))
        .into_iter()
        .map(|e| text_of(&rt, e.key.as_deref().unwrap()))
        .collect();
    let count = |t: &str| tags.iter().filter(|x| *x == t).count();
    assert_eq!(count("Concluída em 17/12"), 8, "{tags:?}");
    assert_eq!(count("Concluída em 14/12"), 1, "{tags:?}");
    assert_eq!(count("Desfeita em 14/12"), 1, "{tags:?}");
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

/// A página do `projeto/01` aberta pelo caminho de verdade, com um trabalhador de verdade sobre
/// as notas e o modelo de mentira.
fn live() -> (Runtime<State>, Sender<Reply>, crate::sample::Notes) {
    use ibid_core::ports::Clock;
    let (notes, id) = crate::sample::project_01();
    let (model, replies, calls) = crate::testing::Scripted::new();
    let clock = ibid_core::testing::FixedClock::at(&notes.clock().now().to_rfc3339());
    let backend = crate::testing::TestBackend::new(notes.shared(), clock, Some(model));
    let mut rt = crate::testing::worker_rt(notes.chat(), backend);
    // A nota da Locaweb ficou sem organizar com o modelo fora do ar: achado o modelo, ela volta
    // para a fila. A resposta não serve, e ela continua sem organizar.
    settle(&mut rt, "a nota da Locaweb de novo", |_| {
        calls.load(std::sync::atomic::Ordering::SeqCst) == 1
    });
    replies
        .send(Reply::Ok("não é o JSON pedido".into()))
        .unwrap();
    settle(&mut rt, "a Locaweb sem organizar", |rt| {
        rt.state.chat.stream.started.is_empty()
    });
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(id)));
    settle(&mut rt, "a página", |rt| page(rt).page.is_some());
    (rt, replies, notes)
}

/// Escreve `note` no campo (que tem o foco) e envia.
fn send(rt: &mut Runtime<State>, note: &str) {
    typ(rt, note);
    press(rt, Key::Enter, Mods::default());
}

#[test]
fn a_note_sent_here_shows_its_result_above_the_field() {
    let (mut rt, replies, notes) = live();
    send(&mut rt, "o rodapé ganha o link da política de privacidade");
    settle(&mut rt, "guardada", |rt| page(rt).sent_here.is_some());
    assert!(text_of(&rt, "sent-says").starts_with("Organizando"));
    let organized = page(&rt).sent_here.unwrap();
    replies
        .send(Reply::Ok(crate::sample::reply(
            &[crate::sample::item(
                "decision",
                "O rodapé leva o link da política de privacidade",
                &[crate::sample::SITE],
            )],
            &[],
            None,
        )))
        .unwrap();
    settle(&mut rt, "organizada", |rt| rt.find("sent-see").is_some());
    assert_eq!(
        text_of(&rt, "sent-says"),
        format!("Guardada como decisão em {}", crate::sample::SITE)
    );
    // «Desfazer» diz o `Ctrl Z` só enquanto a tecla age: com algo escrito, ela é do campo.
    assert_eq!(text_of(&rt, "sent-undo-cap"), "Ctrl Z");
    typ(&mut rt, "a");
    assert!(
        rt.find("sent-undo-cap").is_none(),
        "escrevendo, sem «Ctrl Z»"
    );
    press(&mut rt, Key::Backspace, Mods::default());
    // «ver» escolhe a linha nova, quando a página relida a tem.
    settle(&mut rt, "a página com o item novo", |rt| {
        listed_from(page(rt), organized)
    });
    click(&mut rt, "sent-see");
    let p = page(&rt);
    let new = p
        .page
        .as_ref()
        .unwrap()
        .sections
        .iter()
        .flat_map(|s| listed(s))
        .find(|l| l.claim.message == organized)
        .map(|l| RowKey::Item(l.claim.id));
    assert!(new.is_some());
    assert_eq!(p.selected, new);
    // Outra nota enviada, e não guardada: o texto volta ao campo, e a linha não fica dizendo
    // «Organizando» nem o resultado da nota de antes.
    notes.store().fail_messages(1);
    click(&mut rt, "field");
    send(&mut rt, "a página de adesão ganha um aviso");
    settle(&mut rt, "o texto de volta", |rt| {
        rt.state
            .chat
            .composer
            .field
            .text
            .starts_with("a página de adesão ganha um aviso")
    });
    rt.frame(0.016);
    assert_eq!(page(&rt).sending, None);
    assert!(
        rt.find("sent").is_none(),
        "nem organizando, nem a nota de antes"
    );
}

/// A página lista um item da mensagem `message`.
fn listed_from(p: &ProjectScreen, message: ibid_core::ids::MessageId) -> bool {
    p.page.as_ref().is_some_and(|page| {
        page.sections
            .iter()
            .flat_map(|s| listed(s))
            .any(|l| l.claim.message == message)
    })
}

#[test]
fn a_note_not_organized_offers_to_try_again() {
    let (mut rt, replies, _notes) = live();
    send(&mut rt, "o rodapé ganha o link da política de privacidade");
    settle(&mut rt, "guardada", |rt| page(rt).sent_here.is_some());
    let id = page(&rt).sent_here.unwrap();
    // Uma resposta que não é o JSON pedido: a nota fica sem organizar.
    replies
        .send(Reply::Ok("não é o JSON pedido".into()))
        .unwrap();
    settle(&mut rt, "não organizada", |rt| {
        rt.find("sent-retry").is_some()
    });
    assert!(text_of(&rt, "sent-says").ends_with("; a nota está guardada"));
    click(&mut rt, "sent-retry");
    settle(&mut rt, "organizando de novo", |rt| {
        rt.state.chat.stream.started.contains_key(&id)
    });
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

/// O cabeçalho conta o que as seções listam: a soma dos números das seções.
#[test]
fn the_header_counts_what_the_sections_list() {
    let (mut rt, _) = scene("projeto", SIZE);
    let heads: usize = find_key(&rt, |k| {
        k.starts_with("section-") && k.ends_with("-head-count") && k != "section-host-head-count"
    })
    .iter()
    .map(|e| {
        text_of(&rt, e.key.as_deref().unwrap())
            .parse::<usize>()
            .unwrap()
    })
    .sum();
    assert_eq!(heads, 37);
    assert_eq!(text_of(&rt, "page-items"), "37 itens");
    rt.update(|s, _| s.lang = crate::i18n::Lang::En);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "page-items"), "37 items");
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// Com o foco num campo, ↑ ↓ são dele: a linha escolhida não muda.
#[test]
fn the_arrows_do_not_walk_the_rows_while_a_text_field_has_the_focus() {
    let (mut rt, _) = scene("projeto", SIZE);
    let before = page(&rt).selected.clone();
    click(&mut rt, "field");
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(page(&rt).selected, before);
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}

/// Com um menu ou um diálogo por cima, as setas não andam pela página.
#[test]
fn the_arrows_do_not_walk_the_rows_under_a_menu_or_a_dialog() {
    let (mut rt, _) = scene("projeto", SIZE);
    // O foco em lugar nenhum: as setas andariam a partir da linha escolhida.
    rt.update(|_, tx| tx.blur());
    rt.frame(0.016);
    assert_eq!(focused(&rt), None);
    let before = page(&rt).selected.clone();
    assert!(before.is_some());
    rt.update(|s, _| s.chat.shell.drawer = true);
    rt.frame(0.016);
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(page(&rt).selected, before);
    // Sem nada por cima, a mesma tecla anda.
    rt.update(|s, _| s.chat.shell.drawer = false);
    rt.frame(0.016);
    rt.update(|_, tx| tx.blur());
    press(&mut rt, Key::Down, Mods::default());
    assert_ne!(page(&rt).selected, before);
}

/// O pendente diz que espera a resposta só enquanto a pergunta está aberta.
#[test]
fn the_pending_row_says_it_waits_for_an_answer_only_while_the_question_is_open() {
    let (mut rt, _) = scene("projeto", SIZE);
    let why = find_key(&rt, |k| k.ends_with("-pending-why"));
    assert_eq!(why.len(), 1);
    let message = rt
        .state
        .chat
        .stream
        .cards
        .iter()
        .find(|c| c.question.is_some())
        .map(|c| c.message.id)
        .expect("a nota com a pergunta");
    rt.update(move |s, _| {
        for c in s
            .chat
            .stream
            .cards
            .iter_mut()
            .filter(|c| c.message.id == message)
        {
            c.question = None;
        }
        s.chat.stream.stream_rev = s.chat.stream.stream_rev.wrapping_add(1);
    });
    rt.frame(0.016);
    assert!(find_key(&rt, |k| k.ends_with("-pending-why")).is_empty());
    assert_eq!(
        find_key(&rt, |k| k.ends_with("-sub-pending")).len(),
        1,
        "ainda pendente"
    );
}

/// A dica de teclas: andar e abrir numa linha de item; numa issue ou PR, os itens que a citam e
/// o navegador; com o foco num botão da página, nenhuma.
#[test]
fn the_hint_row_follows_the_row_with_the_focus() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    let all = rows(page(&rt));
    let item = all
        .iter()
        .find(|r| matches!(r, RowKey::Item(_)))
        .unwrap()
        .clone();
    let issue = all
        .iter()
        .find(|r| matches!(r, RowKey::Host(_)))
        .unwrap()
        .clone();
    click_seen(&mut rt, &item.key());
    rt.frame(0.016);
    // A linha do item abre o painel do item: as setas andam e ele acompanha.
    assert!(rt.state.panel.is_some());
    assert_eq!(text_of(&rt, "page-hint-0"), "o painel acompanha");
    click_seen(&mut rt, &issue.key());
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "page-hint-0"), "itens que citam");
    assert_eq!(text_of(&rt, "page-hint-1"), "abrir no navegador");
    crate::testing::tab_to(&mut rt, "host-read");
    rt.frame(0.016);
    assert!(
        rt.find("page-hint").is_none(),
        "no «Ler agora», as setas não andam"
    );
}

/// As linhas são uma parada só do Tab: da barra lateral até o campo, o Tab passa por uma linha
/// só (a escolhida), pelos controles dela e pelos links fora das linhas; nunca por outra linha
/// nem pelos controles dela («responder no chat» do pendente, «ver no chat» da nota sem
/// organizar).
#[test]
fn the_rows_are_one_tab_stop() {
    let (mut rt, _) = scene("projeto", SIZE);
    let all = rows(page(&rt));
    crate::testing::tab_to(&mut rt, "nav-settings");
    let mut walk = Vec::new();
    for _ in 0..80 {
        press(&mut rt, Key::Tab, Mods::default());
        let k = focused(&rt).unwrap_or_default();
        if k == "field" {
            break;
        }
        walk.push(k);
    }
    let on = |k: &str, row: &RowKey| {
        let r = row.key();
        k == r || k.starts_with(&format!("{r}-"))
    };
    let stops: Vec<&RowKey> = all
        .iter()
        .filter(|row| walk.iter().any(|k| on(k, row)))
        .collect();
    assert_eq!(stops, [page(&rt).selected.as_ref().unwrap()], "{walk:?}");
}

/// Um link do cabeçalho da seção apertado pelo teclado fica com o foco: «3 substituídas» vira
/// «Esconder», e «Mostrar mais» vira «Mostrar menos», no mesmo lugar do Tab.
#[test]
fn a_section_link_pressed_by_keyboard_keeps_the_focus() {
    let (mut rt, _) = scene("projeto", SIZE);
    crate::testing::tab_to(&mut rt, "section-decision-replaced");
    press(&mut rt, Key::Enter, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("section-decision-hide"));
    press(&mut rt, Key::Enter, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("section-decision-replaced"));
    crate::testing::tab_to(&mut rt, "section-task-more");
    press(&mut rt, Key::Enter, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("section-task-less"));
    press(&mut rt, Key::Enter, Mods::default());
    rt.frame(0.016);
    assert_eq!(focused(&rt).as_deref(), Some("section-task-more"));
}

/// Mostrar uma linha de «Não valem mais» abre o grupo dela antes.
#[test]
fn revealing_a_row_no_longer_in_effect_opens_its_group() {
    let (mut rt, _) = scene("projeto", SIZE);
    let old = page(&rt)
        .page
        .as_ref()
        .unwrap()
        .sections
        .iter()
        .find(|s| s.kind == ClaimKind::Decision)
        .unwrap()
        .replaced[0]
        .claim
        .id;
    rt.update(move |s, tx| {
        if let Screen::Project(p) = &mut s.screen {
            crate::screens::project::reveal(p, tx, old);
        }
    });
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(page(&rt).past_open.contains(&ClaimKind::Decision));
    assert!(rt.find(&RowKey::Item(old).key()).is_some());
    assert_eq!(page(&rt).selected, Some(RowKey::Item(old)));
}

/// Antes de qualquer leitura, a seção de issues e PRs não diz um número.
#[test]
fn issues_never_read_show_no_number() {
    let (mut rt, _) = scene("projeto", SIZE);
    rt.update(|s, _| {
        if let Screen::Project(p) = &mut s.screen {
            let page = p.page.as_mut().unwrap();
            page.host_items.clear();
            page.recently_closed.clear();
            page.stale.clear();
            for (_, read) in &mut page.repos {
                *read = None;
            }
        }
        s.chat.shell.host = crate::health::HostHealth::NotYet;
    });
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "host-said"), "ainda não lidos");
    assert!(rt.find("section-host-head-count").is_none());
}
