//! The project page (boards `projeto/01` and `projeto/02`) checked without a window, over the
//! sample notes of `sample::project_01`.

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

/// Scene `name` in a window of `size`, with a worker that only records the requests.
fn scene(name: &str, size: (f32, f32)) -> (Runtime<State>, std::sync::mpsc::Receiver<(Seq, Job)>) {
    let (_, apply) = SCENES.iter().find(|(n, _)| *n == name).expect("scene");
    let mut s = chat_state(Default::default());
    apply(&mut s);
    let (worker, inbox) = Worker::idle();
    s.worker = Some(worker);
    // The GitHub read from when the window opens is left for later: the scene was already read.
    s.host_at = Some(1e9);
    (rt_sized(s, size, false), inbox)
}

/// Scrolls to `key` and presses.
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
        _ => panic!("no project page"),
    }
}

fn find_key(rt: &Runtime<State>, f: impl Fn(&str) -> bool) -> Vec<ElementInfo> {
    rt.elements()
        .into_iter()
        .filter(|e| e.key.as_deref().is_some_and(&f))
        .collect()
}

/// The item rows (`row-<uuid>`) the tree mounted.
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
        assert!(inside(el(&rt, k).rect, SIZE), "«{k}» in the window");
    }
    assert_eq!(text_of(&rt, "section-decision-head-count"), "9");
    assert_eq!(text_of(&rt, "section-task-head-count"), "14");
    assert_eq!(text_of(&rt, "section-question-head-count"), "5");
    assert_eq!(text_of(&rt, "section-decision-replaced"), "3 substituídas");
    assert_eq!(text_of(&rt, "section-task-completed"), "9 concluídas");
    assert_eq!(text_of(&rt, "section-task-undone"), "1 excluída");
    assert_eq!(
        text_of(&rt, "page-open-on-host"),
        "4 issues e 2 PRs abertos"
    );
    assert_eq!(text_of(&rt, "page-read"), "atualizado há 12 min");
    // The unorganized note, without the project's own tag at the end.
    assert_eq!(
        text_of(&rt, "unorganized-says"),
        "«orçamento da Locaweb chegou, 3x o atual» ficou sem organizar"
    );
    // The pending decision: the question, and not «substitui» (it has not replaced anything yet).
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
        "pending does not say it replaces"
    );
    // PR #43 came in yesterday: the task that cites it may be overdue.
    let stale = find_key(&rt, |k| k.ends_with("-stale") && !k.ends_with("-sub-stale"));
    assert_eq!(stale.len(), 1);
    let said = text_of(&rt, stale[0].key.as_deref().unwrap());
    assert!(said.ends_with(": pode estar desatualizado"), "{said}");
}

#[test]
fn board_projeto_01_scrolled_to_issues() {
    let (rt, _) = scene("projeto-issues", SIZE);
    assert!(inside(el(&rt, "section-host-head").rect, SIZE));
    let at = format!("issue-{}#41", crate::sample::REPO);
    assert_eq!(text_of(&rt, &format!("{at}-num")), "#41");
    assert_eq!(text_of(&rt, &format!("{at}-cited")), "2 itens");
    assert_eq!(el(&rt, "host-read").label.as_deref(), Some("Atualizar"));
    assert_eq!(text_of(&rt, "host-closed"), "2 fecharam nesta semana");
}

#[test]
fn board_projeto_01_created_by_hand() {
    let (rt, _) = scene("projeto-a-mao", SIZE);
    for k in ["section-host", "page-open-on-host", "page-read"] {
        assert!(rt.find(k).is_none(), "no «{k}»");
    }
    assert!(rt.find("page-icon-folder").is_some());
    assert_eq!(text_of(&rt, "section-task-head-count"), "14");
}

#[test]
fn a_project_with_300_open_tasks_builds_few_rows() {
    let (notes, id) = crate::sample::project_300();
    let mut p = ProjectScreen::new(Some(id), crate::sample::SITE.into());
    crate::sample::attach(&mut p, &notes, id);
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, SIZE, false);
    assert_eq!(item_rows(&rt), 4);
    assert_eq!(text_of(&rt, "section-task-more"), "Mostrar mais 50 tarefas");
    click(&mut rt, "section-task-more");
    assert_eq!(item_rows(&rt), 54);
    let all: Vec<RowKey> = rows(page(&rt))
        .into_iter()
        .filter(|r| matches!(r, RowKey::Item(_)))
        .collect();
    click(&mut rt, &all[0].key());
    for _ in 0..53 {
        press(&mut rt, Key::Down, Mods::default());
    }
    rt.frame(0.5);
    assert_eq!(page(&rt).selected.as_ref(), Some(&all[53]));
    assert!(inside(el(&rt, &all[53].key()).rect, SIZE), "row 54 in view");
}

