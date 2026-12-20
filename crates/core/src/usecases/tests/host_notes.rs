//! Notes that cite issues and PRs from the linked repositories.

use super::*;
use crate::host::{HOST_ITEM_CAP, HostItemKind, HostState, MENTION_READ_CAP};
use crate::usecases::structure::{ItemTag, item_tags};

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

fn cached(at: &str, kind: HostItemKind, state: HostState) -> HostItem {
    HostItem {
        at: at.parse().unwrap(),
        kind,
        title: "Migração do banco não é só cópia".into(),
        state,
        url: String::new(),
        updated_at: DateTime::parse_from_rfc3339("2026-12-18T13:00:00Z")
            .unwrap()
            .to_utc(),
        closed_at: None,
    }
}

fn link(store: &MemStore, clock: &FixedClock, project: EntityId, r: &str) {
    block_on(link_repo(store, clock, project, &repo(r))).unwrap();
}

fn project(store: &MemStore, name: &str) -> EntityId {
    block_on(store.entity_by_name(EntityKind::Project, name))
        .unwrap()
        .unwrap()
        .id
}

/// Reply with one item that cites the given entities, as JSON (`{"kind":…,"name":…}`).
fn citing(kind: &str, text: &str, entities: &[(&str, &str)]) -> String {
    let entities: Vec<String> = entities
        .iter()
        .map(|(k, n)| format!(r#"{{"kind":"{k}","name":"{n}"}}"#))
        .collect();
    format!(
        r#"{{"claims":[{{"label":"c1","kind":"{kind}","text":"{text}","entities":[{}],"due":null,"needs_answer":false}}],"relations":[],"question":null}}"#,
        entities.join(",")
    )
}

fn stored_claims(outcome: StructureOutcome) -> Vec<ClaimId> {
    match outcome {
        StructureOutcome::Stored { claims, .. } => claims,
        other => panic!("expected recorded: {other:?}"),
    }
}

#[test]
fn item_tags_read_full_and_bare_numbers() {
    let got = item_tags(
        "fechamos a acme/site#12 e a #7; (Acme/API-de-notas#3). x#4 a/#5 -#14 #0 #08 #9a café/site#6 #13.",
    );
    assert_eq!(
        got,
        vec![
            ItemTag::Full("acme/site#12".parse().unwrap()),
            ItemTag::Bare(7),
            ItemTag::Full("acme/api-de-notas#3".parse().unwrap()),
            ItemTag::Bare(13),
        ]
    );
    // A web address is not markup (out of scope).
    assert!(item_tags("https://github.com/acme/site/issues/12").is_empty());
}

#[test]
fn a_note_citing_an_issue_stores_the_entity_once() {
    let (store, clock) = setup();
    link(&store, &clock, project(&store, "notas"), "acme/site");
    block_on(store.put_host_items(&[cached("acme/site#12", HostItemKind::Issue, HostState::Open)]))
        .unwrap();
    let first = citing(
        "fact",
        "A migração depende da issue",
        &[("project", "notas"), ("issue", "acme/site#12")],
    );
    let second = citing(
        "task",
        "Revisar a ação da issue",
        &[("project", "notas"), ("issue", "ACME/Site#12")],
    );
    let model = replying(&[Ok(&first), Ok(&second)]);
    send(&store, &clock, "#notas a migração depende da acme/site#12");
    send(&store, &clock, "#notas revisar a ação da acme/site#12");
    let a = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    let b = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    assert!(
        model.calls()[0].contains(
            "\nIssues e PRs:\nacme/site#12 [issue, aberta] Migração do banco não é só cópia\n"
        ),
        "{}",
        model.calls()[0]
    );

    let issues = block_on(store.entities(EntityKind::Issue)).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].name, "acme/site#12");
    for id in [a[0], b[0]] {
        let claim = block_on(store.claim(id)).unwrap().unwrap();
        assert!(claim.entities.contains(&issues[0].id), "{claim:?}");
    }
}

#[test]
fn bare_number_resolves_with_a_single_linked_repo() {
    let (store, clock) = setup();
    link(&store, &clock, project(&store, "notas"), "acme/site");
    // Closed: it only shows up in the list because the note cites it.
    block_on(store.put_host_items(&[cached(
        "acme/site#12",
        HostItemKind::Issue,
        HostState::Closed,
    )]))
    .unwrap();
    let reply = citing(
        "fact",
        "A migração terminou",
        &[("project", "notas"), ("issue", "acme/site#12")],
    );
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "#notas fechamos a #12, a migração terminou");
    let ids = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    assert!(
        model.calls()[0].contains("\nacme/site#12 [issue, fechada] "),
        "{}",
        model.calls()[0]
    );
    let claim = block_on(store.claim(ids[0])).unwrap().unwrap();
    let issue = block_on(store.entity_by_name(EntityKind::Issue, "acme/site#12"))
        .unwrap()
        .unwrap();
    assert!(claim.entities.contains(&issue.id));
}

