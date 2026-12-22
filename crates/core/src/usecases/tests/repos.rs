use super::*;
use crate::host::{
    ALONE_READ_CAP, CHANGED_READ_CAP, Capped, FIRST_READ_CAP, HostAccount, HostItemKind, HostState,
};
use crate::ids::RelationId;
use crate::model::{ClaimKind, RelationKind};
use crate::ports::{CodeHost, HostError};
use crate::project_view::load_project;
use crate::testing::FakeHost;

fn t(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn repo(s: &str) -> RepoRef {
    s.parse().unwrap()
}

/// `at` = "acme/site#12"; closed or merged when `closed` is Some.
fn item(at: &str, state: HostState, closed: Option<&str>) -> HostItem {
    let at: ItemRef = at.parse().unwrap();
    HostItem {
        url: format!("https://github.com/{}/issues/{}", at.repo, at.number),
        at,
        kind: HostItemKind::Issue,
        title: "Migração do banco".into(),
        state,
        updated_at: t("2026-12-18T13:00:00Z"),
        closed_at: closed.map(t),
    }
}

fn open(at: &str) -> HostItem {
    item(at, HostState::Open, None)
}

fn notas(store: &MemStore) -> EntityId {
    block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id
}

fn link(store: &MemStore, clock: &FixedClock, project: EntityId, r: &str) {
    block_on(link_repo(store, clock, project, &repo(r))).unwrap();
}

#[test]
fn import_creates_the_project_and_links() {
    let (store, clock) = setup();
    let id = block_on(import_repo(&store, &clock, &repo("acme/api-de-notas"))).unwrap();
    let project = block_on(store.entity(id)).unwrap().unwrap();
    assert_eq!(
        (project.kind, project.name.as_str()),
        (EntityKind::Project, "api-de-notas")
    );
    assert_eq!(
        block_on(store.repos_of_project(id)).unwrap(),
        [repo("acme/api-de-notas")]
    );
}

#[test]
fn import_with_a_taken_name_is_name_taken() {
    let (store, clock) = setup();
    block_on(create_project(&store, &clock, "Site")).unwrap();
    assert_eq!(
        block_on(import_repo(&store, &clock, &repo("acme/site"))),
        Err(RepoError::NameTaken)
    );
    // The reserved name does not become a project either.
    assert_eq!(
        block_on(import_repo(&store, &clock, &repo("acme/inbox"))),
        Err(RepoError::NameTaken)
    );
    assert!(block_on(store.linked_repos()).unwrap().is_empty());
}

#[test]
fn link_to_a_person_is_not_a_project() {
    let (store, clock) = setup();
    let joao = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Person,
        name: "João".into(),
    };
    block_on(store.add_entity(&joao)).unwrap();
    let site = repo("acme/site");
    for id in [joao.id, EntityId::new(clock.now())] {
        assert_eq!(
            block_on(link_repo(&store, &clock, id, &site)),
            Err(RepoError::NotAProject)
        );
        assert_eq!(
            block_on(unlink_repo(&store, &clock, id, &site)),
            Err(RepoError::NotAProject)
        );
    }
    assert!(block_on(store.linked_repos()).unwrap().is_empty());
}

#[test]
fn link_to_the_inbox_is_refused() {
    let (store, clock) = setup();
    let inbox = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: INBOX_NAME.into(),
    };
    block_on(store.add_entity(&inbox)).unwrap();
    assert_eq!(
        block_on(link_repo(&store, &clock, inbox.id, &repo("acme/migracao"))),
        Err(RepoError::Inbox)
    );
    assert!(block_on(store.linked_repos()).unwrap().is_empty());
}

#[test]
fn unlink_removes_the_link() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, notas, "acme/api-de-notas");
    block_on(unlink_repo(&store, &clock, notas, &repo("acme/site"))).unwrap();
    assert_eq!(
        block_on(store.repos_of_project(notas)).unwrap(),
        [repo("acme/api-de-notas")]
    );
}

#[test]
fn read_stores_open_items_and_reports_counts() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, notas, "acme/api-de-notas");
    let host = FakeHost::new().with_items(vec![
        open("acme/site#12"),
        open("acme/site#13"),
        item(
            "acme/site#14",
            HostState::Closed,
            Some("2026-12-18T12:00:00Z"),
        ),
        open("acme/api-de-notas#3"),
    ]);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(
        report,
        ReadReport {
            read: vec![(repo("acme/site"), 2), (repo("acme/api-de-notas"), 1)],
            closed: vec![],
            failed: vec![],
        }
    );
    assert_eq!(
        block_on(store.host_items(&repo("acme/site")))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        block_on(store.last_read(&repo("acme/api-de-notas"))).unwrap(),
        Some(clock.now())
    );
    // Only a read of open items: nothing was read one by one.
    assert_eq!(
        host.calls(),
        ["open_items acme/site", "open_items acme/api-de-notas"]
    );
}