#[test]
fn by_date_pages_like_by_kind() {
    let (notes, id) = crate::sample::project_300();
    let mut p = ProjectScreen::new(Some(id), crate::sample::SITE.into());
    p.order = ibid_core::usecases::PageOrder::ByDate;
    crate::sample::attach(&mut p, &notes, id);
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, SIZE, false);
    let total = page(&rt).page.as_ref().unwrap().listed_n();
    assert!(total > 100, "{total}");
    assert_eq!(item_rows(&rt), 50);
    assert_eq!(text_of(&rt, "page-by-date-more"), "Mostrar mais 50 itens");
    click_seen(&mut rt, "page-by-date-more");
    assert_eq!(item_rows(&rt), 100);
    let walked = rows(page(&rt))
        .into_iter()
        .filter(|r| matches!(r, RowKey::Item(_)))
        .count();
    assert_eq!(walked, 100, "↑ ↓ walk only the rows in view");
    while rt.find("page-by-date-more").is_some() {
        click_seen(&mut rt, "page-by-date-more");
    }
    assert_eq!(item_rows(&rt), total);
    click_seen(&mut rt, "page-by-date-less");
    assert_eq!(item_rows(&rt), 50);
}

#[test]
fn past_rows_open_under_the_ones_in_effect_and_say_why() {
    let (mut rt, _) = scene("projeto", SIZE);
    click(&mut rt, "section-decision-replaced");
    assert_eq!(text_of(&rt, "section-decision-past"), "Inativos");
    assert_eq!(text_of(&rt, "section-decision-hide"), "Ocultar");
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
    let replaced = RowKey::Item(sec.past[0].claim.id).key();
    assert!(
        el(&rt, &replaced).rect[1] > el(&rt, &last_in_effect).rect[1],
        "below"
    );
    assert!(text_of(&rt, &format!("{replaced}-tag")).starts_with("Substituída em "));
    assert!(text_of(&rt, &format!("{replaced}-why")).starts_with("por «"));
    click_seen(&mut rt, "section-task-completed");
    let whys: Vec<String> = find_key(&rt, |k| k.ends_with("-why"))
        .into_iter()
        .filter_map(|e| e.text)
        .collect();
    assert!(whys.iter().any(|w| w == "por você"), "{whys:?}");
    assert!(
        whys.iter()
            .any(|w| w == "por «O certificado SSL do site foi trocado»"),
        "{whys:?}"
    );
    // Each label with the day it stopped being valid: by hand on 17/12, by the note on 14/12, and
    // the undone one on 14/12.
    let tags: Vec<String> = find_key(&rt, |k| k.starts_with("row-") && k.ends_with("-tag"))
        .into_iter()
        .map(|e| text_of(&rt, e.key.as_deref().unwrap()))
        .collect();
    let count = |t: &str| tags.iter().filter(|x| *x == t).count();
    assert_eq!(count("Concluída em 17/12"), 8, "{tags:?}");
    assert_eq!(count("Concluída em 14/12"), 1, "{tags:?}");
    assert_eq!(count("Excluída em 14/12"), 1, "{tags:?}");
    click_seen(&mut rt, "section-decision-hide");
    assert!(rt.find("section-decision-past").is_none());
}

#[test]
fn a_failed_reading_keeps_the_list_and_says_when_it_was_read() {
    let (rt, _) = scene("projeto-estados", SIZE);
    let why = text_of(&rt, "host-why");
    assert!(why.contains("o gh demorou demais para responder"), "{why}");
    assert!(why.ends_with("A lista abaixo é de hoje, 13h08."), "{why}");
    assert_eq!(text_of(&rt, "host-read"), "Tentar de novo");
    let issues = find_key(&rt, |k| k.starts_with("issue-") && k.ends_with("-num"));
    assert_eq!(issues.len(), 6, "the list stays");
}

#[test]
fn the_refresh_asks_one_reading_and_shows_the_ring() {
    let (mut rt, inbox) = scene("projeto-issues", SIZE);
    click(&mut rt, "host-read");
    click(&mut rt, "host-read");
    let asked = inbox
        .try_iter()
        .filter(|(_, j)| *j == Job::ReadHost)
        .count();
    assert_eq!(asked, 1);
    assert!(
        rt.find("host-read-spin").is_some(),
        "the ring while reading"
    );
}

