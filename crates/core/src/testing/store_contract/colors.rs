//! The colour of a project's icon, part of the `Store` contract.

use super::t;
use crate::ids::EntityId;
use crate::model::{Entity, EntityKind, ProjectColor, Rgb};
use crate::ports::{Store, StoreError};
use chrono::{DateTime, Utc};
use pollster::block_on;

pub(super) fn run<S: Store>(make: &impl Fn() -> S) {
    color_is_the_default_until_chosen_and_the_last_row_wins(make());
    choosing_the_color_in_force_changes_nothing(make());
    color_of_an_unknown_or_non_project_is_not_found(make());
    a_choice_through_a_merged_id_is_the_survivor_own(make());
    every_color_round_trips(make());
    a_custom_color_round_trips_exactly(make());
    the_survivor_keeps_its_own_older_color(make());
    a_survivor_without_a_color_takes_the_absorbed_one(make());
    a_survivor_reset_to_default_stays_default(make());
    a_chain_of_three_keeps_each_survivor_own_color(make());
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

fn set<S: Store>(s: &S, p: EntityId, c: ProjectColor) {
    block_on(s.set_project_color(p, c, at())).unwrap();
}

fn color<S: Store>(s: &S, p: EntityId) -> ProjectColor {
    block_on(s.project_colors())
        .unwrap()
        .get(&p)
        .copied()
        .unwrap_or_default()
}

fn merge<S: Store>(s: &S, from: EntityId, into: EntityId) {
    block_on(s.merge_entities(from, into, at())).unwrap();
}

fn color_is_the_default_until_chosen_and_the_last_row_wins<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    let q = add(&s, EntityKind::Project, "água viva");
    assert_eq!(color(&s, p), ProjectColor::Default);
    block_on(s.set_project_color(p, ProjectColor::Amber, t("2026-12-18T14:00:00Z"))).unwrap();
    // The last recorded wins, even with an earlier instant.
    block_on(s.set_project_color(p, ProjectColor::Teal, t("2026-12-18T13:00:00Z"))).unwrap();
    assert_eq!(color(&s, p), ProjectColor::Teal);
    assert_eq!(color(&s, q), ProjectColor::Default);
    set(&s, p, ProjectColor::Default);
    assert_eq!(color(&s, p), ProjectColor::Default);
}

fn choosing_the_color_in_force_changes_nothing<S: Store>(s: S) {
    // Observed through the merge rule: a written row would be the survivor's own and win over a
    // later absorbed colour; no row lets that colour through. Same for an explicit Default on a
    // project that never had a colour.
    let a = add(&s, EntityKind::Project, "migração");
    let b = add(&s, EntityKind::Project, "migra");
    let c = add(&s, EntityKind::Project, "migrar");
    set(&s, a, ProjectColor::Default);
    set(&s, b, ProjectColor::Violet);
    merge(&s, b, a);
    assert_eq!(color(&s, a), ProjectColor::Violet);
    set(&s, a, ProjectColor::Violet);
    set(&s, c, ProjectColor::Amber);
    merge(&s, c, a);
    assert_eq!(color(&s, a), ProjectColor::Amber);
}

fn color_of_an_unknown_or_non_project_is_not_found<S: Store>(s: S) {
    let person = add(&s, EntityKind::Person, "João");
    for id in [person, EntityId::new(at())] {
        assert_eq!(
            block_on(s.set_project_color(id, ProjectColor::Moss, at())),
            Err(StoreError::NotFound)
        );
    }
    assert!(block_on(s.project_colors()).unwrap().is_empty());
}

fn a_choice_through_a_merged_id_is_the_survivor_own<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "notas");
    let merged = add(&s, EntityKind::Project, "ibid");
    let other = add(&s, EntityKind::Project, "site");
    set(&s, other, ProjectColor::Plum);
    merge(&s, merged, survivor);
    set(&s, merged, ProjectColor::Green);
    // Only survivors are keys.
    let all = block_on(s.project_colors()).unwrap();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all.get(&survivor), Some(&ProjectColor::Green));
    assert_eq!(all.get(&other), Some(&ProjectColor::Plum));
}

fn every_color_round_trips<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    for c in ProjectColor::ALL.iter().rev() {
        set(&s, p, *c);
        assert_eq!(color(&s, p), *c);
    }
}

fn a_custom_color_round_trips_exactly<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    let chosen = ProjectColor::Custom(Rgb::new(0x3A, 0x7B, 0xD5));
    set(&s, p, chosen);
    assert_eq!(color(&s, p), chosen);
    set(&s, p, ProjectColor::Teal);
    set(&s, p, ProjectColor::Custom(Rgb::new(0, 0, 0)));
    assert_eq!(color(&s, p), ProjectColor::Custom(Rgb::new(0, 0, 0)));
}

fn the_survivor_keeps_its_own_older_color<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "migração");
    let absorbed = add(&s, EntityKind::Project, "migra");
    set(&s, survivor, ProjectColor::Olive);
    set(&s, absorbed, ProjectColor::Amber);
    merge(&s, absorbed, survivor);
    assert_eq!(color(&s, survivor), ProjectColor::Olive);
}

fn a_survivor_without_a_color_takes_the_absorbed_one<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "migração");
    let absorbed = add(&s, EntityKind::Project, "migra");
    set(&s, absorbed, ProjectColor::Violet);
    merge(&s, absorbed, survivor);
    assert_eq!(color(&s, survivor), ProjectColor::Violet);
}

fn a_survivor_reset_to_default_stays_default<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "migração");
    let absorbed = add(&s, EntityKind::Project, "migra");
    set(&s, survivor, ProjectColor::Teal);
    set(&s, survivor, ProjectColor::Default);
    set(&s, absorbed, ProjectColor::Plum);
    merge(&s, absorbed, survivor);
    assert_eq!(color(&s, survivor), ProjectColor::Default);
}

fn a_chain_of_three_keeps_each_survivor_own_color<S: Store>(s: S) {
    // C (newest row) goes into B, which had its own colour: B keeps Amber. B then goes into A,
    // which never had one: A takes B's colour, not C's newer row.
    let a = add(&s, EntityKind::Project, "ação");
    let b = add(&s, EntityKind::Project, "ação social");
    let c = add(&s, EntityKind::Project, "ação de rua");
    set(&s, b, ProjectColor::Amber);
    set(&s, c, ProjectColor::Violet);
    merge(&s, c, b);
    assert_eq!(color(&s, b), ProjectColor::Amber);
    merge(&s, b, a);
    assert_eq!(color(&s, a), ProjectColor::Amber);
    // A choice through the oldest merged id is a row of A's own.
    set(&s, c, ProjectColor::Green);
    assert_eq!(color(&s, a), ProjectColor::Green);
}