/// Open item `acme/site#n`, updated `mins` minutes after 2026-12-18T13:00:00Z.
fn open_at(n: u64, mins: i64) -> HostItem {
    HostItem {
        updated_at: t("2026-12-18T13:00:00Z") + chrono::Duration::minutes(mins),
        ..open(&format!("acme/site#{n}"))
    }
}

fn open_count_in_cache(store: &MemStore) -> usize {
    block_on(store.host_items(&repo("acme/site")))
        .unwrap()
        .iter()
        .filter(|i| i.state == HostState::Open)
        .count()
}

#[test]
fn a_later_read_takes_only_what_changed_since_the_last_one() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    let first = FakeHost::new().with_items(vec![open("acme/site#12"), open("acme/site#13")]);
    block_on(read_host(&store, &first, &clock, None)).unwrap();
    assert_eq!(first.calls(), ["open_items acme/site"]);
    let read_at = clock.now();

    clock.advance(15 * 60);
    let closed = HostItem {
        updated_at: read_at + chrono::Duration::minutes(3),
        ..item(
            "acme/site#12",
            HostState::Closed,
            Some("2026-12-18T14:10:00Z"),
        )
    };
    let new = HostItem {
        updated_at: read_at + chrono::Duration::minutes(4),
        ..open("acme/site#20")
    };
    // #13 did not change: it stays as the first read left it.
    let later = FakeHost::new().with_items(vec![closed.clone(), open("acme/site#13"), new.clone()]);
    let report = block_on(read_host(&store, &later, &clock, None)).unwrap();
    // Five minutes before the newest change cached (GitHub's clock), earlier than the local
    // instant of the read: a clock ahead of GitHub's skips nothing.
    assert_eq!(
        later.calls(),
        ["changed_items acme/site 2026-12-18T12:55:00+00:00"]
    );
    assert_eq!(report.read, [(repo("acme/site"), 2)]);
    assert_eq!(report.closed, std::slice::from_ref(&closed));
    assert_eq!(
        block_on(store.host_items(&repo("acme/site"))).unwrap(),
        [new, closed, open("acme/site#13")]
    );
    assert_eq!(
        block_on(store.last_read(&repo("acme/site"))).unwrap(),
        Some(clock.now())
    );
}

#[test]
fn a_later_read_with_too_much_changed_falls_back_to_the_first_read() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    block_on(store.set_last_read(&repo("acme/site"), t("2026-12-18T12:00:00Z"))).unwrap();
    let items: Vec<HostItem> = (1..=CHANGED_READ_CAP as u64)
        .map(|n| open_at(n, n as i64))
        .collect();
    let host = FakeHost::new().with_items(items);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(
        host.calls(),
        [
            "changed_items acme/site 2026-12-18T11:55:00+00:00",
            "open_items acme/site",
            "open_count acme/site"
        ]
    );
    // The open list and the newest changes, here all open.
    assert_eq!(report.read, [(repo("acme/site"), CHANGED_READ_CAP)]);
}

/// The local clock runs an hour ahead of GitHub's: a closing GitHub dates ten minutes after the
/// first read is still asked for.
#[test]
fn a_local_clock_ahead_of_githubs_skips_no_change() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    // Local 14:02 is GitHub's 13:02; the newest open item changed at GitHub's 13:00.
    block_on(read_host(
        &store,
        &FakeHost::new().with_items(vec![open("acme/site#12")]),
        &clock,
        None,
    ))
    .unwrap();
    clock.advance(15 * 60);
    let closed = HostItem {
        updated_at: t("2026-12-18T13:10:00Z"),
        ..item(
            "acme/site#12",
            HostState::Closed,
            Some("2026-12-18T13:10:00Z"),
        )
    };
    let host = FakeHost::new().with_items(vec![closed.clone()]);
    block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(block_on(store.host_item(&closed.at)).unwrap(), Some(closed));
}

#[test]
fn a_cut_first_read_remembers_the_open_count_and_reads_alone_the_cached_ones_missing() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    // Open in the cache but older than the 300 listed: maybe still open, maybe closed since it
    // was cached, so it is read alone.
    block_on(store.put_host_items(&[open_at(999, -60)])).unwrap();
    let mut items: Vec<HostItem> = (1..=FIRST_READ_CAP as u64 + 1)
        .map(|n| open_at(n, n as i64))
        .collect();
    items.push(open_at(999, -60));
    let host = FakeHost::new().with_items(items);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(
        host.calls(),
        [
            "open_items acme/site",
            "open_count acme/site",
            "item acme/site#999"
        ]
    );
    assert_eq!(
        block_on(store.read_cap(&repo("acme/site"))).unwrap(),
        Some(Capped { open: Some(302) })
    );
    // The 300 most recently updated, and the older one already in the cache, still open.
    assert_eq!(report.read, [(repo("acme/site"), 301)]);
    assert_eq!(
        block_on(store.host_item(&"acme/site#1".parse().unwrap())).unwrap(),
        None
    );
}