#[test]
fn enter_on_an_issue_opens_its_menu_and_ctrl_enter_the_browser() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    let at = format!("issue-{}#41", crate::sample::REPO);
    click(&mut rt, &at);
    assert!(rt.find("issue-menu").is_some(), "the menu opens");
    assert_eq!(text_of(&rt, "issue-menu-cite"), "Citar numa nota");
    assert_eq!(text_of(&rt, "issue-menu-open"), "Abrir no GitHub");
    assert_eq!(text_of(&rt, "issue-menu-copy"), "Copiar o link");
    assert_eq!(
        text_of(&rt, "issue-menu-cites"),
        "Ver os itens que citam",
        "the row's old expansion stays reachable"
    );
    assert!(
        focused(&rt).as_deref() == Some("issue-menu-cite"),
        "default"
    );
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.find("issue-menu").is_none(), "Esc closes");
    assert_eq!(
        focused(&rt).as_deref(),
        Some(at.as_str()),
        "back on the row"
    );
    let before = crate::testing::opened().len();
    press(
        &mut rt,
        Key::Enter,
        Mods {
            ctrl: true,
            ..Mods::default()
        },
    );
    assert_eq!(
        crate::testing::opened()[before..],
        [format!(
            "https://github.com/{}/issues/41",
            crate::sample::REPO
        )]
    );
}

#[test]
fn the_menu_walks_with_the_arrows() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    click(&mut rt, &format!("issue-{}#41", crate::sample::REPO));
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("issue-menu-open"));
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("issue-menu-copy"));
}

#[test]
fn the_items_that_cite_one_show_from_the_menu() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    let at = format!("issue-{}#41", crate::sample::REPO);
    click(&mut rt, &at);
    click(&mut rt, "issue-menu-cites");
    assert!(rt.find("issue-menu").is_none());
    let cites = find_key(&rt, |k| {
        k.starts_with(&format!("{at}-cites-")) && k.len() == at.len() + 8
    });
    assert_eq!(cites.len(), 2, "the two items that cite #41");
}

#[test]
fn citing_an_issue_writes_the_popup_token_at_the_caret_and_keeps_the_text() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    rt.update(|s, _| {
        s.chat.composer.field.text = "ver a migração".into();
        s.chat.composer.field.anchor = s.chat.composer.field.text.len();
        s.chat.composer.field.focus = s.chat.composer.field.text.len();
    });
    click(&mut rt, &format!("issue-{}#41", crate::sample::REPO));
    press(&mut rt, Key::Enter, Mods::default());
    let token = format!("{}#41", crate::sample::REPO);
    let f = &rt.state.chat.composer.field;
    assert_eq!(f.text, format!("ver a migração {token} "));
    assert_eq!(f.focus, f.text.len(), "caret after the space");
    assert!(
        f.pills().any(|(_, id)| id == token),
        "a tag, as the # list makes"
    );
    assert!(rt.find("issue-menu").is_none());
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}

#[test]
fn opening_on_github_hands_the_item_address_to_open_url_and_closes() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    click(&mut rt, &format!("issue-{}#47", crate::sample::REPO));
    let before = crate::testing::opened().len();
    click(&mut rt, "issue-menu-open");
    assert_eq!(
        crate::testing::opened()[before..],
        [format!(
            "https://github.com/{}/pull/47",
            crate::sample::REPO
        )]
    );
    assert!(rt.find("issue-menu").is_none());
}

#[test]
fn copying_the_link_says_copied_and_keeps_the_menu() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    click(&mut rt, &format!("issue-{}#41", crate::sample::REPO));
    let before = crate::testing::copied().len();
    click(&mut rt, "issue-menu-copy");
    assert_eq!(
        crate::testing::copied()[before..],
        [format!(
            "https://github.com/{}/issues/41",
            crate::sample::REPO
        )]
    );
    assert_eq!(text_of(&rt, "issue-menu-copy"), "Copiado");
    assert!(rt.find("issue-menu").is_some());
}

#[test]
fn a_row_closed_this_week_has_the_same_menu() {
    let (mut rt, _) = scene("projeto-issues", SIZE);
    click_seen(&mut rt, "host-closed");
    let at = format!("issue-{}#43", crate::sample::REPO);
    click_seen(&mut rt, &at);
    for k in ["cite", "open", "copy"] {
        assert!(rt.find(&format!("issue-menu-{k}")).is_some(), "{k}");
    }
}

