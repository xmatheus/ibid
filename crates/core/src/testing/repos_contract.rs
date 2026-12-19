//! Contrato da porta `Repos`: todo adaptador passa pelos mesmos casos.

use crate::host::{HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use crate::ids::EntityId;
use crate::model::{Entity, EntityKind};
use crate::ports::{Repos, Store, StoreError};
use chrono::{DateTime, Utc};
use pollster::block_on;

/// Todo adaptador de `Repos` (que também é `Store`, para criar os projetos) deve passar.
/// Cada caso começa de um armazém vazio novo. Falha com pânico.
pub fn run<R: Repos + Store>(make: impl Fn() -> R) {
    link_then_list(make());
    unlink_wins_when_written_last(make());
    relink_after_unlink(make());
    link_is_idempotent(make());
    link_to_unknown_or_non_project_is_not_found(make());
    links_follow_project_merges(make());
    cache_overwrites_by_repo_and_number(make());
    host_item_is_none_when_absent(make());
    last_read_round_trips(make());
}

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

fn at() -> DateTime<Utc> {
    t("2026-12-18T14:00:00Z")
}

fn add<R: Store>(s: &R, kind: EntityKind, name: &str) -> EntityId {
    let e = Entity {
        id: EntityId::new(at()),
        kind,
        name: name.into(),
    };
    block_on(s.add_entity(&e)).unwrap();
    e.id
}

fn item(r: &str, n: u64, title: &str, state: HostState, updated: &str) -> HostItem {
    HostItem {
        at: ItemRef {
            repo: repo(r),
            number: n,
        },
        kind: HostItemKind::Issue,
        title: title.into(),
        state,
        url: format!("https://github.com/{r}/issues/{n}"),
        updated_at: t(updated),
        closed_at: (state != HostState::Open).then(|| t(updated)),
    }
}

fn link_then_list<R: Repos + Store>(s: R) {
    let a = add(&s, EntityKind::Project, "ibid");
    let b = add(&s, EntityKind::Project, "site novo");
    block_on(s.set_repo_link(a, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(a, &repo("acme/api-de-notas"), true, at())).unwrap();
    block_on(s.set_repo_link(b, &repo("acme/site"), true, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(a)).unwrap(),
        vec![repo("acme/site"), repo("acme/api-de-notas")]
    );
    assert_eq!(
        block_on(s.linked_repos()).unwrap(),
        vec![repo("acme/site"), repo("acme/api-de-notas")]
    );
    assert!(
        block_on(s.repos_of_project(add(&s, EntityKind::Project, "vazio")))
            .unwrap()
            .is_empty()
    );
}

fn unlink_wins_when_written_last<R: Repos + Store>(s: R) {
    let p = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(p, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(p, &repo("Acme/Site"), false, at())).unwrap();
    assert!(block_on(s.repos_of_project(p)).unwrap().is_empty());
    assert!(block_on(s.linked_repos()).unwrap().is_empty());
}

fn relink_after_unlink<R: Repos + Store>(s: R) {
    let p = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(p, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(p, &repo("acme/site"), false, at())).unwrap();
    block_on(s.set_repo_link(p, &repo("acme/site"), true, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(p)).unwrap(),
        vec![repo("acme/site")]
    );
}

fn link_is_idempotent<R: Repos + Store>(s: R) {
    let p = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(p, &repo("acme/site"), false, at())).unwrap();
    block_on(s.set_repo_link(p, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(p, &repo("ACME/site"), true, at())).unwrap();
    let got = block_on(s.repos_of_project(p)).unwrap();
    assert_eq!(got.len(), 1);
    // Fica a grafia gravada primeiro.
    assert_eq!(got[0].to_string(), "acme/site");
    block_on(s.set_repo_link(p, &repo("acme/site"), false, at())).unwrap();
    assert!(block_on(s.repos_of_project(p)).unwrap().is_empty());
}

fn link_to_unknown_or_non_project_is_not_found<R: Repos + Store>(s: R) {
    let person = add(&s, EntityKind::Person, "Marina");
    for id in [person, EntityId::new(at())] {
        assert_eq!(
            block_on(s.set_repo_link(id, &repo("acme/site"), true, at())),
            Err(StoreError::NotFound)
        );
    }
    assert!(block_on(s.linked_repos()).unwrap().is_empty());
}

fn links_follow_project_merges<R: Repos + Store>(s: R) {
    let a = add(&s, EntityKind::Project, "notas");
    let b = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(a, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(b, &repo("acme/api-de-notas"), true, at())).unwrap();
    block_on(s.merge_entities(a, b, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(b)).unwrap(),
        vec![repo("acme/site"), repo("acme/api-de-notas")]
    );
    // Desligar pelo projeto que sobrou vale também para a ligação feita no fundido.
    block_on(s.set_repo_link(b, &repo("acme/site"), false, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(b)).unwrap(),
        vec![repo("acme/api-de-notas")]
    );
}

fn cache_overwrites_by_repo_and_number<R: Repos + Store>(s: R) {
    let old = item(
        "acme/site",
        12,
        "Migração",
        HostState::Open,
        "2026-12-18T10:00:00Z",
    );
    let other = item(
        "acme/site",
        13,
        "Outra",
        HostState::Open,
        "2026-12-18T12:00:00Z",
    );
    let elsewhere = item(
        "acme/api-de-notas",
        12,
        "Fora",
        HostState::Open,
        "2026-12-18T09:00:00Z",
    );
    block_on(s.put_host_items(&[old, other.clone(), elsewhere], at())).unwrap();
    let title = "Migração não é só 🚀\nsegunda linha";
    let new = item(
        "Acme/Site",
        12,
        title,
        HostState::Closed,
        "2026-12-18T13:00:00Z",
    );
    block_on(s.put_host_items(std::slice::from_ref(&new), at())).unwrap();
    let got = block_on(s.host_items(&repo("acme/site"))).unwrap();
    assert_eq!(got, vec![new.clone(), other]);
    assert_eq!(got[0].title, title);
    assert_eq!(
        block_on(s.host_item(&"acme/site#12".parse().unwrap())).unwrap(),
        Some(new)
    );
    assert_eq!(
        block_on(s.host_items(&repo("acme/api-de-notas")))
            .unwrap()
            .len(),
        1
    );
}

fn host_item_is_none_when_absent<R: Repos + Store>(s: R) {
    assert_eq!(
        block_on(s.host_item(&"acme/site#1".parse().unwrap())).unwrap(),
        None
    );
    assert!(
        block_on(s.host_items(&repo("acme/site")))
            .unwrap()
            .is_empty()
    );
}

fn last_read_round_trips<R: Repos + Store>(s: R) {
    assert_eq!(block_on(s.last_read(&repo("acme/site"))).unwrap(), None);
    block_on(s.set_last_read(&repo("acme/site"), t("2026-12-18T14:00:00Z"))).unwrap();
    block_on(s.set_last_read(&repo("Acme/Site"), t("2026-12-18T15:00:00Z"))).unwrap();
    assert_eq!(
        block_on(s.last_read(&repo("acme/site"))).unwrap(),
        Some(t("2026-12-18T15:00:00Z"))
    );
    assert_eq!(
        block_on(s.last_read(&repo("acme/api-de-notas"))).unwrap(),
        None
    );
}

#[cfg(test)]
mod tests {
    use crate::ids::DeviceId;
    use crate::testing::MemStore;

    #[test]
    fn mem_store_passes_the_repos_contract() {
        super::run(|| MemStore::new(DeviceId::new(super::at())));
    }
}