/// The reviewer's case: a cut repository, a few weeks away, more than `CHANGED_READ_CAP` changes,
/// and a cached open item closed in the part of the changes the read could not reach.
#[test]
fn an_item_closed_while_the_read_falls_back_is_not_open_forever() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    let old = open_at(1, 0);
    block_on(read_host(
        &store,
        &FakeHost::new().with_items(vec![old]),
        &clock,
        None,
    ))
    .unwrap();
    clock.advance(30 * 24 * 3600);
    let closed = HostItem {
        updated_at: clock.now() - chrono::Duration::days(20),
        ..item(
            "acme/site#1",
            HostState::Closed,
            Some("2026-12-25T10:00:00Z"),
        )
    };
    // 600 others changed ten days ago; the 400 first are still open.
    let mut items = vec![closed.clone()];
    items.extend((2..=601u64).map(|n| {
        let at = clock.now() - chrono::Duration::days(10) + chrono::Duration::minutes(n as i64);
        match n > 401 {
            true => HostItem {
                updated_at: at,
                ..item(
                    &format!("acme/site#{n}"),
                    HostState::Closed,
                    Some("2027-01-07T10:00:00Z"),
                )
            },
            false => HostItem {
                updated_at: at,
                ..open(&format!("acme/site#{n}"))
            },
        }
    }));
    let host = FakeHost::new().with_items(items);
    block_on(read_host(&store, &host, &clock, None)).unwrap();
    clock.advance(15 * 60);
    block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(block_on(store.host_item(&closed.at)).unwrap(), Some(closed));
}

/// A fallback reads at most `ALONE_READ_CAP` cached open items alone; the others are forgotten,
/// since nothing says whether they are still open, and the read still counts as done.
#[test]
fn a_fallback_reads_a_bounded_number_alone_and_forgets_the_rest() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    let extra = ALONE_READ_CAP as u64 + 5;
    // Cached open, older than anything GitHub lists now.
    let cached: Vec<HostItem> = (1..=extra).map(|n| open_at(1000 + n, -600)).collect();
    block_on(store.put_host_items(&cached)).unwrap();
    // A note cites the oldest one: it is read alone before the others.
    let cited = &cached[0];
    block_on(store.add_entity(&Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Issue,
        name: cited.at.to_string(),
    }))
    .unwrap();
    block_on(store.set_last_read(&repo("acme/site"), t("2026-12-18T12:00:00Z"))).unwrap();
    let mut items: Vec<HostItem> = (1..=CHANGED_READ_CAP as u64)
        .map(|n| open_at(n, n as i64))
        .collect();
    items.extend(cached.iter().cloned());
    let host = FakeHost::new().with_items(items);
    block_on(read_host(&store, &host, &clock, None)).unwrap();
    let alone: Vec<String> = host
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("item "))
        .collect();
    assert_eq!(alone.len(), ALONE_READ_CAP);
    assert_eq!(alone[0], format!("item {}", cited.at));
    let held = cached
        .iter()
        .filter(|c| block_on(store.host_item(&c.at)).unwrap().is_some())
        .count();
    assert_eq!(held, ALONE_READ_CAP);
    assert_eq!(
        block_on(store.last_read(&repo("acme/site"))).unwrap(),
        Some(clock.now())
    );
}

#[test]
fn exactly_the_cap_open_is_not_a_cut_read() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    block_on(store.put_host_items(&[open_at(999, -60)])).unwrap();
    let items: Vec<HostItem> = (1..=FIRST_READ_CAP as u64)
        .map(|n| open_at(n, n as i64))
        .collect();
    let host = FakeHost::new().with_items(items);
    block_on(read_host(&store, &host, &clock, None)).unwrap();
    // The list was whole: the cached one missing from it is read alone (gone: closed now).
    assert_eq!(
        host.calls(),
        [
            "open_items acme/site",
            "open_count acme/site",
            "item acme/site#999"
        ]
    );
    assert_eq!(block_on(store.read_cap(&repo("acme/site"))).unwrap(), None);
    assert_eq!(open_count_in_cache(&store), FIRST_READ_CAP);
}

/// Reads like `FakeHost`, but the open count cannot be read.
#[derive(Clone)]
struct CountFails(FakeHost);

impl CodeHost for CountFails {
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError> {
        self.0.accounts().await
    }
    fn account(&self) -> Option<&str> {
        self.0.account()
    }
    fn as_account(&self, login: Option<&str>) -> Self {
        Self(self.0.as_account(login))
    }
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
    }
    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        self.0.changed_items(repo, since).await
    }
    async fn open_count(&self, _: &RepoRef) -> Result<u64, HostError> {
        Err(HostError::Timeout)
    }
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        self.0.item(at).await
    }
}

