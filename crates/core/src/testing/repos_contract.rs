//! Contract of the `Repos` port: every adapter goes through the same cases.

use crate::host::{Capped, HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use crate::ids::EntityId;
use crate::model::{Entity, EntityKind};
use crate::ports::{Repos, Store, StoreError};
use chrono::{DateTime, Utc};
use pollster::block_on;

/// Every `Repos` adapter (which is also a `Store`, to create the projects) must pass. Each case
/// starts from a new empty store. Fails by panicking.
pub fn run<R: Repos + Store>(make: impl Fn() -> R) {
    link_then_list(make());
    unlink_wins_when_written_last(make());
    relink_after_unlink(make());
    relink_moves_the_repo_to_the_end(make());
    last_written_wins_regardless_of_at(make());
    names_come_back_lowercase(make());
    linked_repos_keep_the_order_of_the_rows(make());
    merge_decides_by_the_last_row_written(make());
    cache_keeps_kind_state_and_closed_at(make());
    link_is_idempotent(make());
    link_to_unknown_or_non_project_is_not_found(make());
    the_inbox_links_no_repository(make());
    links_follow_project_merges(make());
    cache_overwrites_by_repo_and_number(make());
    host_item_is_none_when_absent(make());
    forget_removes_only_the_items_named(make());
    sharing_ranks_open_titles_by_the_weight_of_shared_words(make());
    last_read_round_trips(make());
    the_last_account_written_reads_the_repository(make());
    read_cap_round_trips(make());
    summary_counts_every_open_item_and_reads_the_first_rows(make());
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
    assert_eq!(block_on(s.repos_of_project(p)).unwrap().len(), 1);
    block_on(s.set_repo_link(p, &repo("acme/site"), false, at())).unwrap();
    assert!(block_on(s.repos_of_project(p)).unwrap().is_empty());
    // Linking what is already linked does not write: the repository keeps its place.
    let q = add(&s, EntityKind::Project, "outro");
    for r in ["acme/site", "acme/api-de-notas", "acme/site"] {
        block_on(s.set_repo_link(q, &repo(r), true, at())).unwrap();
    }
    assert_eq!(
        block_on(s.repos_of_project(q)).unwrap(),
        vec![repo("acme/site"), repo("acme/api-de-notas")]
    );
}

fn relink_moves_the_repo_to_the_end<R: Repos + Store>(s: R) {
    let p = add(&s, EntityKind::Project, "ibid");
    let q = add(&s, EntityKind::Project, "outro");
    for (id, r, on) in [
        (p, "acme/site", true),
        (p, "acme/api-de-notas", true),
        (p, "acme/site", false),
        (p, "acme/site", true),
        (q, "acme/api-de-notas", true),
    ] {
        block_on(s.set_repo_link(id, &repo(r), on, at())).unwrap();
    }
    let expected = vec![repo("acme/api-de-notas"), repo("acme/site")];
    assert_eq!(block_on(s.repos_of_project(p)).unwrap(), expected);
    assert_eq!(block_on(s.linked_repos()).unwrap(), expected);
}

fn last_written_wins_regardless_of_at<R: Repos + Store>(s: R) {
    let p = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(p, &repo("acme/site"), true, t("2026-12-18T14:00:00Z"))).unwrap();
    block_on(s.set_repo_link(p, &repo("acme/site"), false, t("2026-12-18T13:00:00Z"))).unwrap();
    assert!(block_on(s.repos_of_project(p)).unwrap().is_empty());
    block_on(s.set_last_read(&repo("acme/site"), t("2026-12-18T15:00:00Z"))).unwrap();
    block_on(s.set_last_read(&repo("acme/site"), t("2026-12-18T09:00:00Z"))).unwrap();
    assert_eq!(
        block_on(s.last_read(&repo("acme/site"))).unwrap(),
        Some(t("2026-12-18T09:00:00Z"))
    );
}

