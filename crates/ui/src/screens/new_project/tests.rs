//! «Novo projeto» e «Ligar repositórios» sem janela: o trabalhador parado (`Worker::idle`) para
//! ver o que é pedido e dar as respostas, ou um de verdade sobre o GitHub de mentira.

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
        .unwrap_or_else(|| panic!("sem o projeto {name}"))
        .id
}

fn tell(rt: &mut Runtime<State>, ev: Event) {
    rt.update(move |s, tx| crate::events::apply(s, tx, ev));
    rt.frame(0.016);
}

/// O chat do board 01 com o trabalhador parado, numa janela de `size`.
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

/// Os pedidos do diálogo feitos desde a última olhada (os da janela, como ler o GitHub no
/// primeiro quadro, ficam de fora).
fn asked(inbox: &Inbox) -> Vec<(Seq, Job)> {
    inbox
        .try_iter()
        .filter(|(_, j)| {
            matches!(
                j,
                Job::Repos(_)
                    | Job::Import(_)
                    | Job::Link { .. }
                    | Job::CreateProject(_)
                    | Job::Project(_)
            )
        })
        .collect()
}

fn repos_seq(inbox: &Inbox) -> Seq {
    asked(inbox)
        .into_iter()
        .find_map(|(s, j)| matches!(j, Job::Repos(_)).then_some(s))
        .expect("a lista pedida")
}

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

/// O diálogo no segundo jeito, com a lista do board lida.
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

/// A caixa da linha `i` está marcada (o visto desenhado nela).
fn row_is_on(rt: &Runtime<State>, i: usize) -> bool {
    rt.find(&format!("np-row-{i}-on")).is_some()
}

#[test]
fn board_novo_projeto_by_hand() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    assert!(asked(&inbox).is_empty(), "abrir não pede nada");
    assert_eq!(text_of(&rt, "np-title"), "Novo projeto");
    assert_eq!(el(&rt, "np-dialog").rect[2], 640.0);
    assert_eq!(el(&rt, "np-ways").rect[3], 40.0);
    assert_eq!(text_of(&rt, "np-way-hand"), "Criar à mão");
    assert_eq!(
        text_of(&rt, "np-way-repos"),
        "A partir de repositórios do GitHub"
    );
    assert_eq!(focused(&rt).as_deref(), Some("np-name"), "o foco no nome");
    assert_eq!(text_of(&rt, "np-name-label"), "Nome");
    assert_eq!(
        text_of(&rt, "np-help"),
        "Notas vão para ele com # e o nome."
    );
    assert!(el(&rt, "np-create").disabled, "espera o nome");
    typ(&mut rt, "orçamento da sede nova");
    assert_eq!(
        text_of(&rt, "np-help"),
        "Notas vão para ele com #\"orçamento da sede nova\"."
    );
    assert!(!el(&rt, "np-create").disabled);
    assert_eq!(text_of(&rt, "np-create"), "Criar projeto");
    assert!(el(&rt, "field").inert, "o campo atrás não recebe nada");
    // Um só principal na janela: o do diálogo (o «Enviar» atrás está inerte).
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
    assert!(matches!(asked(&inbox)[..], [(_, Job::Repos(None))]));
    press(&mut rt, Key::Left, Mods::default());
    assert_eq!(dialog(&rt).way, Way::ByHand);
    press(&mut rt, Key::Right, Mods::default());
    assert!(asked(&inbox).is_empty(), "a lista é pedida uma vez só");
}