#[test]
fn a_row_says_kind_number_title_and_state_to_the_screen_reader() {
    let (rt, _) = scene("projeto-issues", SIZE);
    let at = format!("issue-{}#41", crate::sample::REPO);
    let said = el(&rt, &at).label.expect("label");
    let title = text_of(&rt, &format!("{at}-title"));
    assert!(
        said.starts_with("Issue 41, ") && said.contains(&title) && said.ends_with(", aberta"),
        "{said}"
    );
}

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

/// The `projeto/01` page opened the real way, with a real worker over
/// the notes and the fake model.
fn live() -> (Runtime<State>, Sender<Reply>, crate::sample::Notes) {
    use ibid_core::ports::Clock;
    let (notes, id) = crate::sample::project_01();
    let (model, replies, calls) = crate::testing::Scripted::new();
    let clock = ibid_core::testing::FixedClock::at(&notes.clock().now().to_rfc3339());
    let backend = crate::testing::TestBackend::new(notes.shared(), clock, Some(model));
    let mut rt = crate::testing::worker_rt(notes.chat(), backend);
    // The Locaweb note was left unorganized with the model down: once the model is found, it goes
    // back to the queue. The answer is no use, and it stays unorganized.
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

/// Writes `note` in the field (which has focus) and submits.
fn send(rt: &mut Runtime<State>, note: &str) {
    typ(rt, note);
    press(rt, Key::Enter, Mods::default());
}

#[test]
fn a_note_sent_here_shows_its_result_above_the_field() {
    let (mut rt, replies, notes) = live();
    send(&mut rt, "o rodapé ganha o link da política de privacidade");
    settle(&mut rt, "salva", |rt| page(rt).sent_here.is_some());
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
        format!("Salva como decisão em {}", crate::sample::SITE)
    );
    // «Desfazer» says `Ctrl Z` only while the key acts: with something written, it belongs to the
    // field.
    assert_eq!(text_of(&rt, "sent-undo-cap"), "Ctrl Z");
    typ(&mut rt, "a");
    assert!(rt.find("sent-undo-cap").is_none(), "writing, no «Ctrl Z»");
    press(&mut rt, Key::Backspace, Mods::default());
    // «ver» chooses the new row, when the re-read page has it.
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
    // Another note submitted, and not saved: the text goes back to the field, and the row does not
    // keep saying «Organizando» or the result of the earlier note.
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
        "neither organizing, nor the earlier note"
    );
}

/// The page lists an item of message `message`.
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
    settle(&mut rt, "salva", |rt| page(rt).sent_here.is_some());
    let id = page(&rt).sent_here.unwrap();
    // An answer that is not the requested JSON: the note stays unorganized.
    replies
        .send(Reply::Ok("não é o JSON pedido".into()))
        .unwrap();
    settle(&mut rt, "não organizada", |rt| {
        rt.find("sent-retry").is_some()
    });
    assert!(text_of(&rt, "sent-says").ends_with("; a nota está salva"));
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
            .expect("Maria Fernanda's task");
        assert!(
            meta.truncate && meta.text_cut,
            "{size:?}: the name ends in an ellipsis"
        );
        let row = meta
            .key
            .as_deref()
            .unwrap()
            .trim_end_matches("-meta")
            .to_owned();
        let line = el(&rt, &row).rect;
        assert!(meta.rect[2] <= line[2] * 0.4 + 0.5, "{size:?}: up to 40 %");
        let body = el(&rt, &format!("{row}-text"));
        assert!(
            body.rect[3] >= 47.5,
            "{size:?}: the text wraps onto two lines"
        );
    }
}

