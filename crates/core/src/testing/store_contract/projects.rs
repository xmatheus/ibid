//! A project's name and exclusion, part of the `Store` contract.

use super::t;
use crate::ids::EntityId;
use crate::model::{Entity, EntityKind, INBOX_NAME};
use crate::ports::{Store, StoreError};
use chrono::{DateTime, Utc};
use pollster::block_on;

pub(super) fn run<S: Store>(make: &impl Fn() -> S) {
    a_rename_is_the_name_everywhere_and_the_last_row_wins(make());
    a_renamed_away_name_is_free(make());
    a_rename_refuses_a_name_in_use(make());
    the_inbox_and_non_projects_are_not_renamed(make());
    a_rename_through_a_merged_id_is_the_survivor_own(make());
}

fn at() -> DateTime<Utc> {
    t("2026-12-18T14:00:00Z")
}

fn add<S: Store>(s: &S, kind: EntityKind, name: &str) -> EntityId {
    let e = Entity {
        id: EntityId::new(at()),
        kind,
        name: name.into(),
    };
    block_on(s.add_entity(&e)).unwrap();
    e.id
}

fn rename<S: Store>(s: &S, p: EntityId, name: &str) -> Result<(), StoreError> {
    block_on(s.rename_project(p, name, at()))
}

fn name<S: Store>(s: &S, p: EntityId) -> String {
    block_on(s.entity(p)).unwrap().unwrap().name
}

fn found<S: Store>(s: &S, name: &str) -> Option<EntityId> {
    block_on(s.entity_by_name(EntityKind::Project, name))
        .unwrap()
        .map(|e| e.id)
}

fn a_rename_is_the_name_everywhere_and_the_last_row_wins<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    rename(&s, p, "Migração de dados").unwrap();
    rename(&s, p, "água viva").unwrap();
    assert_eq!(name(&s, p), "água viva");
    assert_eq!(found(&s, "ÁGUA VIVA"), Some(p));
    assert_eq!(found(&s, "Migração de dados"), None);
    let all = block_on(s.entities(EntityKind::Project)).unwrap();
    assert_eq!(
        all.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["água viva"]
    );
    // A change of case only is a rename of its own.
    rename(&s, p, "Água Viva").unwrap();
    assert_eq!(name(&s, p), "Água Viva");
}

fn a_renamed_away_name_is_free<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    rename(&s, p, "migração antiga").unwrap();
    assert_eq!(found(&s, "migração"), None);
    let q = add(&s, EntityKind::Project, "Migração");
    assert_eq!(found(&s, "migração"), Some(q));
    // The old holder may not take it back now.
    assert_eq!(rename(&s, p, "MIGRAÇÃO"), Err(StoreError::Conflict));
    assert_eq!(name(&s, p), "migração antiga");
}

fn a_rename_refuses_a_name_in_use<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    add(&s, EntityKind::Project, "ação");
    let merged = add(&s, EntityKind::Project, "não é só");
    block_on(s.merge_entities(merged, p, at())).unwrap();
    assert_eq!(rename(&s, merged, "AÇÃO"), Err(StoreError::Conflict));
    // A person's name is not a project's.
    add(&s, EntityKind::Person, "João");
    rename(&s, p, "joão").unwrap();
    assert_eq!(name(&s, p), "joão");
    // Another project's merged name still answers for its survivor: taken.
    let q = add(&s, EntityKind::Project, "site");
    assert_eq!(rename(&s, q, "não é só"), Err(StoreError::Conflict));
}

fn the_inbox_and_non_projects_are_not_renamed<S: Store>(s: S) {
    let inbox = add(&s, EntityKind::Project, INBOX_NAME);
    assert_eq!(rename(&s, inbox, "caixa"), Err(StoreError::Conflict));
    assert_eq!(name(&s, inbox), INBOX_NAME);
    let person = add(&s, EntityKind::Person, "João");
    assert_eq!(rename(&s, person, "Maria"), Err(StoreError::NotFound));
    assert_eq!(
        rename(&s, EntityId::new(at()), "ação"),
        Err(StoreError::NotFound)
    );
}

fn a_rename_through_a_merged_id_is_the_survivor_own<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "notas");
    let merged = add(&s, EntityKind::Project, "ibid");
    block_on(s.merge_entities(merged, survivor, at())).unwrap();
    rename(&s, merged, "caderno").unwrap();
    assert_eq!(name(&s, survivor), "caderno");
    assert_eq!(found(&s, "caderno"), Some(survivor));
    // The merged one keeps its own name, which still answers for the survivor.
    assert_eq!(name(&s, merged), "ibid");
    assert_eq!(found(&s, "ibid"), Some(survivor));
}
