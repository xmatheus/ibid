//! «Novo projeto» and «Vincular repositórios» without a window: the idle worker (`Worker::idle`) to
//! see what is requested and give the answers, or a real one over the fake GitHub.

use std::sync::mpsc::Receiver;

use ibid_core::host::RepoRef;
use ibid_core::ids::EntityId;
use ibid_core::ports::HostError;
use ibid_core::testing::FakeHost;
use ibid_core::usecases::{ImportError, NameError, RepoRow};
use rune::{Key, Mods, Runtime};

use super::{Purpose, Repos, Way};
use crate::nav::{Dest, go};
use crate::sample::{board_01, repo_rows};
use crate::state::{Screen, State};
use crate::testing::{
    CTRL, TestBackend, TestHost, chat_of, chat_rt, click, el, press, rt_sized, settle, text_of, typ,
};
use crate::worker::{Event, Job, JobError, ReposError, Seq, Worker};

type Inbox = Receiver<(Seq, Job)>;

fn focused(rt: &Runtime<State>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn project_named(rt: &Runtime<State>, name: &str) -> EntityId {
    chat_of(rt)
        .shell
        .projects
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no project {name}"))
        .id
}

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

/// The board 01 chat with the idle worker, in a window of `size`.
fn idle_at(size: (f32, f32)) -> (Runtime<State>, Inbox) {
    let mut rt = rt_sized(crate::testing::chat_state(board_01().chat()), size, false);
    let (worker, inbox) = Worker::idle();
    rt.update(|s, _| s.worker = Some(worker));
    (rt, inbox)
}

fn idle() -> (Runtime<State>, Inbox) {
    idle_at(crate::app::SIZE)
}

fn open(rt: &mut Runtime<State>) {
    rt.update(|s, tx| go(s, tx, Dest::NewProject));
    rt.frame(0.016);
}

/// The dialog's requests made since the last look (the window's own, like reading GitHub in the
/// first frame, are left out).
fn asked(inbox: &Inbox) -> Vec<(Seq, Job)> {
    inbox
        .try_iter()
        .filter(|(_, j)| {
            matches!(
                j,
                Job::Repos(..)
                    | Job::Import(..)
                    | Job::Link { .. }
                    | Job::CreateProject(_)
                    | Job::Project(..)
            )
        })
        .collect()
}

fn repos_seq(inbox: &Inbox) -> Seq {
    asked(inbox)
        .into_iter()
        .find_map(|(s, j)| matches!(j, Job::Repos(..)).then_some(s))
        .expect("a lista pedida")
}

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

/// The dialog in the second mode, with the board's list read.
fn listed(rt: &mut Runtime<State>, inbox: &Inbox) {
    open(rt);
    click(rt, "np-way-repos");
    let seq = repos_seq(inbox);
    let api = project_named(rt, "api");
    tell(rt, Event::Repos(seq, Ok(repo_rows(Some(api)))));
}

fn dialog(rt: &Runtime<State>) -> &super::NewProject {
    rt.state.new_project.as_ref().expect("o diálogo aberto")
}

/// Row `i`'s box is marked (the check drawn in it).
fn row_is_on(rt: &Runtime<State>, i: usize) -> bool {
    rt.find(&format!("np-row-{i}-on")).is_some()
}

#[test]
fn board_novo_projeto_by_hand() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    assert!(asked(&inbox).is_empty(), "opening asks for nothing");
    assert_eq!(text_of(&rt, "np-title"), "Novo projeto");
    assert_eq!(el(&rt, "np-dialog").rect[2], 640.0);
    assert_eq!(el(&rt, "np-ways").rect[3], 40.0);
    assert_eq!(text_of(&rt, "np-way-hand"), "Criar à mão");
    assert_eq!(text_of(&rt, "np-way-repos"), "De repositórios do GitHub");
    assert_eq!(
        focused(&rt).as_deref(),
        Some("np-name"),
        "focus on the name"
    );
    assert_eq!(text_of(&rt, "np-name-label"), "Nome");
    assert_eq!(
        text_of(&rt, "np-help"),
        "Para mandar uma nota para ele, escreva # e o nome."
    );
    assert!(el(&rt, "np-create").disabled, "waits for the name");
    typ(&mut rt, "orçamento da sede nova");
    assert_eq!(
        text_of(&rt, "np-help"),
        "Para mandar uma nota para ele, escreva #\"orçamento da sede nova\"."
    );
    assert!(!el(&rt, "np-create").disabled);
    assert_eq!(text_of(&rt, "np-create"), "Criar projeto");
    assert!(el(&rt, "field").inert, "the field behind receives nothing");
    // Only one primary in the window: the dialog's (the «Enviar» behind it is inert).
    let primary = crate::theme::theme(false).primary;
    let primaries: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|e| e.role == "button" && !e.inert && e.fill == primary)
        .filter_map(|e| e.key)
        .collect();
    assert_eq!(primaries, ["np-create"]);
}

#[test]
fn the_ways_are_one_tab_stop_switched_by_the_arrows() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    press(&mut rt, Key::Tab, Mods::SHIFT);
    assert_eq!(focused(&rt).as_deref(), Some("np-ways"));
    press(&mut rt, Key::Right, Mods::default());
    assert_eq!(dialog(&rt).way, Way::FromRepos);
    assert!(matches!(asked(&inbox)[..], [(_, Job::Repos(None, None))]));
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(dialog(&rt).way, Way::ByHand);
    press(&mut rt, Key::Right, Mods::default());
    assert!(asked(&inbox).is_empty(), "the list is requested only once");
}

#[test]
fn escape_closes_and_gives_the_focus_back_and_no_key_reaches_the_page() {
    let (mut rt, _inbox) = idle();
    click(&mut rt, "nav-new-project");
    assert!(rt.state.new_project.is_some(), "the sidebar row opens it");
    // Ctrl K does not open the search on top of the dialog.
    press(&mut rt, Key::Command('k'), CTRL);
    assert!(rt.state.palette.is_none());
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.new_project.is_none());
    assert_eq!(focused(&rt).as_deref(), Some("nav-new-project"));
    // «Cancelar» also closes.
    open(&mut rt);
    click(&mut rt, "np-cancel");
    assert!(rt.state.new_project.is_none());
}

#[test]
fn a_name_starting_with_hash_says_why_and_disables_create() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "#sede");
    assert_eq!(
        text_of(&rt, "np-help"),
        "O nome não pode começar com # nem com @. O # é só para marcar na nota."
    );
    assert!(el(&rt, "np-create").disabled);
    press(&mut rt, Key::Enter, Mods::default());
    assert!(asked(&inbox).is_empty(), "Enter does not create");
    // Quotes: the sentence that already exists.
    rt.update(|s, _| {
        s.new_project.as_mut().unwrap().name = rune::TextEdit::new("sede \"nova\"");
        super::name_edited(s);
    });
    rt.frame(0.016);
    assert_eq!(
        text_of(&rt, "np-help"),
        "O nome não pode começar com # nem com @, nem ter aspas ou quebra de linha."
    );
}

#[test]
fn a_taken_name_offers_to_go_to_that_project() {
    let (mut rt, _inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "Api");
    assert_eq!(text_of(&rt, "np-help"), "Já existe o projeto «api».");
    assert!(el(&rt, "np-create").disabled);
    assert_eq!(text_of(&rt, "np-go-to"), "Ir para api");
    let api = project_named(&rt, "api");
    click(&mut rt, "np-go-to");
    assert!(rt.state.new_project.is_none());
    assert!(matches!(&rt.state.screen, Screen::Project(p) if p.id == Some(api)));
}

#[test]
fn a_name_taken_between_typing_and_pressing_says_so_and_nothing_is_shown_in_the_field() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "reforma da sede");
    press(&mut rt, Key::Enter, Mods::default());
    press(&mut rt, Key::Enter, Mods::default());
    let creates: Vec<_> = asked(&inbox)
        .into_iter()
        .filter(|(_, j)| matches!(j, Job::CreateProject(_)))
        .collect();
    assert_eq!(creates.len(), 1, "a double press asks once");
    assert_eq!(creates[0].1, Job::CreateProject("reforma da sede".into()));
    assert!(el(&rt, "np-create-spin").key.is_some(), "carregando");
    assert!(el(&rt, "np-name").disabled, "o campo travado");
    let seq = creates[0].0;
    tell(
        &mut rt,
        Event::Failed(Some(seq), JobError::Project(NameError::Taken)),
    );
    assert_eq!(dialog(&rt).name_error, Some(NameError::Taken));
    assert!(el(&rt, "np-create").disabled);
    assert_eq!(
        chat_of(&rt).composer.send_error,
        None,
        "nothing in the field"
    );
}