/// A note organized into another project changes only that project's line: the open page is not
/// read again. One organized into this project reads it again.
#[test]
fn a_note_organized_elsewhere_changes_its_line_and_leaves_the_page_alone() {
    let (mut rt, inbox) = scene("projeto", SIZE);
    let _ = inbox.try_iter().count();
    let here = page(&rt).id.expect("project");
    let rows = rt.state.chat.shell.projects.clone();
    let mut other = rows.iter().find(|r| r.id != here).unwrap().clone();
    other.open += 7;
    let (name, open) = (other.name.clone(), other.open);
    rt.update(move |s, tx| {
        crate::events::apply(s, tx, crate::worker::Event::SidebarRows(None, vec![other]))
    });
    rt.frame(0.016);
    let shell = &rt.state.chat.shell;
    assert_eq!(shell.projects.len(), rows.len());
    assert_eq!(
        shell.projects.iter().find(|r| r.name == name).unwrap().open,
        open
    );
    let pages = |inbox: &std::sync::mpsc::Receiver<(u64, Job)>| {
        inbox
            .try_iter()
            .filter(|(_, j)| matches!(j, Job::Project(..)))
            .count()
    };
    assert_eq!(pages(&inbox), 0, "the page is not read again");
    let mine = rows.iter().find(|r| r.id == here).unwrap().clone();
    rt.update(move |s, tx| {
        crate::events::apply(s, tx, crate::worker::Event::SidebarRows(None, vec![mine]))
    });
    assert_eq!(pages(&inbox), 1, "this project's page is read again");
}

/// A GitHub read that finishes with the page open reads the page again (one request only):
/// the issues and PRs and the «lidos há» come from the new cache.
#[test]
fn a_finished_reading_reads_the_page_again() {
    let (mut rt, inbox) = scene("projeto", SIZE);
    let _ = inbox.try_iter().count();
    let id = page(&rt).id.expect("project");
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
    assert!(matches!(asked[..], [Job::Project(asked_id, _)] if asked_id == id));
    rt.update(|s, tx| {
        crate::events::apply(
            s,
            tx,
            crate::worker::Event::Host(crate::health::HostHealth::Reading),
        )
    });
    assert_eq!(
        inbox.try_iter().count(),
        0,
        "still reading: nothing to re-read"
    );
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
        .expect("the note");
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
    assert!(rt.find(&cancel).is_none(), "up to 10 s, no button");
    rt.frame(2.1);
    rt.frame(0.016);
    assert_eq!(text_of(&rt, "sent-says"), "Ainda organizando · 12 s");
    assert_eq!(text_of(&rt, &cancel), "Cancelar");
    let before = rt.presented(&cancel).unwrap().0;
    // Pressed: «Cancelando…» and the button disabled, in the same place.
    click(&mut rt, &cancel);
    assert!(rt.state.chat.stream.cancelling.contains(&id));
    assert_eq!(text_of(&rt, "sent-says"), "Cancelando…");
    assert!(el(&rt, &cancel).disabled);
    assert_eq!(rt.presented(&cancel).unwrap().0, before);
    // Cancelled: neutral label, «você cancelou» and «Organizar»; never «Tentar de novo».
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
    // Neutral, not the error red: the person cancelled.
    let t = crate::theme::theme(false);
    assert_eq!(el(&rt, "sent-failed").fill, t.fill_1);
    assert_ne!(el(&rt, "sent-failed").fill, t.danger_bg);
    assert_eq!(text_of(&rt, "sent-says"), "você cancelou");
    assert!(rt.find("sent-retry").is_none());
    assert!(rt.find(&cancel).is_none());
    click(&mut rt, "sent-organize");
    assert!(inbox.try_iter().any(|(_, j)| j == Job::Retry(id)));
}

/// The header counts what the sections list: the sum of the sections' numbers.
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

/// With focus in a field, ↑ ↓ belong to it: the chosen row does not change.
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

/// With a menu or a dialog on top, the arrows do not move through the page.
#[test]
fn the_arrows_do_not_walk_the_rows_under_a_menu_or_a_dialog() {
    let (mut rt, _) = scene("projeto", SIZE);
    // Focus nowhere: the arrows would move from the chosen row.
    rt.update(|_, tx| tx.blur());
    rt.frame(0.016);
    assert_eq!(focused(&rt), None);
    let before = page(&rt).selected.clone();
    assert!(before.is_some());
    rt.update(|s, _| s.chat.shell.drawer = true);
    rt.frame(0.016);
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(page(&rt).selected, before);
    // With nothing on top, the same key moves.
    rt.update(|s, _| s.chat.shell.drawer = false);
    rt.frame(0.016);
    rt.update(|_, tx| tx.blur());
    press(&mut rt, Key::Down, Mods::default());
    assert_ne!(page(&rt).selected, before);
}

/// The pending one says it waits for the answer only while the question is open.
#[test]
fn the_pending_row_says_it_waits_for_an_answer_only_while_the_question_is_open() {
    let (mut rt, _) = scene("projeto", SIZE);
    let why = find_key(&rt, |k| k.ends_with("-pending-why"));
    assert_eq!(why.len(), 1);
    rt.update(|s, _| s.chat.shell.questions.clear());
    rt.frame(0.016);
    assert!(find_key(&rt, |k| k.ends_with("-pending-why")).is_empty());
    assert_eq!(
        find_key(&rt, |k| k.ends_with("-sub-pending")).len(),
        1,
        "still pending"
    );
}