#[test]
fn a_cut_repository_recounts_on_later_reads_until_the_cache_has_them_all() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    let mut items: Vec<HostItem> = (1..=FIRST_READ_CAP as u64 + 2)
        .map(|n| open_at(n, n as i64))
        .collect();
    let host = CountFails(FakeHost::new().with_items(items.clone()));
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    // The count failed: the read still counts, the cut has no number.
    assert!(report.failed.is_empty());
    assert_eq!(
        block_on(store.read_cap(&repo("acme/site"))).unwrap(),
        Some(Capped { open: None })
    );

    // The two oldest closed: GitHub now has 300 open, all in the cache.
    clock.advance(15 * 60);
    for (i, n) in [(0, 1), (1, 2)] {
        items[i] = HostItem {
            updated_at: clock.now(),
            ..item(
                &format!("acme/site#{n}"),
                HostState::Closed,
                Some("2026-12-18T14:30:00Z"),
            )
        };
    }
    let host = FakeHost::new().with_items(items);
    block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(host.calls()[1], "open_count acme/site");
    assert_eq!(block_on(store.read_cap(&repo("acme/site"))).unwrap(), None);
    assert_eq!(open_count_in_cache(&store), FIRST_READ_CAP);
}

#[test]
fn an_item_that_left_the_open_list_is_read_alone() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    block_on(store.put_host_items(&[open("acme/site#12"), open("acme/site#13")])).unwrap();
    let closed = item(
        "acme/site#12",
        HostState::Closed,
        Some("2026-12-18T14:00:00Z"),
    );
    let host = FakeHost::new().with_items(vec![closed.clone(), open("acme/site#13")]);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(host.calls(), ["open_items acme/site", "item acme/site#12"]);
    assert_eq!(
        block_on(store.host_item(&closed.at)).unwrap(),
        Some(closed.clone())
    );
    assert_eq!(report.closed, [closed]);
    assert_eq!(report.read, [(repo("acme/site"), 1)]);
}

#[test]
fn an_item_gone_from_the_repo_is_closed_now() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    // Transferred or deleted: `item` returns NotFound.
    let host = FakeHost::new();
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    let gone = HostItem {
        state: HostState::Closed,
        closed_at: Some(clock.now()),
        ..open("acme/site#12")
    };
    assert_eq!(report.closed, std::slice::from_ref(&gone));
    assert_eq!(block_on(store.host_item(&gone.at)).unwrap(), Some(gone));
}

/// Lists the open ones, but fails when reading a single item.
#[derive(Clone)]
struct ItemTimesOut(FakeHost);

/// Lists the open ones, but the single item comes from another repository (renamed).
#[derive(Clone)]
struct ItemRenamed(FakeHost);

impl CodeHost for ItemRenamed {
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError> {
        self.0.accounts().await
    }
    fn account(&self) -> Option<&str> {
        self.0.account()
    }
    fn as_account(&self, login: Option<&str>) -> Self {
        Self(self.0.as_account(login))
    }
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
    }
    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        self.0.changed_items(repo, since).await
    }
    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError> {
        self.0.open_count(repo).await
    }
    async fn item(&self, _: &ItemRef) -> Result<HostItem, HostError> {
        Err(HostError::Renamed {
            now: "acme/site-novo".into(),
        })
    }
}

#[test]
fn a_renamed_answer_for_one_item_fails_the_repo_and_closes_nothing() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    let host = ItemRenamed(FakeHost::new().with_items(vec![open("acme/site#13")]));
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(
        report.failed,
        [(
            repo("acme/site"),
            HostError::Renamed {
                now: "acme/site-novo".into()
            }
        )]
    );
    assert!(report.read.is_empty() && report.closed.is_empty());
    assert_eq!(
        block_on(store.host_items(&repo("acme/site"))).unwrap(),
        [open("acme/site#12")]
    );
}

impl CodeHost for ItemTimesOut {
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError> {
        self.0.accounts().await
    }
    fn account(&self) -> Option<&str> {
        self.0.account()
    }
    fn as_account(&self, login: Option<&str>) -> Self {
        Self(self.0.as_account(login))
    }
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
    }
    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        self.0.changed_items(repo, since).await
    }
    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError> {
        self.0.open_count(repo).await
    }
    async fn item(&self, _: &ItemRef) -> Result<HostItem, HostError> {
        Err(HostError::Timeout)
    }
}

#[test]
fn a_failing_item_read_keeps_the_repo_as_it_was() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    let host = ItemTimesOut(FakeHost::new().with_items(vec![open("acme/site#13")]));
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(report.failed, [(repo("acme/site"), HostError::Timeout)]);
    assert!(report.read.is_empty() && report.closed.is_empty());
    assert_eq!(
        block_on(store.host_items(&repo("acme/site"))).unwrap(),
        [open("acme/site#12")]
    );
    assert_eq!(block_on(store.last_read(&repo("acme/site"))).unwrap(), None);
}

#[test]
fn a_failing_repo_does_not_stop_the_others() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, notas, "acme/api-de-notas");
    let before = t("2026-12-18T10:00:00Z");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    block_on(store.set_last_read(&repo("acme/site"), before)).unwrap();
    let host = FakeHost::new()
        .with_items(vec![open("acme/api-de-notas#3")])
        .failing(repo("acme/site"), HostError::NotFound);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(report.failed, [(repo("acme/site"), HostError::NotFound)]);
    assert_eq!(report.read, [(repo("acme/api-de-notas"), 1)]);
    assert_eq!(
        block_on(store.host_items(&repo("acme/site"))).unwrap(),
        [open("acme/site#12")]
    );
    assert_eq!(
        block_on(store.last_read(&repo("acme/site"))).unwrap(),
        Some(before)
    );
    assert_eq!(
        block_on(store.last_read(&repo("acme/api-de-notas"))).unwrap(),
        Some(clock.now())
    );
}