#[test]
fn a_store_failure_says_not_created_and_the_primary_tries_again() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "reforma da sede");
    press(&mut rt, Key::Enter, Mods::default());
    let seq = asked(&inbox)[0].0;
    let gone = NameError::Store(ibid_core::ports::StoreError::Backend("ocupado".into()));
    tell(&mut rt, Event::Failed(Some(seq), JobError::Project(gone)));
    assert_eq!(text_of(&rt, "np-error"), "Não criado");
    assert_eq!(
        text_of(&rt, "np-error-why"),
        "o banco de notas não respondeu"
    );
    assert_eq!(text_of(&rt, "np-create"), "Tentar de novo");
    click(&mut rt, "np-create");
    assert!(matches!(asked(&inbox)[..], [(_, Job::CreateProject(_))]));
}

#[test]
fn creating_opens_the_new_project() {
    let db = crate::testing::db();
    let mut rt = crate::testing::on(&db);
    open(&mut rt);
    typ(&mut rt, "reforma da sede");
    press(&mut rt, Key::Enter, Mods::default());
    press(&mut rt, Key::Enter, Mods::default());
    settle(&mut rt, "o projeto aberto", |rt| {
        rt.state.new_project.is_none() && matches!(&rt.state.screen, Screen::Project(_))
    });
    assert_eq!(text_of(&rt, "page-name"), "reforma da sede");
    let names: Vec<_> = chat_of(&rt)
        .shell
        .projects
        .iter()
        .filter(|p| p.name == "reforma da sede")
        .collect();
    assert_eq!(names.len(), 1, "one project only");
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}

#[test]
fn board_novo_projeto_the_repo_list() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    assert_eq!(
        text_of(&rt, "np-intro"),
        "A lista vem do gh. Cada repositório escolhido vira um projeto, e o ibid passa a ler as issues e os PRs dele. Nada é escrito no GitHub."
    );
    assert_eq!(text_of(&rt, "np-count"), "81 repositórios");
    assert_eq!(
        el(&rt, "np-filter").label.as_deref(),
        Some("Filtrar 81 repositórios")
    );
    click(&mut rt, "np-filter");
    // The already linked one: marked, locked, and ↓ steps over it.
    assert!(row_is_on(&rt, 0) && el(&rt, "np-row-0").disabled);
    assert_eq!(
        text_of(&rt, "np-row-0-meta"),
        "já vinculado a site-institucional-da-cooperativa-2027"
    );
    assert_eq!(dialog(&rt).selected, 1, "starts at the first free one");
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(
        dialog(&rt).selected,
        4,
        "steps over the linked one and the one with the same name"
    );
    press(&mut rt, Key::Up, Mods::default());
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(
        dialog(&rt).selected,
        1,
        "the first already linked one is not a stop"
    );
    // The one with the same name as a project says which and offers to link to it.
    assert_eq!(text_of(&rt, "np-row-3-meta"), "já existe o projeto «api»");
    assert_eq!(text_of(&rt, "np-row-3-link"), "Vincular a api");
    assert_eq!(el(&rt, "np-row-3-link").role, "button", "it acts: a button");
    // The chosen row: only the background (after the transition).
    rt.frame(0.5);
    let sel = el(&rt, "np-row-1");
    assert_eq!(sel.fill, crate::theme::theme(false).tint_selected);
    assert_eq!(sel.border_color, None);
    typ(&mut rt, "filiais");
    assert_eq!(text_of(&rt, "np-count"), "2 de 81");
    assert!(rt.find("np-row-2").is_none());
    assert_eq!(
        text_of(&rt, "np-row-0-name"),
        "cooperativa-sul-filiais/emissor-nfe-pelotas"
    );
}

#[test]
fn the_list_draws_a_bounded_number_of_rows_and_the_filter_finds_the_rest() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    let many: Vec<RepoRow> = (0..1000)
        .map(|i| RepoRow {
            repo: repo(&format!("cooperativa-sul/repositorio-{i:04}")),
            taken: None,
            gone: false,
        })
        .collect();
    tell(&mut rt, Event::Repos(seq, Ok(many)));
    assert!(rt.find(&format!("np-row-{}", super::SHOWN - 1)).is_some());
    assert!(rt.find(&format!("np-row-{}", super::SHOWN)).is_none());
    assert_eq!(
        text_of(&rt, "np-more"),
        "Mais 900 repositórios: escreva no filtro para achar."
    );
    click(&mut rt, "np-filter");
    typ(&mut rt, "0999");
    assert_eq!(
        text_of(&rt, "np-row-0-name"),
        "cooperativa-sul/repositorio-0999"
    );
    assert!(rt.find("np-more").is_none());
}

#[test]
fn space_marks_and_the_button_counts() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    click(&mut rt, "np-filter");
    assert_eq!(text_of(&rt, "np-chosen"), "Nenhum escolhido");
    assert_eq!(text_of(&rt, "np-create"), "Criar projetos");
    assert!(el(&rt, "np-create").disabled);
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    assert!(row_is_on(&rt, 1));
    assert_eq!(text_of(&rt, "np-chosen"), "1 escolhido");
    assert_eq!(text_of(&rt, "np-create"), "Criar 1 projeto");
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    // A click on the row also marks.
    click(&mut rt, "np-row-5");
    assert_eq!(text_of(&rt, "np-chosen"), "3 escolhidos");
    assert_eq!(text_of(&rt, "np-create"), "Criar 3 projetos");
    assert_eq!(text_of(&rt, "np-create-cap"), "Ctrl ↵");
    assert_eq!(
        text_of(&rt, "np-filter"),
        "",
        "Space does not go into the filter"
    );
    // Again unmarks; the already linked one does not mark.
    click(&mut rt, "np-row-5");
    click(&mut rt, "np-row-0");
    assert_eq!(text_of(&rt, "np-chosen"), "2 escolhidos");
}

#[test]
fn ctrl_enter_creates_and_opens_the_first() {
    let db = crate::testing::db();
    let a = repo("cooperativa-sul/relatorios-conselho");
    let b = repo("cooperativa-sul/portal-transparencia-coopsul");
    let host = TestHost::new(FakeHost::new().with_repos(vec![b.clone(), a.clone()]));
    let mut backend = TestBackend::new(
        db.store.clone(),
        ibid_core::testing::FixedClock::at("2026-12-18T14:02:00Z"),
        None,
    );
    backend.host = Some(host.clone());
    let chat = crate::load::load_chat(&*db.store, &db.clock, crate::load::PAGE).unwrap();
    let mut rt = crate::testing::worker_rt(chat, backend);
    open(&mut rt);
    typ(&mut rt, "nada disso vai ao gh");
    assert!(host.fake.calls().is_empty(), "nothing on gh before asking");
    click(&mut rt, "np-way-repos");
    settle(&mut rt, "a lista", |rt| {
        matches!(
            rt.state.new_project.as_ref().and_then(|n| n.repos.as_ref()),
            Some(Repos::Listed(_))
        )
    });
    assert_eq!(host.fake.calls(), ["repos"]);
    click(&mut rt, "np-filter");
    // Marks the second row and then the first: the first one marked opens.
    press(&mut rt, Key::Down, Mods::default());
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    press(&mut rt, Key::Up, Mods::default());
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    press(&mut rt, Key::Enter, CTRL);
    press(&mut rt, Key::Enter, CTRL);
    settle(&mut rt, "o primeiro projeto aberto", |rt| {
        rt.state.new_project.is_none() && matches!(&rt.state.screen, Screen::Project(_))
    });
    assert_eq!(text_of(&rt, "page-name"), "relatorios-conselho");
    settle(&mut rt, "os dois na barra lateral", |rt| {
        chat_of(rt).shell.projects.len() == 2
    });
}