/// The key hint: move and open on an item row; on an issue or PR, the items that cite it and
/// the browser; with focus on a page button, none.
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
    // The item row opens the item panel: the arrows move and it follows.
    assert!(rt.state.panel.is_some());
    assert_eq!(text_of(&rt, "page-hint-0"), "o painel acompanha");
    click_seen(&mut rt, &issue.key());
    press(&mut rt, Key::Escape, Mods::default());
    assert_eq!(text_of(&rt, "page-hint-0"), "citar ou abrir");
    assert_eq!(text_of(&rt, "page-hint-1"), "abrir no navegador");
    crate::testing::tab_to(&mut rt, "host-read");
    rt.frame(0.016);
    assert!(
        rt.find("page-hint").is_none(),
        "on «Atualizar», the arrows do not move"
    );
}

/// The rows are a single Tab stop: from the sidebar to the field, Tab goes through a single row
/// (the chosen one), its controls and the links outside the rows; never through another row
/// or its controls («responder no chat» of the pending one, «ver no chat» of the unorganized
/// note).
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

/// A section header link pressed by keyboard keeps focus: «3 substituídas» becomes
/// «Esconder», and «Mostrar mais» becomes «Mostrar menos», in the same Tab spot.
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

/// Showing a «Inativos» row opens its group first.
#[test]
fn revealing_a_row_no_longer_in_effect_opens_its_group() {
    let (mut rt, _) = scene("projeto", SIZE);
    // Not on the page as read: the read that reveals it opens what shows it.
    let source = page(&rt).source.clone().unwrap();
    let old = source(&crate::sample::every_row())
        .unwrap()
        .sections
        .iter()
        .find(|s| s.kind == ClaimKind::Decision)
        .unwrap()
        .past[0]
        .claim
        .id;
    assert!(rt.find(&RowKey::Item(old).key()).is_none());
    rt.update(move |s, tx| crate::screens::project::reveal(s, tx, old));
    rt.frame(0.016);
    rt.frame(0.016);
    assert!(page(&rt).past_open.contains(&ClaimKind::Decision));
    assert!(rt.find(&RowKey::Item(old).key()).is_some());
    assert_eq!(page(&rt).selected, Some(RowKey::Item(old)));
}

/// Before any read, the issues and PRs section does not say a number.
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
    assert_eq!(text_of(&rt, "host-said"), "ainda não atualizado");
    assert!(rt.find("section-host-head-count").is_none());
}

/// Two repositories share one button, so the head keeps its height; its list leads to each one's
/// own menu, and Esc closes it.
#[test]
fn two_repositories_share_a_button_that_lists_them() {
    for size in [MIN_WINDOW, SIZE] {
        let (mut rt, _) = scene("projeto", size);
        assert_eq!(text_of(&rt, "page-repos-all"), "2 repositórios");
        let (all, standing) = (
            el(&rt, "page-repos-all").rect,
            el(&rt, "page-standing").rect,
        );
        assert_eq!(standing[1], all[1] + all[3] + 8.0, "{size:?}");
        click(&mut rt, "page-repos-all");
        assert!(rt.find("repo-list-1").is_some(), "{size:?}: one row each");
        press(&mut rt, Key::Escape, Mods::default());
        assert!(rt.find("repo-list").is_none(), "{size:?}: Esc closes it");
        click(&mut rt, "page-repos-all");
        click(&mut rt, "repo-list-1");
        assert!(rt.find("repo-list").is_none());
        assert_eq!(page(&rt).head.repo_menu, Some(1));
        assert!(rt.find("repo-menu-open").is_some());
    }
}

/// «responder» shows the question's box under the item, in the page; an option answers it there.
#[test]
fn a_pending_item_is_answered_on_the_page() {
    let (mut rt, jobs) = scene("projeto", SIZE);
    let link = find_key(&rt, |k| k.starts_with("row-") && k.ends_with("-answer"));
    let link = link[0].key.clone().unwrap();
    assert_eq!(text_of(&rt, &link), "responder");
    let q = rt.state.chat.shell.questions[0].clone();
    click(&mut rt, &link);
    let option = format!("option-{}-0", q.message.0);
    assert!(rt.find(&option).is_some());
    assert_eq!(text_of(&rt, &link), "fechar");
    click(&mut rt, &option);
    assert!(
        jobs.try_iter()
            .any(|(_, j)| j == Job::Answer(q.id, q.options[0].clone())),
        "answered without leaving the page"
    );
    assert!(matches!(rt.state.screen, Screen::Project(_)));
}