#[test]
fn host_unavailable_fails_every_repo_and_changes_nothing() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, notas, "acme/api-de-notas");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    let host = FakeHost::new().unavailable();
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(
        report,
        ReadReport {
            read: vec![],
            closed: vec![],
            failed: vec![
                (repo("acme/site"), HostError::Unavailable),
                (repo("acme/api-de-notas"), HostError::Unavailable),
            ],
        }
    );
    assert_eq!(
        block_on(store.host_items(&repo("acme/site"))).unwrap(),
        [open("acme/site#12")]
    );
    for r in ["acme/site", "acme/api-de-notas"] {
        assert_eq!(block_on(store.last_read(&repo(r))).unwrap(), None);
    }
}

#[test]
fn read_of_one_project_touches_only_its_repos() {
    let (store, clock) = setup();
    let notas = notas(&store);
    let api = block_on(create_project(&store, &clock, "api")).unwrap();
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, api, "acme/api-de-notas");
    let host = FakeHost::new().with_items(vec![open("acme/site#12"), open("acme/api-de-notas#3")]);
    let report = block_on(read_host(&store, &host, &clock, Some(notas))).unwrap();
    assert_eq!(host.calls(), ["open_items acme/site"]);
    assert_eq!(report.read, [(repo("acme/site"), 1)]);
    assert!(
        block_on(store.host_items(&repo("acme/api-de-notas")))
            .unwrap()
            .is_empty()
    );
}

/// Saves a message with a project item citing the given entities, created at `at`.
fn claim_at(
    store: &MemStore,
    project: EntityId,
    cites: &[EntityId],
    text: &str,
    at: &str,
) -> Claim {
    let at = t(at);
    let msg = Message {
        id: MessageId::new(at),
        device: store.device(),
        text: text.into(),
        sent_at: at,
        attachments: vec![],
    };
    block_on(store.add_message(&msg, &[])).unwrap();
    let claim = Claim {
        id: ClaimId::new(at),
        device: store.device(),
        message: msg.id,
        kind: ClaimKind::Fact,
        text: text.into(),
        entities: [&[project][..], cites].concat(),
        created_at: at,
        due: None,
        author: Author::User,
        pending_on: None,
    };
    block_on(store.commit_batch(&StructureBatch {
        message: msg.id,
        claims: vec![claim.clone()],
        new_entities: vec![],
        relations: vec![],
        question: None,
        retractions: vec![],
        answers: None,
        next: MessageState::Structured,
        at,
    }))
    .unwrap();
    claim
}

#[test]
fn a_superseded_claim_is_never_stale() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    let issue = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Issue,
        name: "Acme/Site#12".into(),
    };
    block_on(store.add_entity(&issue)).unwrap();
    // #12 closed at 3 pm; #13 is still open.
    let closed = item(
        "acme/site#12",
        HostState::Closed,
        Some("2026-12-18T15:00:00Z"),
    );
    block_on(store.put_host_items(&[closed.clone(), open("acme/site#13")])).unwrap();

    let old = claim_at(
        &store,
        notas,
        &[issue.id],
        "A migração depende da #12",
        "2026-12-18T14:00:00Z",
    );
    let kept = claim_at(
        &store,
        notas,
        &[issue.id],
        "Ação: revisar a #12",
        "2026-12-18T14:10:00Z",
    );
    // `old` is replaced by an item created after the closing.
    let at = t("2026-12-18T15:30:00Z");
    let msg = Message {
        id: MessageId::new(at),
        device: store.device(),
        text: "A migração não é só a #12".into(),
        sent_at: at,
        attachments: vec![],
    };
    block_on(store.add_message(&msg, &[])).unwrap();
    let new = Claim {
        id: ClaimId::new(at),
        message: msg.id,
        text: msg.text.clone(),
        created_at: at,
        ..old.clone()
    };
    block_on(store.supersede_claim(
        &new,
        &Relation {
            id: RelationId::new(at),
            kind: RelationKind::Supersedes,
            from: new.id,
            to: old.id,
            message: msg.id,
            created_at: at,
        },
    ))
    .unwrap();

    let view = block_on(load_project(&store, notas)).unwrap();
    assert_eq!(view.stale, [(kept.id, closed)]);
    let open_refs: Vec<String> = view
        .host_items
        .iter()
        .map(|v| v.item.at.to_string())
        .collect();
    assert_eq!(open_refs, ["acme/site#13"]);
    assert!(view.host_items[0].citing.is_empty());
}