#[test]
fn a_partial_failure_keeps_the_dialog_and_names_what_was_not_made() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    for i in [1, 4, 5] {
        click(&mut rt, &format!("np-row-{i}"));
    }
    press(&mut rt, Key::Enter, CTRL);
    let (seq, job) = asked(&inbox).pop().unwrap();
    let rows = repo_rows(None);
    let (a, b, c) = (
        rows[1].repo.clone(),
        rows[4].repo.clone(),
        rows[5].repo.clone(),
    );
    assert_eq!(
        job,
        Job::Import(vec![a.clone(), b.clone(), c.clone()], vec![])
    );
    assert!(el(&rt, "np-row-1").disabled, "the list is locked");
    press(&mut rt, Key::Escape, Mods::default());
    assert!(
        rt.state.new_project.is_some(),
        "does not close while creating"
    );
    let a_id = EntityId::new(chrono::Utc::now());
    let c_id = EntityId::new(chrono::Utc::now());
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![(a_id, a.name().into()), (c_id, c.name().into())],
            not_made: vec![(b.clone(), ImportError::NameTaken)],
        },
    );
    assert!(rt.state.new_project.is_some(), "the dialog stays");
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "já vinculado a portal-transparencia-coopsul"
    );
    assert_eq!(
        text_of(&rt, "np-row-5-meta"),
        "já vinculado a emissor-nfe-pelotas"
    );
    assert_eq!(text_of(&rt, "np-fail-0"), "Não criado");
    assert_eq!(
        text_of(&rt, "np-fail-0-names"),
        "cooperativa-sul/relatorios-conselho"
    );
    assert_eq!(
        text_of(&rt, "np-fail-0-why"),
        "Já existe um projeto com o mesmo nome."
    );
    // The taken name: trying again would never work, so it leaves the marked ones and is not
    // offered.
    assert!(dialog(&rt).marked.is_empty(), "{:?}", dialog(&rt).marked);
    assert_ne!(text_of(&rt, "np-create"), "Tentar de novo");
    assert!(el(&rt, "np-create").disabled);
    let _ = b;
    // A read failure says the GitHub sentence.
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![],
            not_made: vec![(rows[4].repo.clone(), ImportError::Read(HostError::Offline))],
        },
    );
    assert_eq!(
        text_of(&rt, "np-fail-0-why"),
        "Não foi possível ler este repositório: o GitHub não respondeu. Confira a internet e tente de novo."
    );
}

/// Created and linked, and then the database failed during the read: the dialog says «Criado, ainda
/// não lido», never «Não criado», and the row is not offered again (it would hit the taken name).
#[test]
fn a_project_whose_read_failed_in_the_database_says_created_not_read() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    click(&mut rt, "np-row-1");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    let a = repo_rows(None)[1].repo.clone();
    let id = EntityId::new(chrono::Utc::now());
    rt.take_announcements();
    // As the worker sends it: among the made ones and, with the reason, among the failed ones.
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![(id, a.name().into())],
            not_made: vec![(
                a,
                ImportError::CreatedNotRead(
                    id,
                    ibid_core::ports::StoreError::Backend("ocupado".into()),
                ),
            )],
        },
    );
    assert!(rt.state.new_project.is_some(), "the dialog stays");
    assert_eq!(text_of(&rt, "np-fail-0"), "Criado, ainda não lido");
    assert_eq!(
        text_of(&rt, "np-fail-0-why"),
        "O banco de notas não respondeu."
    );
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "já vinculado a portal-transparencia-coopsul"
    );
    assert!(dialog(&rt).marked.is_empty(), "{:?}", dialog(&rt).marked);
    let heard = rt.take_announcements();
    assert!(
        heard.iter().any(|(t, _)| t == "1 projeto criado"),
        "{heard:?}"
    );
}

#[test]
fn the_list_while_asking_shows_the_spinner() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let _ = repos_seq(&inbox);
    assert!(rt.find("np-state-spin").is_some());
    assert_eq!(
        text_of(&rt, "np-state-text"),
        "Lendo seus repositórios no GitHub"
    );
    assert!(el(&rt, "np-create").disabled);
}

#[test]
fn the_list_with_no_match_says_what_it_has() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    click(&mut rt, "np-filter");
    typ(&mut rt, "sede-nova");
    assert_eq!(text_of(&rt, "np-count"), "0 de 81");
    assert_eq!(
        text_of(&rt, "np-state-text"),
        "Nenhum repositório com «sede-nova». A lista traz os seus e os das organizações em que você está."
    );
}

#[test]
fn the_list_without_gh_says_how_to_get_it_and_looks_again() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    tell(&mut rt, Event::Repos(seq, Err(ReposError::NoGh)));
    assert_eq!(
        text_of(&rt, "np-state-text"),
        "O programa gh não está instalado. O ibid lê o GitHub por ele. Instale o gh (cli.github.com), rode gh auth login num terminal e clique em Verificar de novo."
    );
    assert_eq!(text_of(&rt, "np-login-text"), "gh auth login");
    assert_eq!(text_of(&rt, "np-again"), "Verificar de novo");
    click(&mut rt, "np-again");
    assert!(matches!(asked(&inbox)[..], [(_, Job::Repos(None, None))]));
}

#[test]
fn the_list_without_an_account_says_how_to_log_in_and_looks_again() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    tell(
        &mut rt,
        Event::Repos(seq, Err(ReposError::Host(HostError::Unavailable, vec![]))),
    );
    assert_eq!(
        text_of(&rt, "np-state-text"),
        "O gh está sem login. Rode gh auth login num terminal e clique em Verificar de novo. Projetos criados à mão continuam funcionando."
    );
    assert_eq!(text_of(&rt, "np-login-text"), "gh auth login");
    assert_eq!(text_of(&rt, "np-again"), "Verificar de novo");
    click(&mut rt, "np-again");
    assert!(matches!(asked(&inbox)[..], [(_, Job::Repos(None, None))]));
}

#[test]
fn a_failed_list_says_why_and_when_and_tries_again_when_it_helps() {
    let (mut rt, inbox) = idle();
    // 5:20 pm in UTC: 2:20 pm in the notes' time zone.
    rt.update(|s, _| s.chat.shell.wall = "2026-12-18T17:20:00Z".parse().unwrap());
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    tell(
        &mut rt,
        Event::Repos(seq, Err(ReposError::Host(HostError::Offline, vec![]))),
    );
    assert_eq!(
        text_of(&rt, "np-state-text"),
        "Não foi possível ler a lista de repositórios: o GitHub não respondeu. Confira a internet e tente de novo."
    );
    assert_eq!(text_of(&rt, "np-state-when"), "Tentado às 14h20.");
    assert_eq!(text_of(&rt, "np-again"), "Tentar de novo");
    click(&mut rt, "np-again");
    let seq = repos_seq(&inbox);
    tell(
        &mut rt,
        Event::Repos(seq, Err(ReposError::Host(HostError::NotFound, vec![]))),
    );
    assert!(
        rt.find("np-again").is_none(),
        "trying again does not change"
    );
}

#[test]
fn the_dialog_cannot_close_while_creating() {
    let (mut rt, _inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "reforma da sede");
    press(&mut rt, Key::Enter, Mods::default());
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.new_project.is_some());
    click(&mut rt, "np-cancel");
    assert!(rt.state.new_project.is_some());
    rt.update(|s, tx| {
        crate::nav::escape(s, tx);
    });
    assert!(rt.state.new_project.is_some());
}

#[test]
fn closing_during_the_read_drops_the_reply_and_a_read_does_not_block_creating_by_hand() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let first = repos_seq(&inbox);
    // With the list still being read, creating by hand goes on.
    click(&mut rt, "np-way-hand");
    click(&mut rt, "np-name");
    typ(&mut rt, "reforma da sede");
    press(&mut rt, Key::Enter, Mods::default());
    assert!(matches!(&asked(&inbox)[..], [(_, Job::CreateProject(_))]));
    rt.update(|s, _| s.new_project.as_mut().unwrap().creating = None);
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.new_project.is_none());
    tell(&mut rt, Event::Repos(first, Ok(repo_rows(None))));
    assert!(rt.state.new_project.is_none(), "the answer reopens nothing");
    // Another read, closed before answering: its failure says nothing in the field.
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let second = repos_seq(&inbox);
    press(&mut rt, Key::Escape, Mods::default());
    tell(&mut rt, Event::Failed(Some(second), JobError::Panicked));
    assert_eq!(
        chat_of(&rt).composer.send_error,
        None,
        "nothing in the field"
    );
    assert!(!rt.state.new_project_asks.contains(&second));
}

#[test]
fn link_repositories_shows_only_the_list_and_marks_the_linked() {
    let (notes, id) = crate::sample::by_hand();
    let mut p = crate::screens::project::ProjectScreen::new(Some(id), String::new());
    p.page = Some(crate::sample::page(&notes, id));
    p.answered = true;
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..crate::testing::chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, crate::app::SIZE, false);
    let (worker, inbox) = Worker::idle();
    rt.update(|s, _| s.worker = Some(worker));
    assert_eq!(
        text_of(&rt, "page-link-repo"),
        "Vincular repositório do GitHub"
    );
    click(&mut rt, "page-link-repo");
    assert!(matches!(
        dialog(&rt).purpose,
        Purpose::Link { project, .. } if project == id
    ));
    assert!(rt.find("np-ways").is_none(), "only the list");
    assert_eq!(text_of(&rt, "np-title"), "Vincular repositórios");
    assert_eq!(
        text_of(&rt, "np-intro"),
        "A lista vem do gh. As issues e os PRs dos repositórios marcados aparecem neste projeto. Desmarcar desvincula o repositório e não apaga nada. Nada é escrito no GitHub."
    );
    let jobs: Vec<_> = asked(&inbox)
        .into_iter()
        .filter(|(_, j)| matches!(j, Job::Repos(..)))
        .collect();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].1, Job::Repos(Some(id), None));
    let mut rows = repo_rows(None);
    rows[1].taken = Some(ibid_core::usecases::Taken::Here);
    tell(&mut rt, Event::Repos(jobs[0].0, Ok(rows.clone())));
    // The already linked one comes marked and can be unmarked (to will be unlinked from this project).
    assert!(row_is_on(&rt, 1) && !el(&rt, "np-row-1").disabled);
    assert_eq!(text_of(&rt, "np-row-1-meta"), "já vinculado");
    // Linked to another project can also be linked here.
    assert!(!el(&rt, "np-row-0").disabled);
    click(&mut rt, "np-row-4");
    assert_eq!(text_of(&rt, "np-create"), "Vincular 1 repositório");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, job) = asked(&inbox).pop().unwrap();
    assert_eq!(
        job,
        Job::Link {
            project: id,
            repos: vec![rows[4].repo.clone()],
            unlink: vec![],
            accounts: vec![],
        }
    );
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![],
            read: read_of(vec![]),
        },
    );
    assert!(rt.state.new_project.is_none(), "linked: closes");
    assert!(
        asked(&inbox)
            .iter()
            .any(|(_, j)| matches!(j, Job::Project(asked_id, _) if *asked_id == id)),
        "the page is asked for again"
    );
}

