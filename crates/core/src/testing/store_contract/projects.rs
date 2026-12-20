//! A project's name and exclusion, part of the `Store` contract.

use super::t;
use super::{batch, claim, msg};
use crate::ids::{EntityId, RetractionId};
use crate::model::{Author, Entity, EntityKind, INBOX_NAME, Retraction, RetractionTarget};
use crate::ports::{Store, StoreError};
use chrono::{DateTime, Utc};
use pollster::block_on;

pub(super) fn run<S: Store>(make: &impl Fn() -> S) {
    a_rename_is_the_name_everywhere_and_the_last_row_wins(make());
    a_renamed_away_name_is_free(make());
    a_rename_refuses_a_name_in_use(make());
    the_inbox_and_non_projects_are_not_renamed(make());
    a_rename_through_a_merged_id_is_the_survivor_own(make());
    an_excluded_project_is_hidden_with_its_retractions(make());
    an_excluded_name_is_free_and_restoring_it_then_conflicts(make());
    exclusion_refusals_write_nothing(make());
    excluding_through_a_merged_id_hides_the_survivor(make());
    restoring_conflicts_when_an_absorbed_name_is_taken(make());
    the_survivor_follows_merges_by_id_not_names(make());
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

fn excluded<S: Store>(s: &S) -> Vec<(String, DateTime<Utc>)> {
    block_on(s.excluded_projects())
        .unwrap()
        .into_iter()
        .map(|(e, at)| (e.name, at))
        .collect()
}

fn exclude<S: Store>(
    s: &S,
    p: EntityId,
    on: bool,
    rs: &[Retraction],
    at: &str,
) -> Result<(), StoreError> {
    block_on(s.set_project_excluded(p, on, rs, t(at)))
}

/// A note with one item in `p`, and the retraction of that item at `at`.
fn item_and_retraction<S: Store>(s: &S, p: EntityId, sent: &str, at: &str) -> Retraction {
    let m = msg(s, "migração do banco", sent, vec![]);
    block_on(s.add_message(&m, &[])).unwrap();
    let c = claim(s, &m, "migração do banco", vec![p]);
    block_on(s.commit_batch(&batch(&m, vec![c.clone()]))).unwrap();
    Retraction {
        id: RetractionId::new(t(at)),
        target: RetractionTarget::Claim(c.id),
        at: t(at),
        author: Author::User,
    }
}

fn an_excluded_project_is_hidden_with_its_retractions<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    let q = add(&s, EntityKind::Project, "ação");
    let r = item_and_retraction(&s, p, "2026-12-18T14:01:00Z", "2026-12-18T15:00:00Z");
    exclude(
        &s,
        p,
        true,
        std::slice::from_ref(&r),
        "2026-12-18T15:00:00Z",
    )
    .unwrap();
    assert_eq!(block_on(s.retractions()).unwrap(), vec![r.clone()]);
    assert_eq!(found(&s, "migração"), None);
    let all = block_on(s.entities(EntityKind::Project)).unwrap();
    assert_eq!(all.iter().map(|e| e.id).collect::<Vec<_>>(), [q]);
    // By id it is still there, with its name.
    assert_eq!(name(&s, p), "migração");
    assert_eq!(
        excluded(&s),
        [("migração".to_owned(), t("2026-12-18T15:00:00Z"))]
    );
    // Restoring: a row of its own; the last row wins.
    let back = Retraction {
        id: RetractionId::new(t("2026-12-18T16:00:00Z")),
        target: RetractionTarget::Retraction(r.id),
        at: t("2026-12-18T16:00:00Z"),
        author: Author::User,
    };
    exclude(
        &s,
        p,
        false,
        std::slice::from_ref(&back),
        "2026-12-18T16:00:00Z",
    )
    .unwrap();
    assert_eq!(found(&s, "MIGRAÇÃO"), Some(p));
    assert!(excluded(&s).is_empty());
    assert_eq!(block_on(s.retractions()).unwrap().len(), 2);
}

fn an_excluded_name_is_free_and_restoring_it_then_conflicts<S: Store>(s: S) {
    let p = add(&s, EntityKind::Project, "migração");
    exclude(&s, p, true, &[], "2026-12-18T15:00:00Z").unwrap();
    let q = add(&s, EntityKind::Project, "Migração");
    assert_eq!(found(&s, "migração"), Some(q));
    assert_eq!(
        exclude(&s, p, false, &[], "2026-12-18T16:00:00Z"),
        Err(StoreError::NameTaken("migração".to_owned()))
    );
    assert_eq!(excluded(&s).len(), 1);
    // Renamed while excluded, it comes back.
    rename(&s, p, "migração antiga").unwrap();
    exclude(&s, p, false, &[], "2026-12-18T16:00:00Z").unwrap();
    assert_eq!(found(&s, "migração antiga"), Some(p));
    assert_eq!(found(&s, "migração"), Some(q));
}