#[test]
fn escape_closes_and_gives_the_focus_back_and_no_key_reaches_the_page() {
    let (mut rt, _inbox) = idle();
    click(&mut rt, "nav-new-project");
    assert!(
        rt.state.new_project.is_some(),
        "a linha da barra lateral abre"
    );
    // Ctrl K não abre a busca por cima do diálogo.
    press(&mut rt, Key::Command('k'), CTRL);
    assert!(rt.state.palette.is_none());
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.new_project.is_none());
    assert_eq!(focused(&rt).as_deref(), Some("nav-new-project"));
    // «Cancelar» também fecha.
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
    assert!(asked(&inbox).is_empty(), "Enter não cria");
    // Aspas: a frase que já existe.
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
    assert_eq!(creates.len(), 1, "um aperto duplo pede uma vez");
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
    assert_eq!(chat_of(&rt).composer.send_error, None, "nada no campo");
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
    assert_eq!(names.len(), 1, "um projeto só");
    assert_eq!(focused(&rt).as_deref(), Some("field"));
}

#[test]
fn board_novo_projeto_the_repo_list() {
    let (mut rt, inbox) = idle();
    listed(&mut rt, &inbox);
    assert_eq!(
        text_of(&rt, "np-intro"),
        "Lidos pelo gh. Cada repositório escolhido vira um projeto, e o ibid passa a ler as issues e os PRs dele. Nada é escrito no GitHub."
    );
    assert_eq!(text_of(&rt, "np-count"), "81 repositórios");
    assert_eq!(
        el(&rt, "np-filter").label.as_deref(),
        Some("Filtrar 81 repositórios")
    );
    click(&mut rt, "np-filter");
    // O já ligado: marcado, travado, e o ↓ passa por cima.
    assert!(row_is_on(&rt, 0) && el(&rt, "np-row-0").disabled);
    assert_eq!(
        text_of(&rt, "np-row-0-meta"),
        "já ligado a site-institucional-da-cooperativa-2027"
    );
    assert_eq!(dialog(&rt).selected, 1, "começa na primeira livre");
    press(&mut rt, Key::Down, Mods::default());
    assert_eq!(
        dialog(&rt).selected,
        4,
        "passa pelo ligado e pelo de mesmo nome"
    );
    press(&mut rt, Key::Up, Mods::default());
    press(&mut rt, Key::Up, Mods::default());
    assert_eq!(dialog(&rt).selected, 1, "o primeiro já ligado não é parada");
    // O de mesmo nome de um projeto diz qual e oferece ligar a ele.
    assert_eq!(text_of(&rt, "np-row-3-meta"), "já existe o projeto «api»");
    assert_eq!(text_of(&rt, "np-row-3-link"), "Ligar a api");
    // A linha escolhida: só o fundo (depois da transição).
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
    // Um clique na linha também marca.
    click(&mut rt, "np-row-5");
    assert_eq!(text_of(&rt, "np-chosen"), "3 escolhidos");
    assert_eq!(text_of(&rt, "np-create"), "Criar 3 projetos");
    assert_eq!(text_of(&rt, "np-create-cap"), "Ctrl ↵");
    assert_eq!(
        text_of(&rt, "np-filter"),
        "",
        "o Espaço não entra no filtro"
    );
    // De novo desmarca; o já ligado não marca.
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
    assert!(host.fake.calls().is_empty(), "nada no gh antes de pedir");
    click(&mut rt, "np-way-repos");
    settle(&mut rt, "a lista", |rt| {
        matches!(
            rt.state.new_project.as_ref().and_then(|n| n.repos.as_ref()),
            Some(Repos::Listed(_))
        )
    });
    assert_eq!(host.fake.calls(), ["repos"]);
    click(&mut rt, "np-filter");
    // Marca a segunda linha e depois a primeira: a primeira marcada abre.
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
    assert_eq!(job, Job::Import(vec![a.clone(), b.clone(), c.clone()]));
    assert!(el(&rt, "np-row-1").disabled, "a lista travada");
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.new_project.is_some(), "não fecha enquanto cria");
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
    assert!(rt.state.new_project.is_some(), "o diálogo fica");
    assert_eq!(
        text_of(&rt, "np-row-1-meta"),
        "já ligado a portal-transparencia-coopsul"
    );
    assert_eq!(
        text_of(&rt, "np-row-5-meta"),
        "já ligado a emissor-nfe-pelotas"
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
    assert_eq!(dialog(&rt).marked, [b], "o que não foi fica marcado");
    assert_eq!(text_of(&rt, "np-create"), "Tentar de novo");
    // Uma falha de leitura diz a frase do GitHub.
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
        "O programa gh não está instalado. O ibid lê o GitHub por ele. Instale o gh (cli.github.com), rode gh auth login num terminal e procure de novo."
    );
    assert_eq!(text_of(&rt, "np-login-text"), "gh auth login");
    assert_eq!(text_of(&rt, "np-again"), "Procurar o gh de novo");
    click(&mut rt, "np-again");
    assert!(matches!(asked(&inbox)[..], [(_, Job::Repos(None))]));
}