#[test]
fn a_repo_named_like_a_project_links_to_it() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    let api = project_named(&rt, "api");
    click(&mut rt, "np-row-3-link");
    let n = dialog(&rt);
    assert!(
        matches!(&n.purpose, Purpose::Link { project, name } if *project == api && name == "api")
    );
    assert_eq!(n.marked, [repo("cooperativa-sul/api")], "already marked");
    assert!(matches!(&asked(&inbox)[..], [(_, Job::Repos(Some(p), None))] if *p == api));
}

#[test]
fn in_the_narrow_window_the_dialog_and_its_foot_stay_inside_and_the_list_shrinks() {
    let (mut rt, inbox) = idle_at((720.0, 480.0));
    listed(&mut rt, &inbox);
    let inside =
        |r: [f32; 4]| r[0] >= 0.0 && r[1] >= 0.0 && r[0] + r[2] <= 720.5 && r[1] + r[3] <= 480.5;
    for k in [
        "np-dialog",
        "np-foot",
        "np-create",
        "np-cancel",
        "np-filter",
    ] {
        assert!(inside(el(&rt, k).rect), "{k}: {:?}", el(&rt, k).rect);
    }
    assert_eq!(
        el(&rt, "np-dialog").rect[2],
        640.0,
        "fits in the 688 left over"
    );
    let list = el(&rt, "np-list").rect[3];
    assert!(
        (64.0..320.0).contains(&list),
        "the list shrinks first: {list}"
    );
}

#[test]
fn the_sidebar_row_opens_it_from_the_project_list() {
    let mut rt = chat_rt(board_01().chat());
    let row = el(&rt, "nav-new-project");
    assert_eq!(row.label.as_deref(), Some("Novo projeto"));
    let projects = el(&rt, "projects");
    assert!(
        row.path.starts_with(&projects.path),
        "at the end of the project list"
    );
    click(&mut rt, "nav-new-project");
    assert!(rt.state.new_project.is_some());
}

#[test]
fn the_search_go_to_row_opens_it_over_the_screen() {
    let (mut rt, inbox) = idle();
    press(&mut rt, Key::Command('k'), CTRL);
    assert!(rt.state.palette.is_some());
    rt.update(|s, tx| {
        let p = s.palette.as_ref().unwrap();
        let tr = crate::i18n::T(s.lang);
        let i = crate::screens::palette::rows(p, s, &tr)
            .iter()
            .position(|(_, r)| {
                *r == crate::screens::palette::Row::Go(Dest::NewProject, "Novo projeto".into())
            })
            .expect("the «Novo projeto» row in «Ir para»");
        crate::screens::palette::pick(s, tx, i);
    });
    rt.frame(0.016);
    assert!(rt.state.palette.is_none());
    assert!(rt.state.new_project.is_some());
    assert!(
        matches!(rt.state.screen, Screen::Chat),
        "the screen does not change"
    );
    assert!(asked(&inbox).is_empty());
}

// ---- Fix round 1 ----

/// The dialog with the board's list read and `n` repositories that did not become a project: half
/// with the name already used, a third that GitHub did not answer and the rest not found.
fn failing(rt: &mut Runtime<State>, inbox: &Inbox, n: usize) {
    listed(rt, inbox);
    let rows = repo_rows(None);
    let not_made: Vec<(RepoRef, ImportError)> = rows[11..11 + n]
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let e = match i % 3 {
                0 => ImportError::NameTaken,
                1 => ImportError::Read(HostError::Offline),
                _ => ImportError::Read(HostError::NotFound),
            };
            (r.repo.clone(), e)
        })
        .collect();
    for (r, _) in &not_made {
        rt.update(|s, _| s.new_project.as_mut().unwrap().marked.push(r.clone()));
    }
    press(rt, Key::Enter, CTRL);
    let (seq, _) = asked(inbox).pop().expect("the create request");
    tell(
        rt,
        Event::Imported {
            seq,
            made: vec![],
            not_made,
        },
    );
}

fn inside(r: [f32; 4], size: (f32, f32)) -> bool {
    r[0] >= -0.5 && r[1] >= -0.5 && r[0] + r[2] <= size.0 + 0.5 && r[1] + r[3] <= size.1 + 0.5
}

#[test]
fn six_and_thirty_failures_are_grouped_by_reason_and_the_foot_stays_visible() {
    for size in [crate::app::SIZE, (720.0, 480.0)] {
        for n in [6, 30] {
            let (mut rt, inbox) = idle_at(size);
            failing(&mut rt, &inbox, n);
            // The dialog enters growing: the measurements hold after the entrance.
            rt.frame(1.0);
            rt.frame(1.0);
            let what = format!("{n} falhas em {size:?}");
            // One block per reason, never one per repository.
            for g in 0..3 {
                assert!(
                    rt.find(&format!("np-fail-{g}")).is_some(),
                    "{what}: bloco {g}"
                );
            }
            assert!(rt.find("np-fail-3").is_none(), "{what}: three reasons");
            let k = n.div_ceil(3);
            assert_eq!(
                text_of(&rt, "np-fail-0"),
                format!("Não criados ({k})"),
                "{what}"
            );
            let names = el(&rt, "np-fail-0-names");
            assert!(names.truncate, "{what}: the names on one line");
            let dialog = el(&rt, "np-dialog").rect;
            let foot = el(&rt, "np-foot").rect;
            let fails = el(&rt, "np-fails").rect;
            let pick = el(&rt, "np-pick").rect;
            assert!(inside(dialog, size), "{what}: the dialog {dialog:?}");
            assert!(inside(foot, size), "{what}: the foot {foot:?}");
            assert!(
                foot[1] + foot[3] <= dialog[1] + dialog[3] + 0.5,
                "{what}: the foot inside the dialog"
            );
            assert!(
                fails[1] + fails[3] <= pick[1] + 0.5,
                "{what}: the failures above the list"
            );
            assert!(
                pick[1] + pick[3] <= foot[1] + 0.5,
                "{what}: the list above the foot"
            );
            assert!(
                el(&rt, "np-list").rect[3] >= crate::theme::size::ROW * 2.0 - 0.5,
                "{what}: the list keeps its minimum height"
            );
        }
    }
}

#[test]
fn each_failure_names_the_repository_once_and_the_sentence_has_no_backtick() {
    let (mut rt, inbox) = idle();
    failing(&mut rt, &inbox, 3);
    let rows = repo_rows(None);
    assert_eq!(text_of(&rt, "np-fail-1-names"), rows[12].repo.to_string());
    let why = text_of(&rt, "np-fail-1-why");
    assert_eq!(
        why,
        "Não foi possível ler este repositório: o GitHub não respondeu. Confira a internet e tente de novo."
    );
    // Inside «Novo projeto» nothing was created: the sentence says only what happened.
    assert_eq!(
        text_of(&rt, "np-fail-2-why"),
        "Este repositório não foi encontrado ou a conta não tem acesso."
    );
}

#[test]
fn a_renamed_repository_says_to_mark_the_new_name_in_the_list() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    let r = repo_rows(None)[11].repo.clone();
    rt.update(|s, _| s.new_project.as_mut().unwrap().marked.push(r.clone()));
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    let now = "cooperativa-sul/emissor-nfe".to_owned();
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![],
            not_made: vec![(r, ImportError::Read(HostError::Renamed { now }))],
        },
    );
    assert_eq!(
        text_of(&rt, "np-fail-0-why"),
        "Este repositório mudou de nome para cooperativa-sul/emissor-nfe. Marque cooperativa-sul/emissor-nfe na lista."
    );
}

