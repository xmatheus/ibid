use super::*;
use crate::project_view::load_project;
use crate::usecases::{MergeError, NameError, create_project, merge, rename_project};

fn person(clock: &FixedClock, name: &str) -> Entity {
    clock.advance(1);
    Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Person,
        name: name.into(),
    }
}

#[test]
fn project_names_are_unique_ignoring_case_and_inbox_is_reserved() {
    let (store, clock) = setup();
    clock.advance(60);
    let id = block_on(create_project(&store, &clock, "  Migração  ")).unwrap();
    let saved = block_on(store.entity_by_name(EntityKind::Project, "migração"))
        .unwrap()
        .unwrap();
    assert_eq!((saved.id, saved.name.as_str()), (id, "Migração"));
    for taken in ["MIGRAÇÃO", "Notas", " notas "] {
        assert_eq!(
            block_on(create_project(&store, &clock, taken)),
            Err(NameError::Taken)
        );
    }
    assert_eq!(
        block_on(create_project(&store, &clock, " \t")),
        Err(NameError::Empty)
    );
    for reserved in [INBOX_NAME, " Inbox "] {
        assert_eq!(
            block_on(create_project(&store, &clock, reserved)),
            Err(NameError::Reserved)
        );
    }
    // The name of a merged project is taken too.
    clock.advance(60);
    let other_project = block_on(create_project(&store, &clock, "Ação")).unwrap();
    block_on(merge(&store, &clock, other_project, id)).unwrap();
    assert_eq!(
        block_on(create_project(&store, &clock, "ação")),
        Err(NameError::Taken)
    );
}

#[test]
fn merged_project_shows_claims_of_both() {
    let (store, clock) = setup();
    let first = one_claim("fact", "Banco: Postgres", Some("notas"));
    let second = one_claim("fact", "Plano da migração", Some("migração"));
    let model = replying(&[Ok(&first), Ok(&second)]);
    send(&store, &clock, "Banco do #notas: Postgres.");
    send(&store, &clock, "#migração. Plano da migração");
    // The model does not create projects: the user creates "migração" before organizing.
    clock.advance(60);
    let mig = block_on(create_project(&store, &clock, "migração")).unwrap();
    for _ in 0..2 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    clock.advance(60);
    block_on(merge(&store, &clock, mig, notas.id)).unwrap();
    let view = block_on(load_project(&store, notas.id)).unwrap();
    let texts: Vec<_> = view.facts.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["Banco: Postgres", "Plano da migração"]);
    assert_eq!(
        block_on(store.entities(EntityKind::Project)).unwrap().len(),
        1
    );
}

#[test]
fn merge_refuses_the_inbox_on_either_side() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    clock.advance(1);
    let inbox = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: INBOX_NAME.into(),
    };
    block_on(store.add_entity(&inbox)).unwrap();
    for (from, into) in [(inbox.id, notas.id), (notas.id, inbox.id)] {
        assert_eq!(
            block_on(merge(&store, &clock, from, into)),
            Err(MergeError::Inbox)
        );
    }
}

#[test]
fn merge_refuses_different_kinds_unknown_entities_and_self_merge() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let joao = person(&clock, "João");
    let maria = person(&clock, "Maria");
    block_on(store.add_entity(&joao)).unwrap();
    block_on(store.add_entity(&maria)).unwrap();
    assert_eq!(
        block_on(merge(&store, &clock, joao.id, notas.id)),
        Err(MergeError::KindMismatch)
    );
    assert_eq!(
        block_on(merge(&store, &clock, joao.id, joao.id)),
        Err(MergeError::Store(StoreError::Conflict))
    );
    let ghost = person(&clock, "Fantasma");
    assert_eq!(
        block_on(merge(&store, &clock, ghost.id, joao.id)),
        Err(MergeError::Store(StoreError::NotFound))
    );
    block_on(merge(&store, &clock, maria.id, joao.id)).unwrap();
    // Already merged: on both sides.
    for (a, b) in [(joao.id, maria.id), (maria.id, joao.id)] {
        assert_eq!(
            block_on(merge(&store, &clock, a, b)),
            Err(MergeError::AlreadyMerged)
        );
    }
}

#[test]
fn a_name_cannot_start_with_a_tag_sign() {
    use crate::usecases::valid_name;
    assert!(!valid_name("#sede") && !valid_name("@joão"));
    assert!(valid_name("sede #2") && valid_name("joão@casa") && valid_name("água viva"));
}

#[test]
fn a_name_cannot_have_quotes_or_line_breaks() {
    use crate::usecases::create_person;
    let (store, clock) = setup();
    for bad in [
        "água \"viva\"",
        "ação\nnova",
        "migração\r2",
        "\"notas",
        "#sede",
        "@joão",
        "  #sede",
    ] {
        clock.advance(1);
        assert_eq!(
            block_on(create_project(&store, &clock, bad)),
            Err(NameError::Invalid),
            "{bad:?}"
        );
        assert_eq!(
            block_on(create_person(&store, &clock, bad)),
            Err(NameError::Invalid),
            "{bad:?}"
        );
    }
    assert!(block_on(store.entities(EntityKind::Project)).unwrap().len() <= 1);
    clock.advance(1);
    assert!(
        block_on(create_person(
            &store,
            &clock,
            "Maria Fernanda de Albuquerque Santos"
        ))
        .is_ok()
    );
}