fn names_come_back_lowercase<R: Repos + Store>(s: R) {
    let p = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(p, &repo("Acme/Site"), true, at())).unwrap();
    let names = |v: Vec<RepoRef>| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        names(block_on(s.repos_of_project(p)).unwrap()),
        ["acme/site"]
    );
    assert_eq!(names(block_on(s.linked_repos()).unwrap()), ["acme/site"]);
    block_on(s.set_repo_link(p, &repo("ACME/SITE"), false, at())).unwrap();
    assert!(block_on(s.repos_of_project(p)).unwrap().is_empty());
    let mut issue = item(
        "Acme/Site",
        12,
        "Ação",
        HostState::Open,
        "2026-12-18T10:00:00Z",
    );
    issue.url = "https://github.com/Acme/Site/issues/12".into();
    block_on(s.put_host_items(std::slice::from_ref(&issue))).unwrap();
    let got = block_on(s.host_item(&"acme/site#12".parse().unwrap()))
        .unwrap()
        .unwrap();
    assert_eq!(got.at.to_string(), "acme/site#12");
    let listed = block_on(s.host_items(&repo("acme/site"))).unwrap();
    assert_eq!(listed[0].at.to_string(), "acme/site#12");
    block_on(s.set_last_read(&repo("Acme/Site"), at())).unwrap();
    assert_eq!(
        block_on(s.last_read(&repo("acme/site"))).unwrap(),
        Some(at())
    );
}

fn linked_repos_keep_the_order_of_the_rows<R: Repos + Store>(s: R) {
    let a = add(&s, EntityKind::Project, "ibid");
    let b = add(&s, EntityKind::Project, "site novo");
    // Interleaved: the order is that of the rows, not project by project.
    for (p, r) in [(a, "acme/x"), (b, "acme/y"), (a, "acme/z")] {
        block_on(s.set_repo_link(p, &repo(r), true, at())).unwrap();
    }
    assert_eq!(
        block_on(s.linked_repos()).unwrap(),
        vec![repo("acme/x"), repo("acme/y"), repo("acme/z")]
    );
    // Linked by two projects: stays in the place of the first pair.
    block_on(s.set_repo_link(b, &repo("acme/x"), true, at())).unwrap();
    assert_eq!(
        block_on(s.linked_repos()).unwrap(),
        vec![repo("acme/x"), repo("acme/y"), repo("acme/z")]
    );
}