#[test]
fn a_command_in_a_failure_comes_with_its_copy_block() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    let r = repo_rows(None)[11].repo.clone();
    rt.update(|s, _| s.new_project.as_mut().unwrap().marked.push(r.clone()));
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![],
            not_made: vec![(r, ImportError::Read(HostError::CannotRun))],
        },
    );
    assert!(!text_of(&rt, "np-fail-0-why").contains('`'));
    assert_eq!(text_of(&rt, "np-fail-0-cmd-0-text"), "gh --version");
}

#[test]
fn when_every_failure_is_the_missing_account_the_list_says_how_to_log_in() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    let rows = repo_rows(None);
    for i in [11, 12] {
        let r = rows[i].repo.clone();
        rt.update(move |s, _| s.new_project.as_mut().unwrap().marked.push(r));
    }
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![],
            not_made: vec![
                (
                    rows[11].repo.clone(),
                    ImportError::Read(HostError::Unavailable),
                ),
                (
                    rows[12].repo.clone(),
                    ImportError::Read(HostError::Unavailable),
                ),
            ],
        },
    );
    assert_eq!(dialog(&rt).repos, Some(Repos::NoAccount));
    assert!(rt.find("np-fail-0").is_none());
    assert_eq!(text_of(&rt, "np-login-text"), "gh auth login");
}

/// No dialog text shows a backtick: the commands go in the copy block.
#[test]
fn no_backtick_reaches_the_dialog_in_any_state_or_language() {
    use crate::boards_test::scene;
    for name in crate::scenes::SCENES
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| n.starts_with("novo-projeto") || n.starts_with("ligar"))
    {
        for lang in [crate::i18n::Lang::Pt, crate::i18n::Lang::En] {
            let rt = scene(name, lang, crate::app::SIZE, false);
            for e in rt.elements() {
                let t = e.text.unwrap_or_default();
                assert!(!t.contains('`'), "{name} {lang:?}: «{t}»");
            }
        }
    }
}

#[test]
fn choosing_the_repositories_with_a_click_puts_the_keys_on_the_filter() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    tell(&mut rt, Event::Repos(seq, Ok(repo_rows(None))));
    assert_eq!(
        focused(&rt).as_deref(),
        Some("np-filter"),
        "focus on the filter"
    );
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    assert!(row_is_on(&rt, 1), "Space marks without clicking the filter");
    // Back and forth: with the list already read, focus goes straight to the filter.
    click(&mut rt, "np-way-hand");
    click(&mut rt, "np-way-repos");
    assert_eq!(focused(&rt).as_deref(), Some("np-filter"));
}

#[test]
fn linked_but_not_read_says_so_and_keeps_the_dialog() {
    let (notes, id) = crate::sample::by_hand();
    let mut p = crate::screens::project::ProjectScreen::new(Some(id), String::new());
    p.page = Some(crate::sample::page(&notes, id));
    p.answered = true;
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..crate::testing::chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, crate::app::SIZE, false);
    let (worker, inbox) = Worker::idle();
    rt.update(|s, _| s.worker = Some(worker));
    click(&mut rt, "page-link-repo");
    let seq = repos_seq(&inbox);
    let rows = repo_rows(None);
    tell(&mut rt, Event::Repos(seq, Ok(rows.clone())));
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![],
            read: read_of(vec![(rows[4].repo.clone(), HostError::Offline)]),
        },
    );
    assert!(
        rt.state.new_project.is_some(),
        "stays to say what was not read"
    );
    assert_eq!(text_of(&rt, "np-unread"), "Vinculado, ainda não lido");
    assert_eq!(
        text_of(&rt, "np-unread-why"),
        "Não foi possível ler este repositório: o GitHub não respondeu. Confira a internet e tente de novo."
    );
    assert_eq!(text_of(&rt, "np-row-4-meta"), "já vinculado");
}

#[test]
fn an_import_that_breaks_says_so_in_the_list() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    tell(&mut rt, Event::Failed(Some(seq), JobError::Panicked));
    assert_eq!(text_of(&rt, "np-error"), "Não criado");
    assert_eq!(
        text_of(&rt, "np-error-why"),
        crate::i18n::T(crate::i18n::Lang::Pt).internal_error()
    );
}

#[test]
fn created_not_created_and_the_list_read_are_announced() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    rt.take_announcements();
    tell(&mut rt, Event::Repos(seq, Ok(repo_rows(None))));
    let heard = rt.take_announcements();
    assert!(
        heard.iter().any(|(t, _)| t == "81 repositórios"),
        "{heard:?}"
    );
    failing_again(&mut rt, &inbox);
    let heard = rt.take_announcements();
    assert!(
        heard
            .iter()
            .any(|(t, _)| t == "1 projeto criado, 1 não criado"),
        "{heard:?}"
    );
}

/// Two marked: one becomes a project, the other does not.
fn failing_again(rt: &mut Runtime<State>, inbox: &Inbox) {
    let rows = repo_rows(None);
    for i in [11, 12] {
        let r = rows[i].repo.clone();
        rt.update(move |s, _| s.new_project.as_mut().unwrap().marked.push(r));
    }
    press(rt, Key::Enter, CTRL);
    let (seq, _) = asked(inbox).pop().unwrap();
    tell(
        rt,
        Event::Imported {
            seq,
            made: vec![(
                EntityId::new(chrono::Utc::now()),
                rows[11].repo.name().into(),
            )],
            not_made: vec![(rows[12].repo.clone(), ImportError::NameTaken)],
        },
    );
}

#[test]
fn a_repo_named_like_a_project_or_reserved_is_drawn_unmarked() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    // 3: «cooperativa-sul/api», with the name of project api.
    assert!(!row_is_on(&rt, 3), "linked to nothing: no check");
    assert!(row_is_on(&rt, 0), "the already linked one stays marked");
}

#[test]
fn ctrl_enter_twice_sends_one_import() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    press(&mut rt, Key::Enter, CTRL);
    let imports = asked(&inbox)
        .into_iter()
        .filter(|(_, j)| matches!(j, Job::Import(..)))
        .count();
    assert_eq!(imports, 1);
}

#[test]
fn a_stale_list_does_not_reach_a_reopened_dialog() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let old = repos_seq(&inbox);
    press(&mut rt, Key::Escape, Mods::default());
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let new = repos_seq(&inbox);
    tell(&mut rt, Event::Repos(old, Err(ReposError::NoGh)));
    assert_eq!(
        dialog(&rt).repos,
        Some(Repos::Asking(new)),
        "the old one does not count"
    );
}

#[test]
fn from_the_search_the_focus_goes_back_to_who_opened_the_search() {
    let (mut rt, _inbox) = idle();
    click(&mut rt, "find-control");
    rt.update(|s, tx| {
        let p = s.palette.as_ref().unwrap();
        let tr = crate::i18n::T(s.lang);
        let i = crate::screens::palette::rows(p, s, &tr)
            .iter()
            .position(|(_, r)| matches!(r, crate::screens::palette::Row::Go(Dest::NewProject, _)))
            .unwrap();
        crate::screens::palette::pick(s, tx, i);
    });
    rt.frame(0.016);
    press(&mut rt, Key::Escape, Mods::default());
    assert_eq!(focused(&rt).as_deref(), Some("find-control"));
}

#[test]
fn clicking_a_row_chooses_it() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    click(&mut rt, "np-row-6");
    assert_eq!(dialog(&rt).selected, 6);
}

/// «Vincular repositórios» of a hand-made project, with the list read (`rows[1]` already linked to
/// it).
fn link_mode() -> (Runtime<State>, Inbox, EntityId, Vec<RepoRow>) {
    let (notes, id) = crate::sample::by_hand();
    let mut p = crate::screens::project::ProjectScreen::new(Some(id), String::new());
    p.page = Some(crate::sample::page(&notes, id));
    p.answered = true;
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..crate::testing::chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, crate::app::SIZE, false);
    let (worker, inbox) = Worker::idle();
    rt.update(|s, _| s.worker = Some(worker));
    click(&mut rt, "page-link-repo");
    let seq = repos_seq(&inbox);
    let mut rows = repo_rows(None);
    rows[1].taken = Some(ibid_core::usecases::Taken::Here);
    tell(&mut rt, Event::Repos(seq, Ok(rows.clone())));
    (rt, inbox, id, rows)
}