#[test]
fn the_list_without_an_account_says_how_to_log_in_and_looks_again() {
    let (mut rt, inbox) = idle();
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    tell(
        &mut rt,
        Event::Repos(seq, Err(ReposError::Host(HostError::Unavailable))),
    );
    assert_eq!(
        text_of(&rt, "np-state-text"),
        "O gh está sem conta. Rode gh auth login num terminal e procure de novo. Projetos criados à mão continuam funcionando."
    );
    assert_eq!(text_of(&rt, "np-login-text"), "gh auth login");
    assert_eq!(text_of(&rt, "np-again"), "Procurar de novo");
    click(&mut rt, "np-again");
    assert!(matches!(asked(&inbox)[..], [(_, Job::Repos(None))]));
}

#[test]
fn a_failed_list_says_why_and_when_and_tries_again_when_it_helps() {
    let (mut rt, inbox) = idle();
    // 17h20 em UTC: 14h20 no fuso das notas.
    rt.update(|s, _| s.chat.shell.wall = "2026-12-18T17:20:00Z".parse().unwrap());
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let seq = repos_seq(&inbox);
    tell(
        &mut rt,
        Event::Repos(seq, Err(ReposError::Host(HostError::Offline))),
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
        Event::Repos(seq, Err(ReposError::Host(HostError::NotFound))),
    );
    assert!(rt.find("np-again").is_none(), "tentar de novo não muda");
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
    // Com a lista ainda sendo lida, criar à mão segue.
    click(&mut rt, "np-way-hand");
    click(&mut rt, "np-name");
    typ(&mut rt, "reforma da sede");
    press(&mut rt, Key::Enter, Mods::default());
    assert!(matches!(&asked(&inbox)[..], [(_, Job::CreateProject(_))]));
    rt.update(|s, _| s.new_project.as_mut().unwrap().creating = None);
    press(&mut rt, Key::Escape, Mods::default());
    assert!(rt.state.new_project.is_none());
    tell(&mut rt, Event::Repos(first, Ok(repo_rows(None))));
    assert!(rt.state.new_project.is_none(), "a resposta não reabre nada");
    // Outra leitura, fechada antes de responder: a falha dela não diz nada no campo.
    open(&mut rt);
    click(&mut rt, "np-way-repos");
    let second = repos_seq(&inbox);
    press(&mut rt, Key::Escape, Mods::default());
    tell(&mut rt, Event::Failed(Some(second), JobError::Panicked));
    assert_eq!(chat_of(&rt).composer.send_error, None, "nada no campo");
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
        "Ligar a um repositório do GitHub"
    );
    click(&mut rt, "page-link-repo");
    assert!(matches!(
        dialog(&rt).purpose,
        Purpose::Link { project, .. } if project == id
    ));
    assert!(rt.find("np-ways").is_none(), "só a lista");
    assert_eq!(text_of(&rt, "np-title"), "Ligar repositórios");
    assert_eq!(
        text_of(&rt, "np-intro"),
        "Lidos pelo gh. O ibid lê neste projeto as issues e os PRs dos repositórios marcados; desmarcar um o desliga deste projeto. Nada é escrito no GitHub."
    );
    let jobs: Vec<_> = asked(&inbox)
        .into_iter()
        .filter(|(_, j)| matches!(j, Job::Repos(_)))
        .collect();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].1, Job::Repos(Some(id)));
    let mut rows = repo_rows(None);
    rows[1].taken = Some(ibid_core::usecases::Taken::Here);
    tell(&mut rt, Event::Repos(jobs[0].0, Ok(rows.clone())));
    // O já ligado vem marcado e pode ser desmarcado (para desligar deste projeto).
    assert!(row_is_on(&rt, 1) && !el(&rt, "np-row-1").disabled);
    assert_eq!(text_of(&rt, "np-row-1-meta"), "já ligado");
    // Ligado a outro projeto também pode ser ligado aqui.
    assert!(!el(&rt, "np-row-0").disabled);
    click(&mut rt, "np-row-4");
    assert_eq!(text_of(&rt, "np-create"), "Ligar 1 repositório");
    press(&mut rt, Key::Enter, CTRL);
    let (seq, job) = asked(&inbox).pop().unwrap();
    assert_eq!(
        job,
        Job::Link {
            project: id,
            repos: vec![rows[4].repo.clone()],
            unlink: vec![],
        }
    );
    tell(
        &mut rt,
        Event::Linked {
            seq,
            not_linked: vec![],
            unread: vec![],
        },
    );
    assert!(rt.state.new_project.is_none(), "ligado: fecha");
    assert!(
        asked(&inbox).iter().any(|(_, j)| *j == Job::Project(id)),
        "a página é pedida de novo"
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
    assert_eq!(n.marked, [repo("cooperativa-sul/api")], "já marcado");
    assert!(matches!(&asked(&inbox)[..], [(_, Job::Repos(Some(p)))] if *p == api));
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
        "cabe nos 688 que sobram"
    );
    let list = el(&rt, "np-list").rect[3];
    assert!(
        (64.0..320.0).contains(&list),
        "a lista encolhe primeiro: {list}"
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
        "no fim da lista de projetos"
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
            .expect("a linha «Novo projeto» em «Ir para»");
        crate::screens::palette::pick(s, tx, i);
    });
    rt.frame(0.016);
    assert!(rt.state.palette.is_none());
    assert!(rt.state.new_project.is_some());
    assert!(matches!(rt.state.screen, Screen::Chat), "a tela não muda");
    assert!(asked(&inbox).is_empty());
}

