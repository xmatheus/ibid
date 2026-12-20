use super::*;
use crate::host::{HostItemKind, HostState};
use crate::usecases::{
    NameError, create_person, create_project, link_repo, mention_source, sidebar, sidebar_rows,
    undo_message,
};

const CONCLUDES: &str = r#"{"claims":[{"label":"c1","kind":"fact","text":"Contrato revisado","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],
 "relations":[{"kind":"concludes","from":"c1","to":"k1"}],"question":null}"#;

fn cached(at: &str, state: HostState) -> HostItem {
    HostItem {
        at: at.parse().unwrap(),
        kind: HostItemKind::Issue,
        title: "Migração não é só cópia".into(),
        state,
        url: String::new(),
        updated_at: DateTime::parse_from_rfc3339("2026-12-18T13:00:00Z")
            .unwrap()
            .to_utc(),
        closed_at: None,
    }
}

#[test]
fn sidebar_counts_current_tasks_and_questions_sorted_by_folded_name() {
    let (store, clock) = setup();
    clock.advance(60);
    let blog = block_on(create_project(&store, &clock, "blog")).unwrap();
    let agua = block_on(create_project(&store, &clock, "água viva")).unwrap();
    block_on(link_repo(
        &store,
        &clock,
        agua,
        &"acme/site".parse().unwrap(),
    ))
    .unwrap();
    let replies = [
        one_claim("task", "Revisar contrato", Some("notas")),
        CONCLUDES.to_owned(),
        one_claim("task", "Enviar a proposta", Some("notas")),
        one_claim("question", "Qual banco?", Some("notas")),
        one_claim("task", "Cancelar a reserva", Some("notas")),
        one_claim("task", "Ligar para o João", None),
    ];
    let model = replying(&replies.each_ref().map(|r| Ok(r.as_str())));
    let texts = [
        "#notas revisar contrato",
        "#notas contrato revisado",
        "#notas enviar a proposta",
        "#notas qual banco?",
        "#notas cancelar a reserva",
        "ligar para o João",
    ];
    let ids: Vec<_> = texts.iter().map(|t| send(&store, &clock, t)).collect();
    for _ in 0..replies.len() {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    clock.advance(60);
    block_on(undo_message(&store, &clock, ids[4])).unwrap();

    let (inbox, rows) = block_on(sidebar(&store)).unwrap();
    assert_eq!(inbox, 1);
    let got: Vec<_> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.open, r.from_host))
        .collect();
    assert_eq!(
        got,
        [
            ("água viva", 0, true),
            ("blog", 0, false),
            ("notas", 2, false)
        ]
    );
    assert_eq!((rows[0].id, rows[1].id), (agua, blog));
    // The lines of the projects a note touched are the whole sidebar's, read alone.
    let inbox_id = block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
        .unwrap()
        .unwrap()
        .id;
    let notas = rows[2].id;
    let (some_inbox, some) = block_on(sidebar_rows(&store, &[notas, inbox_id, notas])).unwrap();
    assert_eq!(some_inbox, Some(1), "the inbox is touched");
    assert_eq!(some, [rows[2].clone()]);
    let (no_inbox, some) = block_on(sidebar_rows(&store, &[agua])).unwrap();
    assert_eq!((no_inbox, some), (None, vec![rows[0].clone()]));
    let unknown = EntityId::new(clock.now());
    assert_eq!(
        block_on(sidebar_rows(&store, &[unknown])).unwrap(),
        (None, vec![])
    );
}