/// The first task of the page that can be completed, and its row's key.
fn open_task_row(rt: &Runtime<State>) -> (ibid_core::ids::ClaimId, String) {
    let id = rows(page(rt))
        .into_iter()
        .find_map(|r| match r {
            RowKey::Item(id) if crate::screens::project::open_task(page(rt), id) => Some(id),
            _ => None,
        })
        .expect("an open task");
    (id, RowKey::Item(id).key())
}

/// The box completes the task without opening it; done, the strip offers «Desfazer» (`Ctrl Z`),
/// which reopens it, and goes away after 8 s. Space on the row does the same.
#[test]
fn a_task_is_completed_from_its_row_and_taken_back() {
    use crate::worker::Event;
    use ibid_core::item_page::ItemAction;
    let asked = |jobs: &std::sync::mpsc::Receiver<(Seq, Job)>| {
        jobs.try_iter()
            .filter_map(|(seq, j)| match j {
                Job::ItemAct(id, a) => Some((seq, id, a)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let tell = |rt: &mut Runtime<State>, ev: Event| {
        rt.update(move |s, tx| crate::events::apply(s, tx, ev));
        rt.frame(0.016);
    };
    let (mut rt, jobs) = scene("projeto", SIZE);
    let (id, row) = open_task_row(&rt);
    let check = format!("{row}-check");
    assert_eq!(el(&rt, &check).role, "checkbox");
    click_seen(&mut rt, &check);
    click(&mut rt, &check);
    let sent = asked(&jobs);
    assert_eq!(sent.len(), 1, "one request, however many presses");
    assert_eq!((sent[0].1, sent[0].2), (id, ItemAction::Complete));
    assert!(rt.state.panel.is_none(), "the item did not open");
    tell(&mut rt, Event::Done(sent[0].0));
    assert_eq!(text_of(&rt, "task-strip-what"), "Concluída agora");
    let now = rt.elements().into_iter().find(|e| e.focused).unwrap();
    assert_ne!(now.key.as_deref(), Some(check.as_str()), "to the next row");
    assert!(now.key.unwrap().starts_with("row-"));
    press(&mut rt, Key::Command('z'), crate::testing::CTRL);
    let sent = asked(&jobs);
    assert_eq!((sent[0].1, sent[0].2), (id, ItemAction::Reopen));
    tell(&mut rt, Event::Done(sent[0].0));
    assert!(rt.find("task-strip").is_none());

    // By keyboard, and this time it does not work.
    rt.update(move |s, tx| {
        if let Screen::Project(p) = &mut s.screen {
            crate::screens::project::choose(&mut p.selected, tx, RowKey::Item(id));
        }
    });
    rt.frame(0.016);
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    let sent = asked(&jobs);
    assert_eq!((sent[0].1, sent[0].2), (id, ItemAction::Complete));
    let e = crate::worker::JobError::Item(ibid_core::usecases::ItemError::Store(
        ibid_core::ports::StoreError::Backend("disco cheio".into()),
    ));
    tell(&mut rt, Event::Failed(Some(sent[0].0), e));
    assert!(text_of(&rt, "task-error-why").ends_with("O item continua aberto."));
    click(&mut rt, "task-retry");
    let sent = asked(&jobs);
    assert_eq!((sent[0].1, sent[0].2), (id, ItemAction::Complete));
    tell(&mut rt, Event::Done(sent[0].0));
    assert!(rt.find("task-strip").is_some());
    rt.frame(8.1);
    rt.frame(0.016);
    assert!(rt.find("task-strip").is_none(), "gone after 8 s");
}

/// A task past its date says so, in the warning ink; a completed one never does.
#[test]
fn an_overdue_task_says_so() {
    let (mut rt, _) = scene("projeto", SIZE);
    let (id, row) = open_task_row(&rt);
    let yesterday = rt.state.chat.shell.now.date_naive().pred_opt().unwrap();
    rt.update(move |s, _| {
        if let Screen::Project(p) = &mut s.screen {
            let page = p.page.as_mut().unwrap();
            for l in page.sections.iter_mut().flat_map(|s| &mut s.listed) {
                if l.claim.id == id {
                    l.claim.due = Some(yesterday);
                }
            }
        }
    });
    rt.frame(0.016);
    let meta = text_of(&rt, &format!("{row}-meta"));
    assert!(meta.starts_with("venceu em 17/12"), "{meta}");
}

#[test]
fn a_cut_open_list_says_how_many_it_shows_of_how_many() {
    use ibid_core::project_page::CutList;
    let (mut rt, _) = scene("projeto", SIZE);
    assert!(find_key(&rt, |k| k.starts_with("host-cut")).is_empty());
    let repo = crate::sample::REPO.parse().unwrap();
    rt.update(move |s, _| {
        if let Screen::Project(p) = &mut s.screen
            && let Some(page) = &mut p.page
        {
            page.cut = vec![
                CutList {
                    repo,
                    shown: 300,
                    open: Some(412),
                },
                CutList {
                    repo: crate::sample::TOKENS.parse().unwrap(),
                    shown: 300,
                    open: None,
                },
            ];
        }
    });
    rt.frame(0.5);
    // The page has two repositories: each line says which.
    assert_eq!(
        text_of(&rt, "host-cut-0"),
        format!(
            "Mostrando os 300 mais recentes de 412 abertos em {}",
            crate::sample::REPO
        )
    );
    assert_eq!(
        text_of(&rt, "host-cut-1"),
        format!(
            "Mostrando os 300 mais recentes em {}",
            crate::sample::TOKENS
        )
    );
}

/// The images an item cites are thumbnails on its row: they arrive from the worker, the text says
/// their markers no more, and a click or Enter opens the viewer, never the item.
#[test]
fn the_images_an_item_cites_are_thumbnails_that_open_the_viewer() {
    let (notes, id, _) = crate::sample::project_with_images();
    let (mut rt, _replies) = crate::testing::with_model(&notes);
    // The notes are not among the loaded ones: the page asks for its own images.
    rt.state.chat.stream.cards.clear();
    rt.state.chat.stream.thumbs.clear();
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(id)));
    settle(&mut rt, "the four thumbnails", |rt| {
        let drawn = rt.state.chat.stream.thumbs.values().flatten().count();
        drawn == 4
    });
    rt.frame(0.016);
    let row = |start: &str| {
        let page = page(&rt).page.as_ref().expect("read");
        let mut lines = page.sections.iter().flat_map(|s| &s.listed);
        let line = lines.find(|l| l.claim.text.starts_with(start));
        RowKey::Item(line.expect("the item").claim.id).key()
    };
    let (home, task, idea, fact) = (
        row("Remover"),
        row("Alinhar"),
        row("Comparar"),
        row("A vers"),
    );
    assert_eq!(
        text_of(&rt, &format!("{home}-text")),
        "Remover o \"Minhas aulas\" da home"
    );
    assert_eq!(
        text_of(&rt, &format!("{task}-text")),
        "Alinhar o botão da [imagem 1] com a ação ao lado",
        "the sentence needs it"
    );
    assert!(rt.find(&format!("{task}-shot-0")).is_some());
    assert!(rt.find(&format!("{fact}-shots")).is_none());
    let second = format!("{idea}-shot-1");
    assert_eq!(
        el(&rt, &second).label.as_deref(),
        Some("Abrir a imagem 2 de 3")
    );

    click_seen(&mut rt, &second);
    let v = rt.state.viewer.as_ref().expect("the viewer opened");
    assert_eq!((v.at, v.images.len()), (1, 3));
    assert!(rt.state.panel.is_none(), "the click did not open the item");
    press(&mut rt, Key::Escape, Mods::default());
    rt.frame(0.016);
    assert!(rt.state.viewer.is_none());
    assert!(el(&rt, &second).focused, "the focus is back on it");
    press(&mut rt, Key::Enter, Mods::default());
    assert!(rt.state.viewer.is_some(), "Enter opens it too");
    assert!(rt.state.panel.is_none());
    press(&mut rt, Key::Escape, Mods::default());

    // The item's panel shows them under the text.
    let text = format!("{home}-text");
    click_seen(&mut rt, &text);
    settle(&mut rt, "the panel", |rt| rt.find("item-shot-0").is_some());
    assert_eq!(
        text_of(&rt, "item-text"),
        "Remover o \"Minhas aulas\" da home"
    );
    click(&mut rt, "item-shot-0");
    assert!(rt.state.viewer.is_some());
}