// ---- Fix round 1 ----

/// O diálogo com a lista do board lida e `n` repositórios que não viraram projeto: metade com o
/// nome já usado, um terço que o GitHub não respondeu e o resto não encontrado.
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
    let (seq, _) = asked(inbox).pop().expect("o pedido de criar");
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
            // O diálogo entra crescendo: as medidas valem depois da entrada.
            rt.frame(1.0);
            rt.frame(1.0);
            let what = format!("{n} falhas em {size:?}");
            // Um bloco por motivo, nunca um por repositório.
            for g in 0..3 {
                assert!(
                    rt.find(&format!("np-fail-{g}")).is_some(),
                    "{what}: bloco {g}"
                );
            }
            assert!(rt.find("np-fail-3").is_none(), "{what}: três motivos");
            let k = n.div_ceil(3);
            assert_eq!(
                text_of(&rt, "np-fail-0"),
                format!("Não criados ({k})"),
                "{what}"
            );
            let names = el(&rt, "np-fail-0-names");
            assert!(names.truncate, "{what}: os nomes numa linha");
            let dialog = el(&rt, "np-dialog").rect;
            let foot = el(&rt, "np-foot").rect;
            let fails = el(&rt, "np-fails").rect;
            let pick = el(&rt, "np-pick").rect;
            assert!(inside(dialog, size), "{what}: o diálogo {dialog:?}");
            assert!(inside(foot, size), "{what}: o pé {foot:?}");
            assert!(
                foot[1] + foot[3] <= dialog[1] + dialog[3] + 0.5,
                "{what}: o pé no diálogo"
            );
            assert!(
                fails[1] + fails[3] <= pick[1] + 0.5,
                "{what}: as falhas sobre a lista"
            );
            assert!(
                pick[1] + pick[3] <= foot[1] + 0.5,
                "{what}: a lista sobre o pé"
            );
            assert!(
                el(&rt, "np-list").rect[3] >= crate::theme::size::ROW * 2.0 - 0.5,
                "{what}: a lista guarda a altura mínima"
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
    // Dentro de «Novo projeto» nada foi criado: a frase diz só o que houve.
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

/// Nenhum texto do diálogo mostra uma crase: os comandos vão no bloco de copiar.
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
        "o foco no filtro"
    );
    press(&mut rt, Key::Text(" ".into()), Mods::default());
    assert!(row_is_on(&rt, 1), "o Espaço marca sem clicar no filtro");
    // Volta e vem: com a lista já lida, o foco vai direto ao filtro.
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
            unread: vec![(rows[4].repo.clone(), HostError::Offline)],
        },
    );
    assert!(
        rt.state.new_project.is_some(),
        "fica para dizer o que não foi lido"
    );
    assert_eq!(text_of(&rt, "np-unread"), "Ligado, ainda não lido");
    assert_eq!(
        text_of(&rt, "np-unread-why"),
        "Não foi possível ler este repositório: o GitHub não respondeu. Confira a internet e tente de novo."
    );
    assert_eq!(text_of(&rt, "np-row-4-meta"), "já ligado");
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