#[test]
fn mention_source_reads_only_the_tagged_projects_repos() {
    let (store, clock) = setup();
    clock.advance(60);
    let blog = block_on(create_project(&store, &clock, "blog")).unwrap();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    block_on(link_repo(
        &store,
        &clock,
        notas,
        &"acme/site".parse().unwrap(),
    ))
    .unwrap();
    block_on(link_repo(
        &store,
        &clock,
        blog,
        &"acme/blog".parse().unwrap(),
    ))
    .unwrap();
    block_on(store.put_host_items(&[
        cached("acme/site#1", HostState::Open),
        cached("acme/site#2", HostState::Closed),
        cached("acme/blog#7", HostState::Open),
    ]))
    .unwrap();
    block_on(create_person(&store, &clock, "João")).unwrap();
    let refs = |s: &crate::mentions::MentionSource| -> Vec<String> {
        let mut v: Vec<_> = s.items.iter().map(|i| i.at.to_string()).collect();
        v.sort();
        v
    };
    let before = store.repo_reads();
    let tagged = block_on(mention_source(&store, &["notas".into()])).unwrap();
    assert_eq!(refs(&tagged), ["acme/site#1"]);
    assert_eq!(
        store.repo_reads() - before,
        2,
        "one read of the repositories per project (blog and notas)"
    );
    let all = block_on(mention_source(&store, &[])).unwrap();
    assert_eq!(refs(&all), ["acme/blog#7", "acme/site#1"]);
    assert_eq!(all.people, ["João"]);
    let names: Vec<_> = all.projects.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(names, ["blog", "notas"]);
    assert!(all.projects.iter().all(|p| p.2));
}

#[test]
fn create_person_rejects_empty_and_existing_names() {
    let (store, clock) = setup();
    clock.advance(60);
    let id = block_on(create_person(&store, &clock, "  João  ")).unwrap();
    let saved = block_on(store.entity(id)).unwrap().unwrap();
    assert_eq!(
        (saved.kind, saved.name.as_str()),
        (EntityKind::Person, "João")
    );
    for taken in ["João", "joão"] {
        assert_eq!(
            block_on(create_person(&store, &clock, taken)),
            Err(NameError::Taken)
        );
    }
    assert_eq!(
        block_on(create_person(&store, &clock, " \t")),
        Err(NameError::Empty)
    );
}

#[test]
fn a_project_that_folds_to_inbox_is_a_normal_row_and_the_real_inbox_keeps_its_count() {
    let (store, clock) = setup();
    // Old database: the project "ÍNBOX" saved directly, bypassing the use case.
    clock.advance(60);
    block_on(store.add_entity(&Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: "ÍNBOX".into(),
    }))
    .unwrap();
    let reply = one_claim("task", "Ligar para o João", None);
    let model = replying(&[Ok(&reply)]);
    send(&store, &clock, "ligar para o João");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let (inbox, rows) = block_on(sidebar(&store)).unwrap();
    assert_eq!(inbox, 1);
    let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["ÍNBOX", "notas"]);
    let src = block_on(mention_source(&store, &[])).unwrap();
    assert!(src.projects.iter().any(|p| p.0 == "ÍNBOX"));
}

#[test]
fn reserved_names_fold_accents_and_case() {
    let (store, clock) = setup();
    for name in ["ÍNBOX", "Inbox", " ínbox "] {
        assert_eq!(
            block_on(create_project(&store, &clock, name)),
            Err(NameError::Reserved),
            "{name}"
        );
    }
}

#[test]
fn mention_source_without_a_resolved_tag_falls_back_to_every_linked_repo() {
    let (store, clock) = setup();
    clock.advance(60);
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let blog = block_on(create_project(&store, &clock, "blog")).unwrap();
    let sem_repo = block_on(create_project(&store, &clock, "sem repo")).unwrap();
    let _ = sem_repo;
    block_on(link_repo(
        &store,
        &clock,
        notas,
        &"acme/site".parse().unwrap(),
    ))
    .unwrap();
    block_on(link_repo(
        &store,
        &clock,
        blog,
        &"acme/blog".parse().unwrap(),
    ))
    .unwrap();
    block_on(store.put_host_items(&[
        cached("acme/site#1", HostState::Open),
        cached("acme/blog#7", HostState::Open),
    ]))
    .unwrap();
    let count = |tagged: &[&str]| {
        let tagged: Vec<String> = tagged.iter().map(|s| (*s).to_owned()).collect();
        block_on(mention_source(&store, &tagged))
            .unwrap()
            .items
            .len()
    };
    assert_eq!(count(&["not"]), 2); // half-typed mark: no scope
    assert_eq!(count(&["nada", "outra"]), 2);
    assert_eq!(count(&["sem repo"]), 0); // resolved, but without a repository
    assert_eq!(count(&["nada", "notas"]), 1);
    // A repository linked to two marked projects is read once.
    block_on(link_repo(
        &store,
        &clock,
        blog,
        &"acme/site".parse().unwrap(),
    ))
    .unwrap();
    assert_eq!(count(&["notas", "blog"]), 2);
}