/// The rule the window checks while the person types is the same one `create_project` uses:
/// equal ignoring case (accents count), reserved, markup.
#[test]
fn the_project_name_rule_is_one_pure_function() {
    use crate::usecases::project_name_problem;
    let taken = ["Ação Social", "api"];
    assert_eq!(project_name_problem("", &taken), Some(NameError::Empty));
    assert_eq!(
        project_name_problem("  #sede", &taken),
        Some(NameError::Invalid)
    );
    assert_eq!(
        project_name_problem("Inbox", &taken),
        Some(NameError::Reserved)
    );
    assert_eq!(project_name_problem("API ", &taken), Some(NameError::Taken));
    assert_eq!(
        project_name_problem("ação social", &taken),
        Some(NameError::Taken)
    );
    // «acao social» is not the same name for the core: it can be created.
    assert_eq!(project_name_problem("acao social", &taken), None);
    let (store, clock) = setup();
    block_on(create_project(&store, &clock, "Ação Social")).unwrap();
    assert!(block_on(create_project(&store, &clock, "acao social")).is_ok());
    assert_eq!(
        block_on(create_project(&store, &clock, "AÇÃO SOCIAL")),
        Err(NameError::Taken)
    );
}

#[test]
fn a_project_colour_is_chosen_and_comes_with_its_sidebar_row() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let row = |store: &MemStore| {
        let (_, rows) = block_on(crate::usecases::sidebar(store)).unwrap();
        rows.into_iter().find(|r| r.id == notas).unwrap().color
    };
    assert_eq!(row(&store), crate::model::ProjectColor::Default);
    block_on(crate::usecases::set_project_color(
        &store,
        &clock,
        notas,
        crate::model::ProjectColor::Teal,
    ))
    .unwrap();
    assert_eq!(row(&store), crate::model::ProjectColor::Teal);
}

#[test]
fn notas_sem_projeto_has_no_colour() {
    let (store, clock) = setup();
    let inbox = block_on(crate::usecases::inbox_or_new(&store, &clock)).unwrap();
    assert_eq!(
        block_on(crate::usecases::set_project_color(
            &store,
            &clock,
            inbox,
            crate::model::ProjectColor::Plum,
        )),
        Err(crate::usecases::ColorError::Store(StoreError::NotFound))
    );
    assert!(block_on(store.project_colors()).unwrap().is_empty());
}

/// «Notas sem projeto» is what the window and the command line call the reserved project, in both
/// languages: creating a project with that name would put two rows with the same label in the
/// sidebar.
#[test]
fn the_shown_names_of_notas_sem_projeto_are_reserved() {
    use crate::usecases::project_name_problem;
    let (store, clock) = setup();
    for name in [
        "Notas sem projeto",
        " notas sem projeto ",
        "NOTAS SEM PROJETO",
        "Notes without a project",
        "notes WITHOUT a project",
    ] {
        assert_eq!(
            project_name_problem(name, &[]),
            Some(NameError::Reserved),
            "{name}"
        );
        assert_eq!(
            block_on(create_project(&store, &clock, name)),
            Err(NameError::Reserved),
            "{name}"
        );
    }
    assert_eq!(project_name_problem("Notas sem projeto 2", &[]), None);
}

/// Two windows (or the window and the command line) both find no «Notas sem projeto» and both add
/// it: the second gets the one the first created, not a store error.
#[test]
fn inbox_or_new_returns_the_inbox_another_writer_just_created() {
    let (store, clock) = setup();
    let first = block_on(crate::usecases::inbox_or_new(&store, &clock)).unwrap();
    let racing = SpyStore::over(store);
    racing
        .hide_inbox_once
        .store(true, std::sync::atomic::Ordering::SeqCst);
    clock.advance(1);
    assert_eq!(
        block_on(crate::usecases::inbox_or_new(&racing, &clock)),
        Ok(first)
    );
}

#[test]
fn a_project_is_renamed_with_the_rules_of_a_new_name() {
    let (store, clock) = setup();
    clock.advance(60);
    let mig = block_on(create_project(&store, &clock, "migração")).unwrap();
    block_on(create_project(&store, &clock, "ação")).unwrap();
    assert_eq!(
        block_on(rename_project(&store, &clock, mig, "  Migração de dados ")),
        Ok(())
    );
    assert_eq!(
        block_on(store.entity(mig)).unwrap().unwrap().name,
        "Migração de dados"
    );
    for (name, err) in [
        ("AÇÃO", NameError::Taken),
        (" ", NameError::Empty),
        ("Notas sem projeto", NameError::Reserved),
        ("o \"novo\"", NameError::Invalid),
        ("linha\nquebrada", NameError::Invalid),
    ] {
        assert_eq!(
            block_on(rename_project(&store, &clock, mig, name)),
            Err(err),
            "{name:?}"
        );
    }
    // «Notas sem projeto» is never renamed.
    let inbox = crate::usecases::entities::new_inbox(clock.now());
    block_on(store.add_entity(&inbox)).unwrap();
    assert_eq!(
        block_on(rename_project(&store, &clock, inbox.id, "caixa")),
        Err(NameError::Reserved)
    );
}