fn exclusion_refusals_write_nothing<S: Store>(s: S) {
    let inbox = add(&s, EntityKind::Project, INBOX_NAME);
    assert_eq!(
        exclude(&s, inbox, true, &[], "2026-12-18T15:00:00Z"),
        Err(StoreError::Conflict)
    );
    let person = add(&s, EntityKind::Person, "João");
    assert_eq!(
        exclude(&s, person, true, &[], "2026-12-18T15:00:00Z"),
        Err(StoreError::NotFound)
    );
    let p = add(&s, EntityKind::Project, "migração");
    // Not excluded: nothing to restore.
    assert_eq!(
        exclude(&s, p, false, &[], "2026-12-18T15:00:00Z"),
        Err(StoreError::Conflict)
    );
    // A retraction with an unknown target: neither the row nor the retractions.
    let mut r = item_and_retraction(&s, p, "2026-12-18T14:01:00Z", "2026-12-18T15:00:00Z");
    let good = r.clone();
    r.id = RetractionId::new(t("2026-12-18T15:00:01Z"));
    r.target = RetractionTarget::Retraction(RetractionId::new(t("2026-12-18T15:00:02Z")));
    assert_eq!(
        exclude(&s, p, true, &[good.clone(), r], "2026-12-18T15:00:00Z"),
        Err(StoreError::NotFound)
    );
    assert!(excluded(&s).is_empty());
    assert_eq!(block_on(s.retractions()).unwrap(), vec![]);
    exclude(&s, p, true, &[good], "2026-12-18T15:00:00Z").unwrap();
    // Already excluded.
    assert_eq!(
        exclude(&s, p, true, &[], "2026-12-18T15:30:00Z"),
        Err(StoreError::Conflict)
    );
}

fn excluding_through_a_merged_id_hides_the_survivor<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "notas");
    let merged = add(&s, EntityKind::Project, "ibid");
    block_on(s.merge_entities(merged, survivor, at())).unwrap();
    exclude(&s, merged, true, &[], "2026-12-18T15:00:00Z").unwrap();
    assert_eq!(found(&s, "ibid"), None);
    assert_eq!(found(&s, "notas"), None);
    assert_eq!(
        excluded(&s),
        [("notas".to_owned(), t("2026-12-18T15:00:00Z"))]
    );
    assert!(
        block_on(s.entities(EntityKind::Project))
            .unwrap()
            .is_empty()
    );
}

fn restoring_conflicts_when_an_absorbed_name_is_taken<S: Store>(s: S) {
    let survivor = add(&s, EntityKind::Project, "notas");
    let merged = add(&s, EntityKind::Project, "ibid");
    block_on(s.merge_entities(merged, survivor, at())).unwrap();
    exclude(&s, survivor, true, &[], "2026-12-18T15:00:00Z").unwrap();
    let fresh = add(&s, EntityKind::Project, "Ibid");
    assert_eq!(found(&s, "ibid"), Some(fresh));
    assert_eq!(
        exclude(&s, survivor, false, &[], "2026-12-18T16:00:00Z"),
        Err(StoreError::NameTaken("ibid".to_owned())),
        "the absorbed name «ibid» answers for another live project now"
    );
    assert_eq!(found(&s, "ibid"), Some(fresh));
    assert_eq!(excluded(&s).len(), 1);
}

fn the_survivor_follows_merges_by_id_not_names<S: Store>(s: S) {
    let survivor = |id| block_on(s.survivor(id)).unwrap();
    let notas = add(&s, EntityKind::Project, "notas");
    let ibid = add(&s, EntityKind::Project, "ibid");
    let api = add(&s, EntityKind::Project, "api");
    assert_eq!(survivor(api), Some(api));
    // A chain: api → ibid → notas.
    block_on(s.merge_entities(api, ibid, at())).unwrap();
    block_on(s.merge_entities(ibid, notas, at())).unwrap();
    assert_eq!(survivor(api), Some(notas));
    assert_eq!(survivor(notas), Some(notas));
    // Excluded, and its absorbed name taken by a new project: still the excluded survivor.
    exclude(&s, notas, true, &[], "2026-12-18T15:00:00Z").unwrap();
    let fresh = add(&s, EntityKind::Project, "ibid");
    assert_eq!(found(&s, "ibid"), Some(fresh));
    assert_eq!(survivor(ibid), Some(notas));
    assert_eq!(survivor(fresh), Some(fresh));
    assert_eq!(survivor(EntityId::new(at())), None);
}