#[test]
fn mention_source_orders_people_by_folded_name_and_items_newest_first() {
    let (store, clock) = setup();
    clock.advance(60);
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    block_on(link_repo(
        &store,
        &clock,
        notas,
        &"acme/site".parse().unwrap(),
    ))
    .unwrap();
    for p in ["Zé", "Ágata", "beto"] {
        clock.advance(1);
        block_on(create_person(&store, &clock, p)).unwrap();
    }
    let mut old = cached("acme/site#1", HostState::Open);
    old.updated_at -= chrono::Duration::days(2);
    let new = cached("acme/site#2", HostState::Open);
    block_on(store.put_host_items(&[old, new])).unwrap();
    let src = block_on(mention_source(&store, &[])).unwrap();
    assert_eq!(src.people, ["Ágata", "beto", "Zé"]);
    let refs: Vec<_> = src.items.iter().map(|i| i.at.to_string()).collect();
    assert_eq!(refs, ["acme/site#2", "acme/site#1"]);
}

#[test]
fn mention_source_orders_items_by_recency_across_repositories() {
    let (store, clock) = setup();
    clock.advance(60);
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let blog = block_on(create_project(&store, &clock, "blog")).unwrap();
    // The repository linked first keeps the oldest item.
    block_on(link_repo(
        &store,
        &clock,
        notas,
        &"acme/site".parse().unwrap(),
    ))
    .unwrap();
    block_on(link_repo(
        &store,
        &clock,
        blog,
        &"acme/blog".parse().unwrap(),
    ))
    .unwrap();
    let mut old = cached("acme/site#1", HostState::Open);
    old.updated_at -= chrono::Duration::days(2);
    block_on(store.put_host_items(&[old, cached("acme/blog#7", HostState::Open)])).unwrap();
    let src = block_on(mention_source(&store, &[])).unwrap();
    let refs: Vec<_> = src.items.iter().map(|i| i.at.to_string()).collect();
    assert_eq!(refs, ["acme/blog#7", "acme/site#1"]);
}

#[test]
fn mention_source_says_which_projects_each_repository_belongs_to() {
    let (store, clock) = setup();
    clock.advance(60);
    let link = |project: &str, repo: &str| {
        let id = match block_on(store.entity_by_name(EntityKind::Project, project)).unwrap() {
            Some(e) => e.id,
            None => block_on(create_project(&store, &clock, project)).unwrap(),
        };
        clock.advance(1);
        block_on(link_repo(&store, &clock, id, &repo.parse().unwrap())).unwrap();
    };
    link("notas", "acme/notas");
    link("site da cooperativa", "acme/site");
    link("migração", "acme/site");
    let src = block_on(mention_source(&store, &[])).unwrap();
    let mut linked: Vec<(String, String)> = src
        .linked
        .iter()
        .map(|(r, p)| (r.to_string(), p.clone()))
        .collect();
    linked.sort();
    assert_eq!(
        linked,
        [
            ("acme/notas".into(), "notas".into()),
            ("acme/site".into(), "migração".into()),
            ("acme/site".into(), "site da cooperativa".into()),
        ]
    );
}