fn merge_decides_by_the_last_row_written<R: Repos + Store>(s: R) {
    // A links and unlinks; then C links; C merged into A: the last row (C links) wins.
    let a = add(&s, EntityKind::Project, "ibid");
    let c = add(&s, EntityKind::Project, "notas");
    block_on(s.set_repo_link(a, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(a, &repo("acme/site"), false, at())).unwrap();
    block_on(s.set_repo_link(c, &repo("acme/site"), true, at())).unwrap();
    block_on(s.merge_entities(c, a, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(a)).unwrap(),
        vec![repo("acme/site")]
    );
    // Reverse order: C links first; A links and unlinks afterwards: the last row (A unlinks) wins.
    let a = add(&s, EntityKind::Project, "api");
    let c = add(&s, EntityKind::Project, "api antiga");
    block_on(s.set_repo_link(c, &repo("acme/api-de-notas"), true, at())).unwrap();
    block_on(s.set_repo_link(a, &repo("acme/api-de-notas"), true, at())).unwrap();
    block_on(s.set_repo_link(a, &repo("acme/api-de-notas"), false, at())).unwrap();
    block_on(s.merge_entities(c, a, at())).unwrap();
    assert!(block_on(s.repos_of_project(a)).unwrap().is_empty());
    assert_eq!(block_on(s.linked_repos()).unwrap(), vec![repo("acme/site")]);
}

fn link_to_unknown_or_non_project_is_not_found<R: Repos + Store>(s: R) {
    let person = add(&s, EntityKind::Person, "Marina");
    for id in [person, EntityId::new(at())] {
        for on in [true, false] {
            assert_eq!(
                block_on(s.set_repo_link(id, &repo("acme/site"), on, at())),
                Err(StoreError::NotFound)
            );
        }
    }
    assert!(block_on(s.linked_repos()).unwrap().is_empty());
}

/// «Notas sem projeto» has no repositories: linking is Conflict and writes nothing; unlinking (there
/// is nothing linked) is Ok.
fn the_inbox_links_no_repository<R: Repos + Store>(s: R) {
    let inbox = add(&s, EntityKind::Project, crate::model::INBOX_NAME);
    assert_eq!(
        block_on(s.set_repo_link(inbox, &repo("acme/site"), true, at())),
        Err(StoreError::Conflict)
    );
    block_on(s.set_repo_link(inbox, &repo("acme/site"), false, at())).unwrap();
    assert!(block_on(s.linked_repos()).unwrap().is_empty());
}

fn links_follow_project_merges<R: Repos + Store>(s: R) {
    let a = add(&s, EntityKind::Project, "notas");
    let b = add(&s, EntityKind::Project, "ibid");
    block_on(s.set_repo_link(a, &repo("acme/site"), true, at())).unwrap();
    block_on(s.set_repo_link(b, &repo("acme/api-de-notas"), true, at())).unwrap();
    // Both link the same repository before the merge: it appears once (at the position of the last
    // row).
    block_on(s.set_repo_link(b, &repo("Acme/Site"), true, at())).unwrap();
    block_on(s.merge_entities(a, b, at())).unwrap();
    let both = vec![repo("acme/api-de-notas"), repo("acme/site")];
    assert_eq!(block_on(s.repos_of_project(b)).unwrap(), both);
    // With the merged id, the answer is that of the project that remained.
    assert_eq!(block_on(s.repos_of_project(a)).unwrap(), both);
    assert_eq!(block_on(s.linked_repos()).unwrap(), both);
    // Linking by the merged id acts on what remained.
    block_on(s.set_repo_link(a, &repo("acme/novo"), true, at())).unwrap();
    assert_eq!(block_on(s.repos_of_project(b)).unwrap().len(), 3);
    // Unlinking through what remained also applies to the link made on the merged one.
    block_on(s.set_repo_link(b, &repo("acme/site"), false, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(b)).unwrap(),
        vec![repo("acme/api-de-notas"), repo("acme/novo")]
    );
    block_on(s.set_repo_link(a, &repo("acme/novo"), false, at())).unwrap();
    assert_eq!(
        block_on(s.repos_of_project(a)).unwrap(),
        vec![repo("acme/api-de-notas")]
    );
}

fn cache_overwrites_by_repo_and_number<R: Repos + Store>(s: R) {
    // The higher number has the oldest date: ordering by number gives another order.
    let old = item(
        "acme/site",
        12,
        "Migração",
        HostState::Open,
        "2026-12-18T10:00:00Z",
    );
    let newer = item(
        "acme/site",
        13,
        "Outra",
        HostState::Open,
        "2026-12-18T12:00:00Z",
    );
    let tied = item(
        "acme/site",
        14,
        "Empate",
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
    block_on(s.put_host_items(&[old, newer.clone(), tied.clone(), elsewhere])).unwrap();
    let numbers = |s: &R| -> Vec<u64> {
        block_on(s.host_items(&repo("acme/site")))
            .unwrap()
            .iter()
            .map(|i| i.at.number)
            .collect()
    };
    // Newest first; tie: higher number first.
    assert_eq!(numbers(&s), [14, 13, 12]);
    let title = "Migração não é só 🚀\nsegunda linha";
    let new = item(
        "Acme/Site",
        12,
        title,
        HostState::Closed,
        "2026-12-18T13:00:00Z",
    );
    block_on(s.put_host_items(std::slice::from_ref(&new))).unwrap();
    let got = block_on(s.host_items(&repo("acme/site"))).unwrap();
    assert_eq!(got, vec![new.clone(), tied, newer]);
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

fn cache_keeps_kind_state_and_closed_at<R: Repos + Store>(s: R) {
    let mut pr = item(
        "acme/site",
        7,
        "Ação",
        HostState::Merged,
        "2026-12-18T11:00:00Z",
    );
    pr.kind = HostItemKind::PullRequest;
    pr.closed_at = Some(t("2026-12-18T10:30:00Z"));
    let issue = item(
        "acme/site",
        8,
        "Bug",
        HostState::Closed,
        "2026-12-18T09:00:00Z",
    );
    block_on(s.put_host_items(&[pr.clone(), issue.clone()])).unwrap();
    assert_eq!(
        block_on(s.host_item(&"acme/site#7".parse().unwrap())).unwrap(),
        Some(pr.clone())
    );
    assert_eq!(
        block_on(s.host_items(&repo("acme/site"))).unwrap(),
        vec![pr, issue]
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

fn forget_removes_only_the_items_named<R: Repos + Store>(s: R) {
    let keep = item(
        "acme/site",
        2,
        "Exportação",
        HostState::Open,
        "2026-12-18T13:00:00Z",
    );
    let other = item(
        "acme/api",
        1,
        "Migração",
        HostState::Open,
        "2026-12-18T13:00:00Z",
    );
    block_on(s.put_host_items(&[
        item(
            "acme/site",
            1,
            "Ação",
            HostState::Open,
            "2026-12-18T12:00:00Z",
        ),
        keep.clone(),
        other.clone(),
    ]))
    .unwrap();
    // One absent and one of another repository with the same number: ignored and kept.
    block_on(s.forget_host_items(&[
        "acme/site#1".parse().unwrap(),
        "acme/site#9".parse().unwrap(),
    ]))
    .unwrap();
    assert_eq!(block_on(s.host_items(&repo("acme/site"))).unwrap(), [keep]);
    assert_eq!(block_on(s.host_items(&repo("acme/api"))).unwrap(), [other]);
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

fn read_cap_round_trips<R: Repos + Store>(s: R) {
    let site = repo("acme/site");
    assert_eq!(block_on(s.read_cap(&site)).unwrap(), None);
    let counted = Capped { open: Some(412) };
    block_on(s.set_read_cap(&repo("Acme/Site"), Some(counted))).unwrap();
    assert_eq!(block_on(s.read_cap(&site)).unwrap(), Some(counted));
    let uncounted = Capped { open: None };
    block_on(s.set_read_cap(&site, Some(uncounted))).unwrap();
    assert_eq!(block_on(s.read_cap(&site)).unwrap(), Some(uncounted));
    assert_eq!(
        block_on(s.read_cap(&repo("acme/api-de-notas"))).unwrap(),
        None
    );
    block_on(s.set_read_cap(&site, None)).unwrap();
    assert_eq!(block_on(s.read_cap(&site)).unwrap(), None);
    // Clearing what was never set is fine.
    block_on(s.set_read_cap(&site, None)).unwrap();
}

/// Counts over every item of the repositories asked (closed ones too, others' not); the open ones
/// that share a word, rarer words first, then the most recently updated; a rewritten or forgotten
/// title moves with its item.
fn sharing_ranks_open_titles_by_the_weight_of_shared_words<R: Repos + Store>(s: R) {
    block_on(s.put_host_items(&[
        item(
            "acme/site",
            1,
            "Migração do banco",
            HostState::Open,
            "2026-12-18T10:00:00Z",
        ),
        item(
            "acme/site",
            2,
            "Migração da ação",
            HostState::Open,
            "2026-12-18T11:00:00Z",
        ),
        item(
            "acme/site",
            3,
            "Exportação lenta",
            HostState::Open,
            "2026-12-18T12:00:00Z",
        ),
        item(
            "acme/site",
            4,
            "Migração antiga",
            HostState::Closed,
            "2026-12-18T13:00:00Z",
        ),
        item(
            "acme/site",
            5,
            "Ação que some",
            HostState::Open,
            "2026-12-18T09:00:00Z",
        ),
        item(
            "acme/api",
            1,
            "Ação na API",
            HostState::Open,
            "2026-12-18T14:00:00Z",
        ),
    ]))
    .unwrap();
    let words = crate::host::title_words("a migração e a ação");
    let site = [repo("acme/site")];
    let numbers = |v: &[HostItem]| v.iter().map(|i| i.at.number).collect::<Vec<_>>();
    let (top, stats) = block_on(s.host_items_sharing(&site, &words, 10)).unwrap();
    assert_eq!(stats.items, 5);
    assert_eq!(stats.titles_with.get("migracao"), Some(&3));
    assert_eq!(stats.titles_with.get("acao"), Some(&2));
    // #2 has both words; «ação» (2 titles) weighs more than «migração» (3): #5, then #1.
    assert_eq!(numbers(&top), [2, 5, 1]);
    let (top, _) = block_on(s.host_items_sharing(&site, &words, 2)).unwrap();
    assert_eq!(numbers(&top), [2, 5]);
    let (top, stats) =
        block_on(s.host_items_sharing(&[repo("acme/site"), repo("acme/api")], &words, 10)).unwrap();
    assert_eq!(stats.items, 6);
    // Same weight as #5: the most recently updated first.
    assert_eq!(numbers(&top), [2, 1, 1, 5]);
    assert_eq!(top[1].at.repo, repo("acme/api"));
    block_on(s.put_host_items(&[item(
        "acme/site",
        2,
        "Exportação do banco",
        HostState::Open,
        "2026-12-18T11:00:00Z",
    )]))
    .unwrap();
    block_on(s.forget_host_items(&["acme/site#5".parse().unwrap()])).unwrap();
    let (top, stats) = block_on(s.host_items_sharing(&site, &words, 10)).unwrap();
    assert_eq!(numbers(&top), [1]);
    assert_eq!(stats.items, 4);
    assert_eq!(stats.titles_with.get("acao"), None);
    let (top, stats) = block_on(s.host_items_sharing(&[], &words, 10)).unwrap();
    assert!(top.is_empty());
    assert_eq!(stats.items, 0);
}

/// The first open items in the cache's order with the counts of all of them; the first closed since
/// the instant, most recently closed first, with how many; another repository's never.
fn summary_counts_every_open_item_and_reads_the_first_rows<R: Repos + Store>(s: R) {
    let mut items = Vec::new();
    for n in 1..=7u64 {
        let mut i = item(
            "acme/site",
            n,
            "Migração do formulário",
            HostState::Open,
            &format!("2026-12-1{n}T10:00:00Z"),
        );
        if n % 3 == 0 {
            i.kind = HostItemKind::PullRequest;
        }
        items.push(i);
    }
    for (n, state, closed) in [
        (20, HostState::Closed, "2026-12-15T09:00:00Z"),
        (21, HostState::Merged, "2026-12-17T09:00:00Z"),
        (22, HostState::Closed, "2026-12-01T09:00:00Z"),
        (23, HostState::Closed, "2026-12-16T09:00:00Z"),
    ] {
        let mut i = item("acme/site", n, "Ação antiga", state, closed);
        i.closed_at = Some(t(closed));
        items.push(i);
    }
    items.push(item(
        "acme/outro",
        1,
        "Não é só isso",
        HostState::Open,
        "2026-12-19T10:00:00Z",
    ));
    block_on(s.put_host_items(&items)).unwrap();
    let since = t("2026-12-10T00:00:00Z");
    let sum = block_on(s.host_summary(&repo("acme/site"), since, 3, 2)).unwrap();
    let numbers = |v: &[HostItem]| v.iter().map(|i| i.at.number).collect::<Vec<_>>();
    assert_eq!(numbers(&sum.open), [7, 6, 5]);
    assert_eq!((sum.issues, sum.prs), (5, 2));
    assert_eq!(numbers(&sum.closed), [21, 23]);
    assert_eq!(sum.closed_n, 3, "#22 closed before the instant");
    let none = block_on(s.host_summary(&repo("acme/site"), since, 0, 0)).unwrap();
    assert!(none.open.is_empty() && none.closed.is_empty());
    assert_eq!((none.issues, none.prs, none.closed_n), (5, 2, 3));
    let all = block_on(s.host_summary(&repo("acme/site"), since, 100, 100)).unwrap();
    let open: Vec<HostItem> = block_on(s.host_items(&repo("acme/site")))
        .unwrap()
        .into_iter()
        .filter(|i| i.state == HostState::Open)
        .collect();
    assert_eq!(all.open, open);
    let empty = block_on(s.host_summary(&repo("acme/nada"), since, 3, 3)).unwrap();
    assert_eq!(empty, Default::default());
}

fn the_last_account_written_reads_the_repository<R: Repos + Store>(s: R) {
    let (site, api) = (repo("acme/site"), repo("acme/api"));
    let account = |r| block_on(s.repo_account(r)).unwrap();
    assert_eq!(account(&site), None, "the active one until someone chooses");
    // The instant does not decide: the last row recorded does.
    for (login, day) in [(Some("maria"), 3), (Some("joao-coop"), 1)] {
        let when = at() + chrono::Duration::days(day);
        block_on(s.set_repo_account(&site, login, when)).unwrap();
        assert_eq!(account(&site).as_deref(), login);
    }
    assert_eq!(account(&api), None, "each repository has its own");
    block_on(s.set_repo_account(&site, None, at())).unwrap();
    assert_eq!(account(&site), None, "back to the active one");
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