#[test]
fn in_link_mode_a_linked_repository_can_be_unmarked_to_unlink_it() {
    let (mut rt, inbox, id, rows) = link_mode();
    assert!(row_is_on(&rt, 1) && !el(&rt, "np-row-1").disabled);
    assert_eq!(text_of(&rt, "np-row-1-meta"), "já vinculado");
    click(&mut rt, "np-row-1");
    assert!(!row_is_on(&rt, 1));
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "será desvinculado deste projeto"
    );
    assert_eq!(text_of(&rt, "np-create"), "Desvincular 1 repositório");
    click(&mut rt, "np-row-4");
    assert_eq!(text_of(&rt, "np-create"), "Vincular 1 e desvincular 1");
    press(&mut rt, Key::Enter, CTRL);
    let (_, job) = asked(&inbox).pop().unwrap();
    assert_eq!(
        job,
        Job::Link {
            project: id,
            repos: vec![rows[4].repo.clone()],
            unlink: vec![rows[1].repo.clone()],
            accounts: vec![],
        }
    );
    // Nothing suggests GitHub changes (only the sentence that says nothing is deleted).
    for e in rt.elements() {
        let t = e
            .text
            .unwrap_or_default()
            .to_lowercase()
            .replace("não apaga nada", "");
        assert!(!t.contains("remov") && !t.contains("apag"), "«{t}»");
    }
}

#[test]
fn a_repository_linked_to_another_project_names_it() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    let notas = project_named(&rt, "notas");
    let mut rows = repo_rows(None);
    rows[0].taken = Some(ibid_core::usecases::Taken::Linked {
        project: notas,
        name: "notas".into(),
        also: vec![],
    });
    tell(&mut rt, Event::Repos(seq, Ok(rows)));
    assert_eq!(text_of(&rt, "np-row-0-meta"), "já vinculado a notas");
}

#[test]
fn the_live_name_check_is_the_rule_of_the_core() {
    let (mut rt, _inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "NOTAS");
    assert_eq!(dialog(&rt).name_error, Some(NameError::Taken));
    rt.update(|s, _| s.new_project.as_mut().unwrap().name = rune::TextEdit::new("nótas"));
    rt.update(|s, _| super::name_edited(s));
    assert_eq!(dialog(&rt).name_error, None, "an accent counts, as in core");
}

/// What «Vincular repositórios» read, for the fake requests: only `failed` counts for the dialog.
fn read_of(failed: Vec<(RepoRef, HostError)>) -> crate::health::ProjectRead {
    crate::health::ProjectRead {
        failed,
        of: Some(1),
        ..Default::default()
    }
}

/// The project «site» linked to `old`, on a real database, with the fake GitHub listing only
/// `listed` and `old` failing with `why`; the window already on the project page.
fn stale_link(
    old: &RepoRef,
    listed: Vec<RepoRef>,
    why: HostError,
) -> (Runtime<State>, crate::testing::Db, TestHost, EntityId) {
    let db = crate::testing::db();
    let site = pollster::block_on(ibid_core::usecases::create_project(
        &*db.store, &db.clock, "site",
    ))
    .unwrap();
    pollster::block_on(ibid_core::usecases::link_repo(
        &*db.store, &db.clock, site, old,
    ))
    .unwrap();
    let host = TestHost::new(FakeHost::new().with_repos(listed).failing(old.clone(), why));
    let mut backend = TestBackend::new(
        db.store.clone(),
        ibid_core::testing::FixedClock::at("2026-12-18T14:02:00Z"),
        None,
    );
    backend.host = Some(host.clone());
    let chat = crate::load::load_chat(&*db.store, &db.clock, crate::load::PAGE).unwrap();
    let mut rt = crate::testing::worker_rt(chat, backend);
    rt.update(move |s, tx| go(s, tx, Dest::Project(site)));
    settle(&mut rt, "a página do projeto", |rt| {
        rt.find("page-repo-0").is_some()
    });
    click(&mut rt, "page-actions");
    click(&mut rt, "page-menu-link");
    settle(&mut rt, "a lista", |rt| {
        matches!(
            rt.state.new_project.as_ref().and_then(|n| n.repos.as_ref()),
            Some(Repos::Listed(_))
        )
    });
    (rt, db, host, site)
}

#[test]
fn a_renamed_repository_is_cured_through_the_dialog() {
    let old = repo("cooperativa-sul/site");
    let new = repo("cooperativa-sul/site-novo");
    let (mut rt, db, host, site) = stale_link(
        &old,
        vec![new.clone()],
        HostError::Renamed {
            now: new.to_string(),
        },
    );
    // GitHub lists only the new name; the old one, linked, comes at the end, marked, and says why.
    assert_eq!(text_of(&rt, "np-row-0-name"), new.to_string());
    assert_eq!(text_of(&rt, "np-row-1-name"), old.to_string());
    assert!(row_is_on(&rt, 1) && !el(&rt, "np-row-1").disabled);
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "não está mais na lista do GitHub"
    );
    click(&mut rt, "np-row-0");
    click(&mut rt, "np-row-1");
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "será desvinculado deste projeto"
    );
    assert_eq!(text_of(&rt, "np-create"), "Vincular 1 e desvincular 1");
    press(&mut rt, Key::Enter, CTRL);
    settle(&mut rt, "o diálogo fechado", |rt| {
        rt.state.new_project.is_none()
    });
    assert_eq!(
        pollster::block_on(ibid_core::ports::Repos::repos_of_project(&*db.store, site)).unwrap(),
        vec![new]
    );
    let next = pollster::block_on(ibid_core::usecases::read_host(
        &*db.store,
        &*host.fake,
        &db.clock,
        Some(site),
    ))
    .unwrap();
    assert!(next.failed.is_empty(), "the next read does not fail");
}

#[test]
fn a_repository_not_found_is_unlinked_through_the_dialog() {
    let old = repo("cooperativa-sul/site-apagado");
    let (mut rt, db, _host, site) = stale_link(&old, vec![], HostError::NotFound);
    assert_eq!(text_of(&rt, "np-row-0-name"), old.to_string());
    click(&mut rt, "np-row-0");
    assert_eq!(text_of(&rt, "np-create"), "Desvincular 1 repositório");
    assert_eq!(
        text_of(&rt, "np-chosen"),
        "1 a desvincular",
        "the foot counts the changes"
    );
    // Only unlinks: the Ctrl ↵ hint follows the button's verb.
    assert!(
        text_of(&rt, "np-hints-2") == "desvincular",
        "{}",
        text_of(&rt, "np-hints-2")
    );
    press(&mut rt, Key::Enter, CTRL);
    settle(&mut rt, "o diálogo fechado", |rt| {
        rt.state.new_project.is_none()
    });
    assert!(
        pollster::block_on(ibid_core::ports::Repos::repos_of_project(&*db.store, site))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn two_repositories_with_the_same_name_make_one_project_and_the_other_is_not_shown_linked() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    let (a, b) = (
        repo("cooperativa-sul/reforma"),
        repo("joaopedro-coop/reforma"),
    );
    let rows: Vec<RepoRow> = [&a, &b]
        .iter()
        .map(|r| RepoRow {
            repo: (*r).clone(),
            taken: None,
            gone: false,
        })
        .collect();
    tell(&mut rt, Event::Repos(seq, Ok(rows)));
    click(&mut rt, "np-row-0");
    click(&mut rt, "np-row-1");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    let id = EntityId::new(chrono::Utc::now());
    tell(
        &mut rt,
        Event::Imported {
            seq,
            made: vec![(id, "reforma".into())],
            not_made: vec![(b.clone(), ImportError::NameTaken)],
        },
    );
    assert_eq!(text_of(&rt, "np-row-0-meta"), "já vinculado a reforma");
    // The second did not become a project: no «já vinculado»; the name now belongs to a project.
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "já existe o projeto «reforma»"
    );
    assert!(!row_is_on(&rt, 1));
    assert!(dialog(&rt).marked.is_empty());
    // Trying again would never work: it is not offered.
    assert_ne!(text_of(&rt, "np-create"), "Tentar de novo");
    assert!(el(&rt, "np-create").disabled);
}

/// `n` repositories that did not become a project, each for a different reason.
fn failing_apart(rt: &mut Runtime<State>, inbox: &Inbox, n: usize) {
    listed(rt, inbox);
    let rows = repo_rows(None);
    let not_made: Vec<(RepoRef, ImportError)> = rows[11..11 + n]
        .iter()
        .map(|r| {
            let now = format!("{}-novo", r.repo);
            (
                r.repo.clone(),
                ImportError::Read(HostError::Renamed { now }),
            )
        })
        .collect();
    for (r, _) in &not_made {
        rt.update(|s, _| s.new_project.as_mut().unwrap().marked.push(r.clone()));
    }
    press(rt, Key::Enter, CTRL);
    let (seq, _) = asked(inbox).pop().expect("the create request");
    tell(
        rt,
        Event::Imported {
            seq,
            made: vec![],
            not_made,
        },
    );
}

