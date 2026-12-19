use super::*;
use crate::host::{HostItemKind, HostState};
use crate::usecases::{
    NameError, create_person, create_project, link_repo, mention_source, sidebar, undo_message,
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
    let tagged = block_on(mention_source(&store, &["notas".into()])).unwrap();
    assert_eq!(refs(&tagged), ["acme/site#1"]);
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