/// Dois marcados: um vira projeto, o outro não.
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
    // 3: «cooperativa-sul/api», com o nome do projeto api.
    assert!(!row_is_on(&rt, 3), "ligado a nada: sem visto");
    assert!(row_is_on(&rt, 0), "o já ligado fica marcado");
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
        .filter(|(_, j)| matches!(j, Job::Import(_)))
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
        "a velha não vale"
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

/// «Ligar repositórios» de um projeto à mão, com a lista lida (`rows[1]` já ligado a ele).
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
    assert_eq!(text_of(&rt, "np-row-1-meta"), "já ligado");
    click(&mut rt, "np-row-1");
    assert!(!row_is_on(&rt, 1));
    assert_eq!(text_of(&rt, "np-row-1-meta"), "desligar deste projeto");
    assert_eq!(text_of(&rt, "np-create"), "Desligar 1 repositório");
    click(&mut rt, "np-row-4");
    assert_eq!(text_of(&rt, "np-create"), "Ligar 1 e desligar 1");
    press(&mut rt, Key::Enter, CTRL);
    let (_, job) = asked(&inbox).pop().unwrap();
    assert_eq!(
        job,
        Job::Link {
            project: id,
            repos: vec![rows[4].repo.clone()],
            unlink: vec![rows[1].repo.clone()],
        }
    );
    // Nada sugere que o GitHub muda.
    for e in rt.elements() {
        let t = e.text.unwrap_or_default().to_lowercase();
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
    });
    tell(&mut rt, Event::Repos(seq, Ok(rows)));
    assert_eq!(text_of(&rt, "np-row-0-meta"), "já ligado a notas");
}

#[test]
fn the_live_name_check_is_the_rule_of_the_core() {
    let (mut rt, _inbox) = idle();
    open(&mut rt);
    typ(&mut rt, "NOTAS");
    assert_eq!(dialog(&rt).name_error, Some(NameError::Taken));
    rt.update(|s, _| s.new_project.as_mut().unwrap().name = rune::TextEdit::new("nótas"));
    rt.update(|s, _| super::name_edited(s));
    assert_eq!(dialog(&rt).name_error, None, "acento conta, como no core");
}