#[test]
fn thirty_distinct_reasons_stay_in_a_bounded_box_and_the_foot_stays_visible() {
    for size in [crate::app::SIZE, (720.0, 480.0)] {
        let (mut rt, inbox) = idle_at(size);
        failing_apart(&mut rt, &inbox, 30);
        rt.frame(1.0);
        rt.frame(1.0);
        let what = format!("30 motivos em {size:?}");
        assert!(
            rt.find("np-fail-29").is_some(),
            "{what}: one block per reason"
        );
        let dialog = el(&rt, "np-dialog").rect;
        let foot = el(&rt, "np-foot").rect;
        let fails = el(&rt, "np-fails").rect;
        let pick = el(&rt, "np-pick").rect;
        assert!(inside(foot, size), "{what}: the foot {foot:?}");
        assert!(foot[1] + foot[3] <= dialog[1] + dialog[3] + 0.5, "{what}");
        assert!(
            fails[3] <= crate::theme::size::FAILS + 0.5,
            "{what}: the box has a ceiling {fails:?}"
        );
        assert!(fails[1] + fails[3] <= pick[1] + 0.5, "{what}");
        assert!(
            el(&rt, "np-list").rect[3] >= crate::theme::size::ROW * 2.0 - 0.5,
            "{what}: the list keeps its minimum height"
        );
    }
}

#[test]
fn in_the_low_window_the_first_line_of_a_failure_carries_the_reason() {
    for lang in [crate::i18n::Lang::Pt, crate::i18n::Lang::En] {
        let (mut rt, inbox) = idle_at((720.0, 480.0));
        rt.update(move |s, _| s.lang = lang);
        listed(&mut rt, &inbox);
        let rows = repo_rows(None);
        let not_made: Vec<(RepoRef, ImportError)> = rows[11..21]
            .iter()
            .map(|r| (r.repo.clone(), ImportError::Read(HostError::Offline)))
            .chain([(rows[21].repo.clone(), ImportError::Read(HostError::Timeout))])
            .collect();
        for (r, _) in &not_made {
            rt.update(|s, _| s.new_project.as_mut().unwrap().marked.push(r.clone()));
        }
        press(&mut rt, Key::Enter, CTRL);
        let (seq, _) = asked(&inbox).pop().unwrap();
        tell(
            &mut rt,
            Event::Imported {
                seq,
                made: vec![],
                not_made,
            },
        );
        rt.frame(1.0);
        rt.frame(1.0);
        let reason = el(&rt, "np-fail-0-reason");
        let expect = match lang {
            crate::i18n::Lang::Pt => "o GitHub não respondeu",
            crate::i18n::Lang::En => "GitHub did not respond",
        };
        assert_eq!(reason.text.as_deref(), Some(expect));
        let r = reason.rect;
        let b = el(&rt, "np-fails").rect;
        assert!(
            r[1] >= b[1] - 0.5 && r[1] + r[3] <= b[1] + b[3] + 0.5,
            "{lang:?}: the reason is visible in the box {r:?} {b:?}"
        );
        assert!(
            r[0] + r[2] <= b[0] + b[2] + 0.5,
            "{lang:?}: the reason fits the width {r:?} {b:?}"
        );
        // The box receives focus and scrolls by keyboard.
        let fails = el(&rt, "np-fails");
        assert!(fails.focusable, "{lang:?}: the box takes focus");
    }
}

#[test]
fn the_box_of_failures_scrolls_with_the_keys() {
    let (mut rt, inbox) = idle_at((720.0, 480.0));
    failing_apart(&mut rt, &inbox, 10);
    rt.frame(1.0);
    rt.frame(1.0);
    let top = el(&rt, "np-fail-0").rect[1];
    rt.update(|_, tx| tx.focus("np-fails", false));
    rt.frame(0.016);
    press(&mut rt, Key::PageDown, Mods::default());
    rt.frame(1.0);
    rt.frame(1.0);
    assert!(
        el(&rt, "np-fail-0").rect[1] < top - 1.0,
        "the box scrolled: {top} → {}",
        el(&rt, "np-fail-0").rect[1]
    );
}

#[test]
fn the_foot_counts_the_changes_in_link_mode() {
    let (mut rt, _inbox, _id, _rows) = link_mode();
    assert!(
        rt.find("np-chosen").is_none(),
        "nothing to change: the footer does not count"
    );
    click(&mut rt, "np-row-1");
    assert_eq!(text_of(&rt, "np-chosen"), "1 a desvincular");
    click(&mut rt, "np-row-4");
    assert_eq!(text_of(&rt, "np-chosen"), "1 a vincular · 1 a desvincular");
}

#[test]
fn the_intro_of_link_mode_says_unlinking_deletes_nothing() {
    let (rt, ..) = link_mode();
    assert_eq!(
        text_of(&rt, "np-intro"),
        "A lista vem do gh. As issues e os PRs dos repositórios marcados aparecem neste projeto. Desmarcar desvincula o repositório e não apaga nada. Nada é escrito no GitHub."
    );
}

#[test]
fn a_failed_unlink_says_not_unlinked_and_the_result_is_announced() {
    let (mut rt, inbox, _id, rows) = link_mode();
    click(&mut rt, "np-row-1");
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    rt.take_announcements();
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![(
                rows[1].repo.clone(),
                ImportError::Repo(ibid_core::usecases::RepoError::Store(
                    ibid_core::ports::StoreError::Backend("ocupado".into()),
                )),
            )],
            read: read_of(vec![]),
        },
    );
    assert_eq!(text_of(&rt, "np-fail-0"), "Não desvinculado");
    let heard = rt.take_announcements();
    assert!(
        heard
            .iter()
            .any(|(t, _)| t == "1 repositório vinculado, 1 não desvinculado"),
        "{heard:?}"
    );
}

#[test]
fn a_link_that_closes_the_dialog_is_announced_and_clears_the_old_footer_failure() {
    let (mut rt, inbox, _id, rows) = link_mode();
    let old = rows[1].repo.clone();
    let failed = crate::health::HostHealth::Failed {
        failed: vec![(old.clone(), HostError::NotFound)],
        of: 1,
        last: None,
    };
    tell(&mut rt, Event::Host(failed));
    click(&mut rt, "np-row-1");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    rt.take_announcements();
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![],
            read: crate::health::ProjectRead {
                dropped: vec![old],
                of: Some(0),
                ..Default::default()
            },
        },
    );
    assert!(rt.state.new_project.is_none());
    assert_eq!(chat_of(&rt).shell.host, crate::health::HostHealth::NoRepos);
    let heard = rt.take_announcements();
    assert!(
        heard.iter().any(|(t, _)| t == "1 repositório desvinculado"),
        "{heard:?}"
    );
}

#[test]
fn a_repository_linked_to_two_projects_names_both() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    let notas = project_named(&rt, "notas");
    let mut rows = repo_rows(None);
    rows[0].taken = Some(ibid_core::usecases::Taken::Linked {
        project: notas,
        name: "notas".into(),
        also: vec!["api".into()],
    });
    rows[4].taken = Some(ibid_core::usecases::Taken::Linked {
        project: notas,
        name: "notas".into(),
        also: vec!["api".into(), "site".into()],
    });
    tell(&mut rt, Event::Repos(seq, Ok(rows)));
    assert_eq!(text_of(&rt, "np-row-0-meta"), "já vinculado a notas e api");
    assert_eq!(
        text_of(&rt, "np-row-4-meta"),
        "já vinculado a notas e mais 2"
    );
}

#[test]
fn inside_link_mode_a_renamed_repository_says_to_mark_it_in_this_list() {
    let (mut rt, inbox, _id, rows) = link_mode();
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    let now = "cooperativa-sul/emissor-nfe".to_owned();
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![],
            read: read_of(vec![(rows[4].repo.clone(), HostError::Renamed { now })]),
        },
    );
    let why = text_of(&rt, "np-unread-why");
    assert!(!why.contains("No projeto dele"), "«{why}»");
    assert_eq!(
        why,
        format!(
            "Este repositório mudou de nome para cooperativa-sul/emissor-nfe. Marque cooperativa-sul/emissor-nfe e desmarque {} nesta lista.",
            rows[4].repo
        )
    );
}

