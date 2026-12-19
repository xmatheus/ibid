use super::*;
use crate::model::ClaimKind;
use crate::palette::{PALETTE_ROWS, PALETTE_SCAN, PaletteQuery};
use crate::usecases::find;
use std::time::Instant;

fn entity(store: &MemStore, clock: &FixedClock, kind: EntityKind, name: &str) -> EntityId {
    clock.advance(60);
    let e = Entity {
        id: EntityId::new(clock.now()),
        kind,
        name: name.into(),
    };
    block_on(store.add_entity(&e)).unwrap();
    e.id
}

/// A note organized with these items (text, entities), a single batch.
fn items(store: &MemStore, clock: &FixedClock, list: &[(String, Vec<EntityId>)]) -> Vec<Claim> {
    clock.advance(60);
    let now = clock.now();
    let m = Message {
        id: MessageId::new(now),
        device: store.device(),
        text: "várias".into(),
        sent_at: now,
        attachments: vec![],
    };
    block_on(store.add_message(&m, &[])).unwrap();
    let claims: Vec<Claim> = list
        .iter()
        .map(|(text, entities)| Claim {
            id: ClaimId::new(now),
            device: store.device(),
            message: m.id,
            kind: ClaimKind::Fact,
            text: text.clone(),
            entities: entities.clone(),
            created_at: now,
            due: None,
            author: fake_author(),
            pending_on: None,
        })
        .collect();
    block_on(store.commit_batch(&StructureBatch {
        message: m.id,
        claims: claims.clone(),
        new_entities: vec![],
        relations: vec![],
        question: None,
        retractions: vec![],
        answers: None,
        next: MessageState::Structured,
        at: now,
    }))
    .unwrap();
    claims
}

fn query(text: &str, person: Option<EntityId>) -> PaletteQuery {
    PaletteQuery {
        text: text.into(),
        person,
    }
}

#[test]
fn find_over_10_000_items_stops_at_the_scan_cap() {
    let (store, clock) = setup();
    let list: Vec<(String, Vec<EntityId>)> = (0..10_000)
        .map(|i| (format!("migração {i} não é só copiar"), vec![]))
        .collect();
    items(&store, &clock, &list);
    let spy = SpyStore::over(store);
    let started = Instant::now();
    let found = block_on(find(&spy, &query("mi", None))).unwrap();
    eprintln!("find sobre 10 000 itens: {:?}", started.elapsed());
    assert_eq!(found.items.len(), PALETTE_ROWS);
    assert_eq!(found.total, PALETTE_SCAN);
    assert!(found.capped);
    assert_eq!(
        *spy.search_limits.lock().unwrap(),
        [PALETTE_SCAN + 1],
        "one more to know whether it cut"
    );
    assert_eq!(spy.searches(), ["mi"]);
}

#[test]
fn find_with_a_person_returns_only_their_items() {
    let (store, clock) = setup();
    let maria = entity(&store, &clock, EntityKind::Person, "Maria Fernanda");
    let joao = entity(&store, &clock, EntityKind::Person, "João");
    items(
        &store,
        &clock,
        &[
            ("Fotos da assembleia, não é só tirar".into(), vec![maria]),
            ("Migração do formulário".into(), vec![maria, joao]),
            ("Migração do banco".into(), vec![joao]),
        ],
    );
    let texts = |f: &crate::palette::Found| -> Vec<String> {
        let mut v: Vec<String> = f.items.iter().map(|l| l.claim.text.clone()).collect();
        v.sort();
        v
    };
    let f = block_on(find(&store, &query("", Some(maria)))).unwrap();
    assert_eq!(
        texts(&f),
        [
            "Fotos da assembleia, não é só tirar",
            "Migração do formulário"
        ]
    );
    assert_eq!((f.total, f.capped), (2, false));
    assert!(f.projects.is_empty() && f.people.is_empty());
    let f = block_on(find(&store, &query("migra", Some(maria)))).unwrap();
    assert_eq!(texts(&f), ["Migração do formulário"]);
}

#[test]
fn names_come_by_word_start_and_the_inbox_never_does() {
    let (store, clock) = setup();
    entity(&store, &clock, EntityKind::Project, "marketing");
    entity(&store, &clock, EntityKind::Project, "água viva");
    let inbox = entity(&store, &clock, EntityKind::Project, INBOX_NAME);
    let maria = entity(&store, &clock, EntityKind::Person, "Maria Fernanda");
    items(
        &store,
        &clock,
        &[
            ("Lançamento passa para março".into(), vec![maria, inbox]),
            ("Fala com a Maria sobre a ação".into(), vec![]),
        ],
    );
    let f = block_on(find(&store, &query("mar", None))).unwrap();
    let projects: Vec<&str> = f.projects.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(projects, ["marketing"]);
    let people: Vec<(&str, usize)> = f
        .people
        .iter()
        .map(|(e, n)| (e.name.as_str(), *n))
        .collect();
    assert_eq!(people, [("Maria Fernanda", 1)]);
    assert_eq!(f.items.len(), 2);
    assert!(!f.capped);
    let f = block_on(find(&store, &query("inb", None))).unwrap();
    assert!(f.projects.is_empty());
    let f = block_on(find(&store, &query("AGUA", None))).unwrap();
    assert_eq!(f.projects.len(), 1);
    assert_eq!(
        block_on(find(&store, &query("  ", None))).unwrap(),
        Default::default()
    );
}

#[test]
fn items_in_effect_come_first_then_newest_first() {
    let (store, clock) = setup();
    let old = items(&store, &clock, &[("Migração antiga".into(), vec![])]).remove(0);
    let new = items(&store, &clock, &[("Migração nova".into(), vec![])]).remove(0);
    let gone = items(&store, &clock, &[("Migração desfeita".into(), vec![])]).remove(0);
    clock.advance(60);
    block_on(crate::usecases::undo_message(&store, &clock, gone.message)).unwrap();
    let f = block_on(find(&store, &query("migr", None))).unwrap();
    let got: Vec<&str> = f.items.iter().map(|l| l.claim.text.as_str()).collect();
    assert_eq!(
        got,
        [new.text.as_str(), old.text.as_str(), gone.text.as_str()]
    );
    assert_eq!(f.total, 3);
}
