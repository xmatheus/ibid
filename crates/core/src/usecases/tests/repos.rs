use super::*;
use crate::host::{HostItemKind, HostState};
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
struct ItemTimesOut(FakeHost);

/// Lists the open ones, but the single item comes from another repository (renamed).
struct ItemRenamed(FakeHost);

impl CodeHost for ItemRenamed {
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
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
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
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

    // Reopened: goes back to the list of open ones and the warning goes away.
    let host = FakeHost::new().with_items(vec![open("acme/site#12")]);
    let report = block_on(read_host(&store, &host, &clock, None)).unwrap();
    assert!(report.closed.is_empty());
    let view = block_on(load_project(&store, notas)).unwrap();
    assert!(view.stale.is_empty());
    assert_eq!(view.host_items.len(), 1);
    assert_eq!(view.host_items[0].item, open("acme/site#12"));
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
struct ItemCancelled(FakeHost);

impl CodeHost for ItemCancelled {
    async fn repos(&self) -> Result<Vec<RepoRef>, HostError> {
        self.0.repos().await
    }
    async fn open_items(&self, repo: &RepoRef) -> Result<Vec<HostItem>, HostError> {
        self.0.open_items(repo).await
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
    use crate::usecases::{project_page, unlink_repo};
    let (store, clock) = setup();
    let notas = notas(&store);
    link(&store, &clock, notas, "acme/site");
    block_on(store.put_host_items(&[open("acme/site#12")])).unwrap();
    let items = |store: &MemStore| {
        block_on(project_page(store, notas, clock.now()))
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