/// No dialog text shows a backtick, also in the failures the scenes do not have.
#[test]
fn no_backtick_in_any_failure_of_the_dialog() {
    let errors = [
        // gh's own backticks come back as backticks (its detail): outside here.
        HostError::Failed("erro estranho do gh".into()),
        HostError::Failed(String::new()),
        HostError::BadResponse,
        HostError::Unavailable,
        HostError::CannotRun,
        HostError::RateLimited,
    ];
    for lang in [crate::i18n::Lang::Pt, crate::i18n::Lang::En] {
        for e in &errors {
            // Creating from repositories.
            let (mut rt, inbox) = idle();
            rt.update(move |s, _| s.lang = lang);
            listed(&mut rt, &inbox);
            let rows = repo_rows(None);
            let r = rows[11].repo.clone();
            let r2 = rows[12].repo.clone();
            rt.update(|s, _| s.new_project.as_mut().unwrap().marked.push(r.clone()));
            press(&mut rt, Key::Enter, CTRL);
            let (seq, _) = asked(&inbox).pop().unwrap();
            tell(
                &mut rt,
                Event::Imported {
                    seq,
                    made: vec![(EntityId::new(chrono::Utc::now()), r2.name().into())],
                    not_made: vec![(r.clone(), ImportError::Read(e.clone()))],
                },
            );
            for el in rt.elements() {
                let t = el.text.unwrap_or_default();
                assert!(!t.contains('`'), "{lang:?} {e:?}: «{t}»");
            }
            // Linking, with what was not read and what was not linked.
            let (mut rt, inbox, _id, rows) = link_mode();
            rt.update(move |s, _| s.lang = lang);
            click(&mut rt, "np-row-4");
            click(&mut rt, "np-row-5");
            press(&mut rt, Key::Enter, CTRL);
            let (seq, _) = asked(&inbox).pop().unwrap();
            tell(
                &mut rt,
                Event::Linked {
                    seq,
                    not_linked: vec![(rows[5].repo.clone(), ImportError::Read(e.clone()))],
                    read: read_of(vec![(rows[4].repo.clone(), e.clone())]),
                },
            );
            for el in rt.elements() {
                let t = el.text.unwrap_or_default();
                assert!(!t.contains('`'), "vincular {lang:?} {e:?}: «{t}»");
            }
        }
    }
}

#[test]
fn while_reading_the_list_shows_waiting_rows_and_keeps_its_height() {
    for size in [crate::app::SIZE, (720.0, 480.0)] {
        let (mut rt, inbox) = idle_at(size);
        open(&mut rt);
        click(&mut rt, "np-way-repos");
        let seq = repos_seq(&inbox);
        rt.frame(1.0);
        rt.frame(1.0);
        for i in 0..6 {
            assert!(
                rt.find(&format!("np-skel-{i}")).is_some(),
                "{size:?}: row {i}"
            );
        }
        assert_eq!(
            text_of(&rt, "np-state-text"),
            "Lendo seus repositórios no GitHub"
        );
        assert!(
            el(&rt, "np-filter").disabled,
            "still reading: dimmed, not gone"
        );
        let waiting = el(&rt, "np-list").rect;
        // The sentence lines up with the rows' name.
        let line = el(&rt, "np-state-text").rect;
        tell(&mut rt, Event::Repos(seq, Ok(repo_rows(None))));
        rt.frame(1.0);
        assert!(
            rt.find("np-skel-0").is_none(),
            "{size:?}: the waiting ones disappear"
        );
        assert_eq!(el(&rt, "np-list").rect, waiting, "{size:?}: no jump");
        assert_eq!(line[0], el(&rt, "np-row-0-name").rect[0], "{size:?}");
        // Requested again («Tentar de novo»): the same rows.
        rt.update(|s, _| super::ask(s));
        rt.frame(0.016);
        assert!(rt.find("np-skel-0").is_some());
    }
}

/// GitHub did not list, but the project's linked repositories came beside the error: they show,
/// marked, with what failed above them, and unmarking one unlinks it without GitHub.
#[test]
fn without_the_github_list_the_linked_repositories_can_still_be_unlinked() {
    let (notes, id) = crate::sample::by_hand();
    let mut p = crate::screens::project::ProjectScreen::new(Some(id), String::new());
    p.page = Some(crate::sample::page(&notes, id));
    p.answered = true;
    let s = State {
        screen: Screen::Project(Box::new(p)),
        ..crate::testing::chat_state(notes.chat())
    };
    let mut rt = rt_sized(s, crate::app::SIZE, false);
    let (worker, inbox) = Worker::idle();
    rt.update(|s, _| s.worker = Some(worker));
    click(&mut rt, "page-link-repo");
    let seq = repos_seq(&inbox);
    let linked = repo_rows(None)
        .into_iter()
        .take(2)
        .map(|mut r| {
            r.taken = Some(ibid_core::usecases::Taken::Here);
            r
        })
        .collect::<Vec<_>>();
    tell(
        &mut rt,
        Event::Repos(
            seq,
            Err(ReposError::Host(HostError::Offline, linked.clone())),
        ),
    );
    assert_eq!(text_of(&rt, "np-list-failed"), "Não lido");
    assert_eq!(
        text_of(&rt, "np-list-failed-why"),
        "Aparecem só os repositórios já vinculados a este projeto. Dá para desvincular mesmo sem o GitHub."
    );
    assert!(row_is_on(&rt, 0) && row_is_on(&rt, 1));
    click(&mut rt, "np-row-1");
    press(&mut rt, Key::Enter, CTRL);
    let (_, job) = asked(&inbox).pop().unwrap();
    assert!(
        matches!(&job, Job::Link { project, repos, unlink, .. }
            if *project == id && repos.is_empty() && *unlink == [linked[1].repo.clone()]),
        "{job:?}"
    );
}

/// Linked, and then the database failed during the read: the dialog says «Vinculado, ainda não lido»,
/// never «Não vinculado», and the row stays linked.
#[test]
fn a_link_whose_read_failed_in_the_database_says_linked_not_read() {
    let (mut rt, inbox, _id, rows) = link_mode();
    click(&mut rt, "np-row-4");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, _) = asked(&inbox).pop().unwrap();
    rt.take_announcements();
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![(
                rows[4].repo.clone(),
                ImportError::LinkedNotRead(ibid_core::ports::StoreError::Backend("ocupado".into())),
            )],
            read: read_of(vec![]),
        },
    );
    assert_eq!(text_of(&rt, "np-fail-0"), "Vinculado, ainda não lido");
    assert_eq!(
        text_of(&rt, "np-fail-0-why"),
        "O banco de notas não respondeu."
    );
    assert!(row_is_on(&rt, 4));
    assert_eq!(text_of(&rt, "np-row-4-meta"), "já vinculado");
    let heard = rt.take_announcements();
    assert!(
        heard
            .iter()
            .any(|(t, _)| t.contains("1 repositório vinculado")),
        "{heard:?}"
    );
}

fn accounts(logins: &[&str]) -> Vec<ibid_core::host::HostAccount> {
    let account = |(i, login): (usize, &&str)| ibid_core::host::HostAccount {
        login: (*login).to_owned(),
        active: i == 0,
    };
    logins.iter().enumerate().map(account).collect()
}

/// With several `gh` accounts the person picks whose repositories the list shows; those marked in
/// each one stay marked and go with their own account.
#[test]
fn each_repository_goes_with_the_account_it_was_marked_in() {
    let row = |r: &str| RepoRow {
        repo: repo(r),
        taken: None,
        gone: false,
    };
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let asks = asked(&inbox);
    assert_eq!(asks[0].1, Job::Repos(None, None));
    assert!(rt.find("np-account").is_none(), "nothing to choose yet");
    tell(
        &mut rt,
        Event::Accounts(asks[0].0, accounts(&["maria", "joao-coop"])),
    );
    tell(
        &mut rt,
        Event::Repos(asks[0].0, Ok(vec![row("maria/horta")])),
    );
    assert_eq!(dialog(&rt).account.as_deref(), Some("maria"), "the active");
    click(&mut rt, "np-row-0");

    click(&mut rt, "np-account-1");
    let asks = asked(&inbox);
    assert_eq!(asks[0].1, Job::Repos(None, Some("joao-coop".into())));
    // Its list failing leaves the accounts there to go back to.
    let gone = HostError::NoAccount("joao-coop".into());
    tell(
        &mut rt,
        Event::Repos(asks[0].0, Err(ReposError::Host(gone, vec![]))),
    );
    assert!(text_of(&rt, "np-state-text").contains("joao-coop não está mais no gh"));
    click(&mut rt, "np-again");
    let asks = asked(&inbox);
    assert_eq!(asks[0].1, Job::Repos(None, Some("joao-coop".into())));
    tell(
        &mut rt,
        Event::Repos(asks[0].0, Ok(vec![row("coop/folha")])),
    );
    click(&mut rt, "np-row-0");
    assert_eq!(text_of(&rt, "np-chosen"), "2 escolhidos");
    click(&mut rt, "np-create");
    let (horta, folha) = (repo("maria/horta"), repo("coop/folha"));
    assert_eq!(
        asked(&inbox)[0].1,
        Job::Import(
            vec![horta.clone(), folha.clone()],
            vec![(horta, "maria".into()), (folha, "joao-coop".into())]
        )
    );
}

/// One account: the dialog is as it was.
#[test]
fn with_one_account_there_is_nothing_to_choose() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    assert!(rt.find("np-account-row").is_none());
}