#[test]
fn a_reopened_item_loses_the_warning() {
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    let issue = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Issue,
        name: "acme/site#12".into(),
    };
    block_on(store.add_entity(&issue)).unwrap();
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    let claim = claim_at(
        &store,
        notas,
        &[issue.id],
        "A migração depende da #12",
        "2026-12-18T14:00:00Z",
    );

    let closed = item(
        "acme/site#12",
        HostState::Closed,
        Some("2026-12-18T15:00:00Z"),
    );
    let host = FakeHost::new().with_items(vec![closed.clone()]);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(report.closed, std::slice::from_ref(&closed));
    let view = block_on(load_project(&store, notas)).unwrap();
    assert_eq!(view.stale, [(claim.id, closed)]);

    // Reopened (which updates it): goes back to the list of open ones and the warning goes away.
    clock.advance(3600);
    let reopened = HostItem {
        updated_at: clock.now(),
        ..open("acme/site#12")
    };
    let host = FakeHost::new().with_items(vec![reopened.clone()]);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert!(report.closed.is_empty());
    let view = block_on(load_project(&store, notas)).unwrap();
    assert!(view.stale.is_empty());
    assert_eq!(view.host_items.len(), 1);
    assert_eq!(view.host_items[0].item, reopened);
    assert_eq!(view.host_items[0].citing, [claim]);
}

#[test]
fn importable_says_why_each_row_is_taken() {
    use crate::usecases::{RepoRow, Taken, importable};
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    let host = FakeHost::new().with_repos(vec![
        repo("acme/site"),
        repo("cooperativa/Notas"),
        repo("acme/agua-viva"),
        repo("acme/inbox"),
    ]);
    let rows = block_on(importable(&store, &host, None)).unwrap();
    let row = |r: &str, taken| RepoRow {
        repo: repo(r),
        taken,
        gone: false,
    };
    let named = Taken::Name {
        project: notas,
        name: "notas".into(),
    };
    assert_eq!(
        rows,
        [
            row(
                "acme/site",
                Some(Taken::Linked {
                    project: notas,
                    name: "notas".into(),
                    also: vec![],
                })
            ),
            row("cooperativa/Notas", Some(named.clone())),
            row("acme/agua-viva", None),
            row("acme/inbox", Some(Taken::Reserved)),
        ]
    );
    // For linking to «notas»: the one already linked to it is `Here`; the one with the same name
    // still says which.
    // Linked to another project: says which.
    let rows = block_on(importable(&store, &host, Some(notas))).unwrap();
    assert_eq!(rows[0], row("acme/site", Some(Taken::Here)));
    assert_eq!(rows[1], row("cooperativa/Notas", Some(named)));
    let api = block_on(crate::usecases::create_project(&store, &clock, "api")).unwrap();
    let rows = block_on(importable(&store, &host, Some(api))).unwrap();
    assert_eq!(
        rows[0],
        row(
            "acme/site",
            Some(Taken::Linked {
                project: notas,
                name: "notas".into(),
                also: vec![],
            })
        )
    );
    let down = FakeHost::new().unavailable();
    assert_eq!(
        block_on(importable(&store, &down, None)),
        Err(crate::usecases::ListError::Host(
            HostError::Unavailable,
            vec![]
        ))
    );
}

#[test]
fn import_and_read_creates_nothing_when_the_first_read_fails() {
    use crate::usecases::{ImportError, import_and_read};
    let (store, clock) = setup();
    let host = FakeHost::new().failing(repo("acme/sitee"), HostError::NotFound);
    assert_eq!(
        block_on(import_and_read(&store, &host, &clock, &repo("acme/sitee"))),
        Err(ImportError::Read(HostError::NotFound))
    );
    assert_eq!(
        block_on(store.entity_by_name(EntityKind::Project, "sitee")),
        Ok(None)
    );
    assert_eq!(block_on(store.linked_repos()), Ok(vec![]));
}

#[test]
fn import_and_read_with_a_taken_name_calls_nothing() {
    use crate::usecases::{ImportError, import_and_read};
    let (store, clock) = setup();
    let host = FakeHost::new();
    assert_eq!(
        block_on(import_and_read(&store, &host, &clock, &repo("acme/Notas"))),
        Err(ImportError::NameTaken)
    );
    assert_eq!(
        block_on(import_and_read(&store, &host, &clock, &repo("acme/inbox"))),
        Err(ImportError::NameTaken)
    );
    assert_eq!(host.calls(), Vec::<String>::new());
}

#[test]
fn import_and_read_returns_the_report_of_the_second_read() {
    use crate::usecases::import_and_read;
    let (store, clock) = setup();
    let host = FakeHost::new().with_items(vec![open("acme/site#12"), open("acme/site#15")]);
    let (id, report) =
        block_on(import_and_read(&store, &host, &clock, &repo("acme/site"))).unwrap();
    assert_eq!(report.read, [(repo("acme/site"), 2)]);
    assert_eq!(
        host.calls(),
        ["open_items acme/site", "open_items acme/site"],
        "one read before creating, another after"
    );
    assert_eq!(
        block_on(store.repos_of_project(id)),
        Ok(vec![repo("acme/site")])
    );
    assert_eq!(
        block_on(store.host_items(&repo("acme/site")))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        block_on(store.last_read(&repo("acme/site"))),
        Ok(Some(clock.now()))
    );
}