#[test]
fn bare_number_is_not_a_tag_with_two_repos() {
    let (store, clock) = setup();
    let notas = project(&store, "notas");
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, notas, "acme/api-de-notas");
    block_on(store.put_host_items(&[
        cached("acme/site#12", HostItemKind::Issue, HostState::Closed),
        cached(
            "acme/api-de-notas#12",
            HostItemKind::Issue,
            HostState::Closed,
        ),
        cached(
            "acme/api-de-notas#3",
            HostItemKind::PullRequest,
            HostState::Open,
        ),
    ]))
    .unwrap();
    // The model tries to cite the closed one it was not given: it is dropped, the note does not
    // fail.
    let reply = citing(
        "fact",
        "A migração terminou",
        &[("project", "notas"), ("issue", "acme/site#12")],
    );
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "#notas fechamos a #12, a migração terminou");
    let ids = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    let prompt = &model.calls()[0];
    assert!(
        prompt.contains("\nIssues e PRs:\nacme/api-de-notas#3 [pull_request, aberto] "),
        "{prompt}"
    );
    assert!(!prompt.contains("#12 ["), "{prompt}");
    let claim = block_on(store.claim(ids[0])).unwrap().unwrap();
    assert_eq!(claim.entities, [notas]);
    assert!(
        block_on(store.entities(EntityKind::Issue))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn an_item_citing_only_an_issue_goes_to_its_project() {
    let (store, clock) = setup();
    let site = block_on(create_project(&store, &clock, "site")).unwrap();
    link(&store, &clock, site, "acme/site");
    // acme/api-de-notas belongs to two projects: there is no single one to pick.
    link(&store, &clock, site, "acme/api-de-notas");
    link(
        &store,
        &clock,
        project(&store, "notas"),
        "acme/api-de-notas",
    );
    block_on(store.put_host_items(&[
        cached("acme/site#12", HostItemKind::Issue, HostState::Open),
        cached(
            "acme/api-de-notas#3",
            HostItemKind::PullRequest,
            HostState::Open,
        ),
    ]))
    .unwrap();
    let only_site = citing("task", "Destravar a migração", &[("issue", "acme/site#12")]);
    let only_api = citing(
        "task",
        "Revisar a ação de deploy",
        &[("pull_request", "acme/api-de-notas#3")],
    );
    let model = replying(&[Ok(&only_site), Ok(&only_api)]);
    send(
        &store,
        &clock,
        "a acme/site#12 está travada, não é só a migração",
    );
    send(&store, &clock, "revisar a acme/api-de-notas#3");

    let ids = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    let claim = block_on(store.claim(ids[0])).unwrap().unwrap();
    assert!(claim.entities.contains(&site), "{claim:?}");
    assert!(
        block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
            .unwrap()
            .is_none()
    );

    let ids = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    let claim = block_on(store.claim(ids[0])).unwrap().unwrap();
    let inbox = project(&store, INBOX_NAME);
    assert!(claim.entities.contains(&inbox), "{claim:?}");
    assert!(!claim.entities.contains(&site));
}

#[test]
fn claims_citing_the_same_issue_are_candidates() {
    let (store, clock) = setup();
    link(&store, &clock, project(&store, "notas"), "acme/site");
    block_on(store.put_host_items(&[cached("acme/site#12", HostItemKind::Issue, HostState::Open)]))
        .unwrap();
    let task = citing(
        "task",
        "Trocar o driver de conexão",
        &[("project", "notas"), ("issue", "acme/site#12")],
    );
    let done = r#"{"claims":[{"label":"c1","kind":"fact","text":"Driver trocado","entities":[{"kind":"issue","name":"acme/site#12"}],"due":null,"needs_answer":false}],"relations":[{"kind":"concludes","from":"c1","to":"k1"}],"question":null}"#;
    let model = replying(&[Ok(&task), Ok(done)]);
    send(
        &store,
        &clock,
        "#notas trocar o driver de conexão, ver acme/site#12",
    );
    // No project marked and no word in common with the task: only the issue links it.
    send(&store, &clock, "fechamos a acme/site#12");
    let first = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    assert!(
        model.calls()[1].contains("\nk1 [task] (notas, acme/site#12) Trocar o driver de conexão"),
        "{}",
        model.calls()[1]
    );
    let task = block_on(store.claim(first[0])).unwrap().unwrap();
    let st = block_on(standings(&store, std::slice::from_ref(&task))).unwrap();
    assert!(matches!(st[&task.id], Standing::ConcludedBy(_)), "{st:?}");
}

#[test]
fn without_linked_repos_the_prompt_is_unchanged() {
    // Generated at 8c72863, before this change. The only allowed differences are four sentences of
    // the contract, which is in every prompt: "Issues e PRs não são entidades: não os emita.", the
    // final line "Em `entities`, kind é project, person ou topic.", the end of it, "`needs_answer`
    // é true no item que depende da resposta.", and "Responda com pelo menos um item."; the
    // expected value is the file with the four swapped.
    const BEFORE: &str = include_str!("../../../tests/fixtures/prompts/without_repos.txt");
    let expected = BEFORE
        .replace(
            "Issues e PRs não são entidades: não os emita.",
            "Em `entities`, `kind` também pode ser `issue` ou `pull_request`, com `name` exatamente como na lista \"Issues e PRs\" (`dono/repo#número`); só da lista.",
        )
        .replace(
            "Em `entities`, kind é project, person ou topic.",
            "Em `entities`, kind é project, person ou topic; issue ou pull_request só para itens da lista \"Issues e PRs\".",
        )
        .replace(
            "`needs_answer` é true no item que depende da resposta.",
            "`needs_answer` é true no item que depende da resposta; sem pergunta, `needs_answer` é sempre false.",
        )
        .replace(
            "Responda com pelo menos um item.",
            "Se houver itens pendentes, responda com pelo menos um.",
        );
    assert_ne!(expected, BEFORE);

    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let second = one_claim("task", "Concluir a migração", Some("notas"));
    let model = replying(&[Ok(&first), Ok(&second)]);
    send(&store, &clock, "Banco do #notas: Postgres, @João decide.");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    send(
        &store,
        &clock,
        "#notas fechamos a #12, a migração não é só cópia",
    );
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(model.calls()[1], expected);
}

/// Project `site` linked to acme/site; acme/api-de-notas linked to `site` and `notas`; `casa`
/// linked to acme/casa. One open item in each repository.
fn three_projects(store: &MemStore, clock: &FixedClock) -> (EntityId, EntityId) {
    let site = block_on(create_project(store, clock, "site")).unwrap();
    let casa = block_on(create_project(store, clock, "casa")).unwrap();
    link(store, clock, site, "acme/site");
    link(store, clock, site, "acme/api-de-notas");
    link(store, clock, project(store, "notas"), "acme/api-de-notas");
    link(store, clock, casa, "acme/casa");
    block_on(store.put_host_items(&[
        cached("acme/site#12", HostItemKind::Issue, HostState::Open),
        cached(
            "acme/api-de-notas#3",
            HostItemKind::PullRequest,
            HostState::Open,
        ),
        cached("acme/casa#5", HostItemKind::Issue, HostState::Open),
    ]))
    .unwrap();
    (site, casa)
}

#[test]
fn explicit_inbox_gives_way_to_the_issue_project() {
    let (store, clock) = setup();
    let (site, _) = three_projects(&store, &clock);
    let reply = citing(
        "task",
        "Destravar a migração",
        &[("project", "inbox"), ("issue", "acme/site#12")],
    );
    let model = replying(&[Ok(&reply)]);
    send(
        &store,
        &clock,
        "a acme/site#12 está travada, não é só a migração",
    );
    let ids = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    let claim = block_on(store.claim(ids[0])).unwrap().unwrap();
    assert!(claim.entities.contains(&site), "{claim:?}");
    assert!(
        block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
            .unwrap()
            .is_none()
    );
}

#[test]
fn issues_of_two_projects_stay_in_the_inbox() {
    let (store, clock) = setup();
    let (site, casa) = three_projects(&store, &clock);
    let two_projects = citing(
        "task",
        "Revisar a ação de deploy",
        &[
            ("project", "inbox"),
            ("issue", "acme/site#12"),
            ("issue", "acme/casa#5"),
        ],
    );
    let shared_repo = citing(
        "task",
        "Revisar a migração",
        &[
            ("project", "inbox"),
            ("pull_request", "acme/api-de-notas#3"),
        ],
    );
    let model = replying(&[Ok(&two_projects), Ok(&shared_repo)]);
    send(&store, &clock, "revisar acme/site#12 e acme/casa#5");
    send(&store, &clock, "revisar a acme/api-de-notas#3");
    for _ in 0..2 {
        let ids = stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
        let claim = block_on(store.claim(ids[0])).unwrap().unwrap();
        let inbox = project(&store, INBOX_NAME);
        assert!(claim.entities.contains(&inbox), "{claim:?}");
        assert!(!claim.entities.contains(&site) && !claim.entities.contains(&casa));
        assert!(!claim.entities.contains(&project(&store, "notas")));
    }
}

#[test]
fn a_late_message_does_not_see_newer_claims_citing_the_issue() {
    let (store, clock) = setup();
    link(&store, &clock, project(&store, "notas"), "acme/site");
    block_on(store.put_host_items(&[cached("acme/site#12", HostItemKind::Issue, HostState::Open)]))
        .unwrap();
    let newer = citing(
        "task",
        "Trocar o driver de conexão",
        &[("project", "notas"), ("issue", "acme/site#12")],
    );
    let late = citing("fact", "Ação adiada", &[("issue", "acme/site#12")]);
    let model = replying(&[Err(StructurerError::Timeout), Ok(&newer), Ok(&late)]);
    let a = send(&store, &clock, "adiamos a acme/site#12");
    send(&store, &clock, "#notas trocar o driver, ver acme/site#12");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    clock.advance(1);
    block_on(retry(&store, &clock, a)).unwrap();
    stored_claims(block_on(structure_next(&store, &model, &clock)).unwrap());
    let prompt = &model.calls()[2];
    assert!(
        prompt.contains("\nacme/site#12 [issue, aberta] "),
        "{prompt}"
    );
    assert!(prompt.contains("\n\nCandidatas:\n\nMensagem:"), "{prompt}");
}

#[test]
fn stale_notes_come_from_the_cache_and_follow_reopen_undo_and_purge() {
    use crate::project_view::stale_notes;
    let (store, clock) = setup();
    link(&store, &clock, project(&store, "notas"), "acme/site");
    let open = cached("acme/site#12", HostItemKind::Issue, HostState::Open);
    block_on(store.put_host_items(std::slice::from_ref(&open))).unwrap();
    let reply = |text: &str| {
        citing(
            "task",
            text,
            &[("project", "notas"), ("issue", "acme/site#12")],
        )
    };
    let (a, b, c) = (
        reply("Revisar a ação da issue"),
        reply("Conferir a migração"),
        reply("Já sabia que fechou"),
    );
    let model = replying(&[Ok(&a), Ok(&b), Ok(&c)]);
    let first = send(&store, &clock, "#notas revisar a ação da acme/site#12");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let second = send(&store, &clock, "#notas conferir a migração da acme/site#12");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(block_on(stale_notes(&store)), Ok(vec![]), "open: nothing");

    clock.advance(3600);
    let closed = HostItem {
        state: HostState::Closed,
        closed_at: Some(clock.now()),
        ..open.clone()
    };
    block_on(store.put_host_items(std::slice::from_ref(&closed))).unwrap();
    clock.advance(60);
    // Written after closing: it already knew, so it did not go stale.
    send(&store, &clock, "#notas a acme/site#12 fechou");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(
        block_on(stale_notes(&store)),
        Ok(vec![(closed.clone(), vec![first, second])])
    );

    block_on(undo_message(&store, &clock, second)).unwrap();
    assert_eq!(
        block_on(stale_notes(&store)),
        Ok(vec![(closed.clone(), vec![first])]),
        "desfeita: sai"
    );
    block_on(purge(&store, &clock, first)).unwrap();
    assert_eq!(block_on(stale_notes(&store)), Ok(vec![]), "apagada: sai");

    block_on(redo_message(&store, &clock, second)).unwrap();
    assert_eq!(
        block_on(stale_notes(&store)),
        Ok(vec![(closed.clone(), vec![second])])
    );
    // Completed by hand: no longer in force, the warning goes away; reopened, it comes back.
    let task = block_on(store.claims_of_message(second)).unwrap().remove(0);
    block_on(crate::usecases::conclude_item(&store, &clock, task.id)).unwrap();
    assert_eq!(block_on(stale_notes(&store)), Ok(vec![]), "completed: gone");
    clock.advance(60);
    block_on(crate::usecases::reopen_item(&store, &clock, task.id)).unwrap();
    assert_eq!(
        block_on(stale_notes(&store)),
        Ok(vec![(closed, vec![second])])
    );
    block_on(store.put_host_items(&[open])).unwrap();
    assert_eq!(block_on(stale_notes(&store)), Ok(vec![]), "reaberta: sai");
}

/// 300 open items with varied titles; a few share words with the note.
fn three_hundred_items() -> Vec<HostItem> {
    const TITLES: [&str; 12] = [
        "Migração do banco de dados para Postgres",
        "Ação de exportação falha com acentos",
        "Tela de login não abre no Safari",
        "Atualizar dependências do servidor",
        "Relatório mensal sai em branco",
        "Cópia de segurança noturna demora demais",
        "Ícone da água viva some no tema escuro",
        "Erro 500 ao salvar formulário de contato",
        "Revisar textos da página inicial",
        "Paginação da busca pula resultados",
        "Notificações por e-mail chegam duplicadas",
        "Documentar a configuração do ambiente local",
    ];
    (1..=300u64)
        .map(|n| {
            let mut i = cached(
                &format!("acme/site#{n}"),
                HostItemKind::Issue,
                HostState::Open,
            );
            i.title = format!("{} ({n})", TITLES[n as usize % TITLES.len()]);
            i.updated_at += chrono::Duration::minutes(n as i64);
            i
        })
        .collect()
}

#[test]
fn prompt_size_with_three_hundred_cached_items() {
    let (store, clock) = setup();
    let notas = project(&store, "notas");
    link(&store, &clock, notas, "acme/site");
    block_on(store.put_host_items(&three_hundred_items())).unwrap();
    let model = replying(&[Ok(&one_claim("task", "Migrar o banco", Some("notas")))]);
    send(
        &store,
        &clock,
        "#notas a migração do banco não é só cópia; revisar a ação de exportação",
    );
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let prompt = &model.calls()[0];
    let listed: Vec<&str> = prompt
        .lines()
        .filter(|l| l.starts_with("acme/site#"))
        .collect();
    // Measured for the report: 5909 bytes and 40 lines before the pick by text match.
    eprintln!(
        "prompt bytes: {}, issue lines: {}",
        prompt.len(),
        listed.len()
    );
    assert_eq!(listed.len(), HOST_ITEM_CAP);
    assert!(
        listed
            .iter()
            .all(|l| l.contains("Migração do banco") || l.contains("exportação")),
        "{listed:#?}"
    );
}

#[test]
fn mentions_to_read_are_the_cited_items_missing_from_the_cache_or_of_an_unlinked_repo() {
    let (store, clock) = setup();
    link(&store, &clock, project(&store, "notas"), "acme/site");
    // A cached item of a linked repository is kept fresh by the reads; one of an unlinked
    // repository is not, so a note citing it reads it again.
    block_on(store.put_host_items(&[
        cached("acme/site#12", HostItemKind::Issue, HostState::Open),
        cached("acme/api-de-notas#4", HostItemKind::Issue, HostState::Open),
    ]))
    .unwrap();
    let got = block_on(mentions_to_read(
        &store,
        "#notas a #12 já foi, falta a #7, a acme/api-de-notas#3 e a acme/api-de-notas#4; de novo a #7",
    ))
    .unwrap();
    assert_eq!(
        got,
        [
            "acme/site#7".parse::<ItemRef>().unwrap(),
            "acme/api-de-notas#3".parse().unwrap(),
            "acme/api-de-notas#4".parse().unwrap()
        ]
    );
    // Without a tagged project, a bare number points nowhere.
    assert!(
        block_on(mentions_to_read(&store, "a #7 não é só cópia"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_note_citing_many_items_reads_at_most_the_cap() {
    let (store, _) = setup();
    let text: Vec<String> = (1..=MENTION_READ_CAP as u64 + 5)
        .map(|n| format!("acme/site#{n}"))
        .collect();
    let got = block_on(mentions_to_read(
        &store,
        &format!("migração: {}", text.join(" ")),
    ))
    .unwrap();
    let want: Vec<ItemRef> = text[..MENTION_READ_CAP]
        .iter()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(got, want);
}

#[test]
fn read_items_saves_what_github_returns_and_skips_what_fails() {
    let (store, _) = setup();
    let seven = cached("acme/site#7", HostItemKind::PullRequest, HostState::Merged);
    let host = crate::testing::FakeHost::new().with_items(vec![seven.clone()]);
    let refs: Vec<ItemRef> = vec!["acme/site#8".parse().unwrap(), seven.at.clone()];
    // The ones GitHub says do not exist come back, so the window does not ask again.
    assert_eq!(
        block_on(read_items(&store, &host, &refs)).unwrap(),
        &refs[..1]
    );
    assert_eq!(host.calls(), ["item acme/site#8", "item acme/site#7"]);
    assert_eq!(block_on(store.host_item(&seven.at)).unwrap(), Some(seven));
    assert_eq!(block_on(store.host_item(&refs[0])).unwrap(), None);
}