#[test]
fn link_and_read_needs_a_project() {
    use crate::usecases::{ImportError, link_and_read};
    let (store, clock) = setup();
    let host = FakeHost::new().with_items(vec![open("acme/site#12")]);
    let ghost = EntityId::new(clock.now());
    assert_eq!(
        block_on(link_and_read(
            &store,
            &host,
            &clock,
            ghost,
            &repo("acme/site")
        )),
        Err(ImportError::Repo(RepoError::NotAProject))
    );
    assert_eq!(host.calls(), Vec::<String>::new());
    let report = block_on(link_and_read(
        &store,
        &host,
        &clock,
        notas(&store),
        &repo("acme/site"),
    ))
    .unwrap();
    assert_eq!(report.read, [(repo("acme/site"), 1)]);
}

#[test]
fn a_read_cut_at_the_first_repository_calls_nothing_more() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    link(&store, &clock, notas(&store), "acme/api-de-notas");
    let host = FakeHost::new().failing(repo("acme/site"), HostError::Cancelled);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(host.calls(), ["open_items acme/site"]);
    assert_eq!(report.failed, [(repo("acme/site"), HostError::Cancelled)]);
    assert!(report.read.is_empty());
    assert_eq!(block_on(store.last_read(&repo("acme/site"))).unwrap(), None);
}

/// Lists the open ones, but the read of a single item is cut off (the window closing).
#[derive(Clone)]
struct ItemCancelled(FakeHost);

impl CodeHost for ItemCancelled {
    async fn accounts(&self) -> Result<Vec<HostAccount>, HostError> {
        self.0.accounts().await
    }
    fn account(&self) -> Option<&str> {
        self.0.account()
    }
    fn as_account(&self, login: Option<&str>) -> Self {
        Self(self.0.as_account(login))
    }
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
    }
    async fn changed_items(
        &self,
        repo: &RepoRef,
        since: DateTime<Utc>,
    ) -> Result<Vec<HostItem>, HostError> {
        self.0.changed_items(repo, since).await
    }
    async fn open_count(&self, repo: &RepoRef) -> Result<u64, HostError> {
        self.0.open_count(repo).await
    }
    async fn item(&self, at: &ItemRef) -> Result<HostItem, HostError> {
        let _ = self.0.item(at).await;
        Err(HostError::Cancelled)
    }
}

#[test]
fn a_read_cut_while_reading_one_item_calls_nothing_more() {
    let (store, clock) = setup();
    link(&store, &clock, notas(&store), "acme/site");
    link(&store, &clock, notas(&store), "acme/api-de-notas");
    block_on(store.put_host_items(&[open("acme/site#12"), open("acme/site#14")])).unwrap();
    let host = ItemCancelled(FakeHost::new());
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert_eq!(
        host.0.calls(),
        ["open_items acme/site", "item acme/site#14"]
    );
    assert_eq!(report.failed, [(repo("acme/site"), HostError::Cancelled)]);
    assert_eq!(block_on(store.last_read(&repo("acme/site"))).unwrap(), None);
}

#[test]
fn unlinking_keeps_the_cache_and_linking_again_shows_it_at_once() {
    use crate::project_page::PageWant;
    use crate::usecases::{project_page, unlink_repo};
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    let items = |store: &MemStore| {
        block_on(project_page(
            store,
            notas,
            clock.now(),
            &PageWant::default(),
        ))
        .unwrap()
        .unwrap()
        .host_items
        .len()
    };
    assert_eq!(items(&store), 1);
    block_on(unlink_repo(&store, &clock, notas, &repo("acme/site"))).unwrap();
    assert_eq!(items(&store), 0, "unlinked: the page does not show it");
    // Linked again, with no read at all: what was already read comes back.
    link(&store, &clock, notas, "acme/site");
    assert_eq!(items(&store), 1);
}

/// GitHub did not list the repositories: the ones already linked to the request's project still
/// come, so they can be unlinked without GitHub answering.
#[test]
fn importable_without_github_still_returns_the_projects_linked_repositories() {
    use crate::usecases::{ListError, RepoRow, Taken, importable};
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    link(&store, &clock, notas, "acme/agua-viva");
    let down = FakeHost::new().unavailable();
    let here = |r: &str| RepoRow {
        repo: repo(r),
        taken: Some(Taken::Here),
        gone: false,
    };
    let Err(ListError::Host(e, rows)) = block_on(importable(&store, &down, Some(notas))) else {
        panic!("expected a host error");
    };
    assert_eq!(e, HostError::Unavailable);
    let mut rows = rows;
    rows.sort_by_key(|r| r.repo.to_string());
    assert_eq!(rows, [here("acme/agua-viva"), here("acme/site")]);
    // Creating projects: nothing to unlink, so no rows.
    assert_eq!(
        block_on(importable(&store, &down, None)),
        Err(ListError::Host(HostError::Unavailable, vec![]))
    );
}

/// The link row is written and then the database fails during the read: the answer says the link
/// is done and the read is not, never «not linked».
#[test]
fn link_and_read_says_linked_when_only_the_read_fails_in_the_database() {
    use crate::usecases::{ImportError, link_and_read};
    let (store, clock) = setup();
    let notas = notas(&store);
    let failing = SpyStore::over(store);
    failing
        .host_writes_fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let host = FakeHost::new().with_items(vec![open("acme/site#12")]);
    assert_eq!(
        block_on(link_and_read(
            &failing,
            &host,
            &clock,
            notas,
            &repo("acme/site")
        )),
        Err(ImportError::LinkedNotRead(StoreError::Backend(
            "down".into()
        )))
    );
    assert_eq!(
        block_on(failing.repos_of_project(notas)),
        Ok(vec![repo("acme/site")])
    );
}

/// The project is created and linked, and then the database fails during the read: the answer
/// carries the new project, never «not created».
#[test]
fn import_and_read_says_created_when_only_the_read_fails_in_the_database() {
    use crate::usecases::{ImportError, import_and_read};
    let (store, clock) = setup();
    let failing = SpyStore::over(store);
    failing
        .host_writes_fail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let host = FakeHost::new().with_items(vec![open("acme/agua-viva#12")]);
    let Err(ImportError::CreatedNotRead(id, e)) = block_on(import_and_read(
        &failing,
        &host,
        &clock,
        &repo("acme/agua-viva"),
    )) else {
        panic!("expected CreatedNotRead");
    };
    assert_eq!(e, StoreError::Backend("down".into()));
    let made = block_on(failing.entity_by_name(EntityKind::Project, "agua-viva"))
        .unwrap()
        .unwrap();
    assert_eq!(made.id, id);
    assert_eq!(
        block_on(failing.repos_of_project(id)),
        Ok(vec![repo("acme/agua-viva")])
    );
}

/// A repository linked to the project but missing from GitHub's list (renamed, moved or deleted)
/// comes last, marked `gone`, only when linking to that project; creating projects never shows it.
#[test]
fn a_linked_repository_outside_githubs_list_is_gone_only_in_link_mode() {
    use crate::usecases::{RepoRow, Taken, importable};
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site-antigo");
    let host = FakeHost::new().with_repos(vec![repo("acme/agua-viva")]);
    let rows = block_on(importable(&store, &host, Some(notas))).unwrap();
    assert_eq!(
        rows,
        [
            RepoRow {
                repo: repo("acme/agua-viva"),
                taken: None,
                gone: false,
            },
            RepoRow {
                repo: repo("acme/site-antigo"),
                taken: Some(Taken::Here),
                gone: true,
            },
        ]
    );
    let rows = block_on(importable(&store, &host, None)).unwrap();
    assert!(rows.iter().all(|r| !r.gone), "{rows:?}");
    assert_eq!(rows.len(), 1);
}

/// Two accounts, each seeing its own repository: each one is read with the account it was linked
/// with, whichever is active, and one that left `gh` says so instead of «not found».
#[test]
fn each_repository_is_read_with_the_account_it_was_linked_with() {
    use crate::usecases::{import_and_read, importable, link_and_read};
    let (store, clock) = setup();
    let (site, folha) = (repo("acme/site"), repo("coop/folha"));
    let host = FakeHost::new()
        .with_account("maria", vec![site.clone()])
        .with_account("joao-coop", vec![folha.clone()])
        .with_items(vec![open("acme/site#12"), open("coop/folha#3")]);
    let joao = host.as_account(Some("joao-coop"));
    let listed = |h: &FakeHost| {
        let rows = block_on(importable(&store, h, None)).unwrap();
        rows.into_iter().map(|r| r.repo).collect::<Vec<_>>()
    };
    assert_eq!(listed(&host), std::slice::from_ref(&site));
    assert_eq!(listed(&joao), std::slice::from_ref(&folha));

    let (id, _) = block_on(import_and_read(&store, &host, &clock, &site)).unwrap();
    let report = block_on(link_and_read(&store, &joao, &clock, id, &folha)).unwrap();
    assert_eq!(report.failed, [], "both read in the same pass");
    assert_eq!(block_on(store.repo_account(&site)).unwrap(), None);
    let of_folha = block_on(store.repo_account(&folha)).unwrap();
    assert_eq!(of_folha.as_deref(), Some("joao-coop"));
    // A cited item goes through the same account.
    let missing = block_on(read_items(
        &store,
        &host,
        &["coop/folha#3".parse().unwrap()],
    ))
    .unwrap();
    assert_eq!(missing, []);
    assert_eq!(host.calls().last().unwrap(), "item coop/folha#3 @joao-coop");

    let alone = FakeHost::new().with_account("maria", vec![site.clone()]);
    let report = block_on(read_host(&store, &alone, &clock, None)).unwrap();
    assert_eq!(report.read.len(), 1);
    let gone = HostError::NoAccount("joao-coop".into());
    assert_eq!(report.failed, [(folha, gone)]);
}
