//! A whole scenario through the use cases, over an on-disk SqliteStore and over the MemStore:
//! merge, move and edit an item, undo and redo, an answered question with a complement, search and purge.

use ibid_core::ids::DeviceId;
use ibid_core::model::{EntityKind, MessageState};
use ibid_core::ports::{Clock, Repos, Store, StoreError};
use ibid_core::project_view::load_project;
use ibid_core::testing::{FakeStructurer, FixedClock, MemStore};
use ibid_core::usecases::{
    StructureOutcome, answer, capture, create_project, edit_claim, inbox_id, inbox_or_new, merge,
    move_claim, purge, redo_message, retract_item, search, structure_next, undo_message,
};
use ibid_store_sqlite::SqliteStore;
use pollster::block_on;

const POSTGRES: &str = r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: Postgres","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;
const ASKS: &str = r#"{"claims":[{"label":"c1","kind":"fact","text":"A reunião mudou de dia","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false},{"label":"c2","kind":"task","text":"Remarcar a apresentação","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":true}],"relations":[],"question":{"text":"Qual apresentação você quer remarcar?","options":["Migração do banco","Revisão de ação"]}}"#;
const COMPLETED: &str = r#"{"claims":[{"label":"c1","kind":"task","text":"Remarcar a apresentação da migração do banco","entities":[{"kind":"project","name":"notas"}],"due":"2026-12-25","needs_answer":false}],"relations":[],"question":null}"#;

fn texts(v: &[ibid_core::model::Claim]) -> Vec<&str> {
    v.iter().map(|c| c.text.as_str()).collect()
}

fn scenario<S: Store + Repos>(s: &S) {
    block_on(async {
        let clock = FixedClock::at("2026-12-18T14:00:00Z");
        let model = FakeStructurer::replying(vec![Ok(POSTGRES), Ok(ASKS), Ok(COMPLETED)]);
        let notas = create_project(s, &clock, "notas").await.unwrap();
        let ibid = create_project(s, &clock, "ibid").await.unwrap();
        let api = create_project(s, &clock, "api").await.unwrap();

        // Merge: "ibid" becomes "notas".
        merge(s, &clock, ibid, notas).await.unwrap();
        let found = s.entity_by_name(EntityKind::Project, "IBID").await.unwrap();
        assert_eq!(found.map(|e| e.id), Some(notas));

        // A decision in #ibid lands in notas.
        clock.advance(60);
        let m1 = capture(s, &clock, "banco do #ibid: postgres", vec![])
            .await
            .unwrap();
        let StructureOutcome::Stored { claims, .. } =
            structure_next(s, &model, &clock).await.unwrap()
        else {
            panic!("expected items");
        };
        assert_eq!(s.message_state(m1).await, Ok(MessageState::Structured));
        assert_eq!(
            texts(&load_project(s, notas).await.unwrap().decisions),
            ["Banco: Postgres"]
        );

        // Move to api.
        clock.advance(60);
        move_claim(s, &clock, claims[0], ibid, api).await.unwrap();
        assert!(load_project(s, notas).await.unwrap().decisions.is_empty());
        assert_eq!(
            texts(&load_project(s, api).await.unwrap().decisions),
            ["Banco: Postgres"]
        );

        // Edit the moved copy's text by hand: the new text is current and found once; undoing the
        // edit brings the old text back.
        clock.advance(60);
        let copy = load_project(s, api).await.unwrap().decisions[0].id;
        let edited = edit_claim(s, &clock, copy, " Banco: Postgres 16 ")
            .await
            .unwrap();
        assert_eq!(
            texts(&load_project(s, api).await.unwrap().decisions),
            ["Banco: Postgres 16"]
        );
        let all = search(s, "banco postgres", true, 10).await.unwrap();
        assert_eq!(
            all.iter().map(|h| h.claim.id).collect::<Vec<_>>(),
            [edited],
            "the original, the moved copy and the edited copy are one item"
        );
        clock.advance(60);
        retract_item(s, &clock, edited).await.unwrap();
        assert_eq!(
            texts(&load_project(s, api).await.unwrap().decisions),
            ["Banco: Postgres"]
        );

        // Question, answer and complement.
        clock.advance(60);
        let m2 = capture(
            s,
            &clock,
            "a reunião mudou, remarcar a apresentação #notas",
            vec![],
        )
        .await
        .unwrap();
        let StructureOutcome::Stored {
            question: Some(q), ..
        } = structure_next(s, &model, &clock).await.unwrap()
        else {
            panic!("expected a question");
        };
        assert_eq!(s.message_state(m2).await, Ok(MessageState::AwaitingAnswer));
        clock.advance(60);
        answer(s, &clock, q, "Migração do banco").await.unwrap();
        let outcome = structure_next(s, &model, &clock).await.unwrap();
        assert!(
            matches!(outcome, StructureOutcome::Stored { question: None, .. }),
            "{outcome:?}"
        );
        assert!(
            model.calls()[2].contains(
                "Itens pendentes desta pergunta (reescreva com a resposta):\n- [task] Remarcar a apresentação\n"
            ),
            "{}",
            model.calls()[2]
        );
        let done = "Remarcar a apresentação da migração do banco";
        assert_eq!(
            texts(&load_project(s, notas).await.unwrap().open_tasks),
            [done]
        );
        assert_eq!(s.message_state(m2).await, Ok(MessageState::Structured));

        // Undo and redo the whole note.
        clock.advance(60);
        undo_message(s, &clock, m2).await.unwrap();
        let view = load_project(s, notas).await.unwrap();
        assert!(view.open_tasks.is_empty() && view.facts.is_empty());
        clock.advance(60);
        redo_message(s, &clock, m2).await.unwrap();
        let view = load_project(s, notas).await.unwrap();
        assert_eq!(texts(&view.open_tasks), [done]);
        assert_eq!(texts(&view.facts), ["A reunião mudou de dia"]);

        // Search: all the words; the replaced pending item only shows up with `all`.
        let hit = |q, all| {
            let found = block_on(search(s, q, all, 10)).unwrap();
            found.into_iter().map(|h| h.claim.text).collect::<Vec<_>>()
        };
        assert_eq!(hit("apresentacao MIGRAÇÃO", false), [done]);
        assert_eq!(hit("postgres", false), ["Banco: Postgres"]);
        assert_eq!(hit("apresentação", true).len(), 2);

        // Purge: gone for good, including from search.
        purge(s, &clock, m2).await.unwrap();
        assert_eq!(s.message(m2).await, Err(StoreError::NotFound));
        assert!(hit("apresentação", true).is_empty());
        assert!(load_project(s, notas).await.unwrap().open_tasks.is_empty());
        assert_eq!(hit("postgres", false), ["Banco: Postgres"]);
        assert_eq!(model.calls().len(), 3);
    })
}

#[test]
fn the_scenario_runs_on_sqlite_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    scenario(&SqliteStore::open(&path).unwrap());
    // Reopened: what was left is still there.
    let s = SqliteStore::open(&path).unwrap();
    let found = block_on(search(&s, "postgres", false, 10)).unwrap();
    assert_eq!(found.len(), 1);
}

/// The way an item opens is still there after the database is opened again.
#[test]
fn the_item_opening_survives_a_reopen() {
    use ibid_core::usecases::{ItemOpening, item_opening, save_item_opening};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ibid.db");
    let clock = FixedClock::at("2026-12-18T14:00:00Z");
    let s = SqliteStore::open(&path).unwrap();
    block_on(save_item_opening(&s, &clock, ItemOpening::Page)).unwrap();
    drop(s);
    let s = SqliteStore::open(&path).unwrap();
    assert_eq!(block_on(item_opening(&s)), Ok(ItemOpening::Page));
}

#[test]
fn the_scenario_runs_on_the_mem_store() {
    let clock = FixedClock::at("2026-12-18T14:00:00Z");
    scenario(&MemStore::new(DeviceId::new(clock.now())));
}

/// Move to «Notas sem projeto» before any note lands there: the reserved project is born once,
/// with the reserved name, and the next note without a project lands in it.
fn into_the_inbox_before_it_exists<S: Store + Repos>(s: &S) {
    block_on(async {
        let clock = FixedClock::at("2026-12-18T14:00:00Z");
        let model = FakeStructurer::replying(vec![Ok(POSTGRES), Ok(LOOSE)]);
        create_project(s, &clock, "notas").await.unwrap();
        capture(s, &clock, "banco vai ser postgres #notas", vec![])
            .await
            .unwrap();
        structure_next(s, &model, &clock).await.unwrap();
        assert_eq!(
            inbox_id(s).await.unwrap(),
            None,
            "no note without a project yet"
        );
        let notas = s
            .entity_by_name(EntityKind::Project, "notas")
            .await
            .unwrap()
            .unwrap()
            .id;
        let item = s.claims_of_entity(notas).await.unwrap().remove(0);
        let inbox = inbox_or_new(s, &clock).await.unwrap();
        assert_eq!(inbox_or_new(s, &clock).await.unwrap(), inbox, "only once");
        let e = s.entity(inbox).await.unwrap().unwrap();
        assert_eq!(
            (e.kind, e.name.as_str()),
            (EntityKind::Project, ibid_core::model::INBOX_NAME)
        );
        let moved = move_claim(s, &clock, item.id, notas, inbox).await.unwrap();
        assert_eq!(s.claim(moved).await.unwrap().unwrap().entities, [inbox]);
        clock.advance(60);
        capture(s, &clock, "comprar café", vec![]).await.unwrap();
        structure_next(s, &model, &clock).await.unwrap();
        assert_eq!(
            s.claims_of_entity(inbox).await.unwrap().len(),
            2,
            "the note lands in the same one"
        );
        assert_eq!(s.entities(EntityKind::Project).await.unwrap().len(), 2);
    })
}

const LOOSE: &str = r#"{"claims":[{"label":"c1","kind":"task","text":"Comprar café","entities":[],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;

#[test]
fn into_the_inbox_before_it_exists_on_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    into_the_inbox_before_it_exists(&SqliteStore::open(&dir.path().join("ibid.db")).unwrap());
}

#[test]
fn into_the_inbox_before_it_exists_on_the_mem_store() {
    let clock = FixedClock::at("2026-12-18T14:00:00Z");
    into_the_inbox_before_it_exists(&MemStore::new(DeviceId::new(clock.now())));
}

/// The repository list says which project each already-linked repository is linked to, on both
/// stores.
fn importable_names_the_project<S: Store + Repos>(s: &S) {
    use ibid_core::testing::FakeHost;
    use ibid_core::usecases::{RepoRow, Taken, importable, link_repo};
    block_on(async {
        let clock = FixedClock::at("2026-12-18T14:00:00Z");
        let migracao = create_project(s, &clock, "migração").await.unwrap();
        let site: ibid_core::host::RepoRef = "acme/site".parse().unwrap();
        link_repo(s, &clock, migracao, &site).await.unwrap();
        let host = FakeHost::new().with_repos(vec![site.clone()]);
        assert_eq!(
            importable(s, &host, None).await.unwrap(),
            [RepoRow {
                repo: site.clone(),
                taken: Some(Taken::Linked {
                    project: migracao,
                    name: "migração".into(),
                    also: vec![],
                }),
                gone: false,
            }]
        );
        // Linked to two projects: the row names both.
        let obra = create_project(s, &clock, "obra da sede").await.unwrap();
        link_repo(s, &clock, obra, &site).await.unwrap();
        let rows = importable(s, &host, None).await.unwrap();
        let Some(Taken::Linked { name, also, .. }) = &rows[0].taken else {
            panic!("{rows:?}")
        };
        let mut all: Vec<&str> = std::iter::once(name.as_str())
            .chain(also.iter().map(String::as_str))
            .collect();
        all.sort();
        assert_eq!(all, ["migração", "obra da sede"]);
        // To link to «migração»: a linked repository that GitHub no longer lists (renamed, moved
        // or deleted) comes at the end, so it can be unchecked.
        let novo: ibid_core::host::RepoRef = "acme/site-novo".parse().unwrap();
        let host = FakeHost::new().with_repos(vec![novo.clone()]);
        assert_eq!(
            importable(s, &host, Some(migracao)).await.unwrap(),
            [
                RepoRow {
                    repo: novo,
                    taken: None,
                    gone: false,
                },
                RepoRow {
                    repo: site,
                    taken: Some(Taken::Here),
                    gone: true,
                },
            ]
        );
    })
}

#[test]
fn importable_names_the_project_on_both_stores() {
    let dir = tempfile::tempdir().unwrap();
    importable_names_the_project(&SqliteStore::open(&dir.path().join("ibid.db")).unwrap());
    let clock = FixedClock::at("2026-12-18T14:00:00Z");
    importable_names_the_project(&MemStore::new(DeviceId::new(clock.now())));
}

const SHARED: &str = r#"{"claims":[{"label":"c1","kind":"fact","text":"Água viva no lote","entities":[{"kind":"project","name":"notas"},{"kind":"project","name":"ação"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#;

/// An older database's orphan: an item of «notas» and «ação», both excluded by rows that wrote
/// no retraction. Every read takes it as gone with «ação», the last exclusion; restoring either
/// brings it back.
fn an_orphan_is_held_by_its_last_exclusion<S: Store + Repos>(s: &S) {
    use ibid_core::deleted::Deleted;
    use ibid_core::usecases::{card_of, deleted, restore_project};
    block_on(async {
        let clock = FixedClock::at("2026-12-18T14:00:00Z");
        let model = FakeStructurer::replying(vec![Ok(SHARED)]);
        let notas = create_project(s, &clock, "notas").await.unwrap();
        let acao = create_project(s, &clock, "ação").await.unwrap();
        clock.advance(60);
        let m = capture(s, &clock, "água viva #notas #ação", vec![])
            .await
            .unwrap();
        structure_next(s, &model, &clock).await.unwrap();
        for p in [notas, acao] {
            clock.advance(60);
            s.set_project_excluded(p, true, &[], clock.now())
                .await
                .unwrap();
        }
        assert!(search(s, "água viva", false, 10).await.unwrap().is_empty());
        let card = card_of(s, m).await.unwrap().unwrap();
        assert!(card.left_with_project && !card.undone);
        let counts: Vec<(String, usize)> = deleted(s)
            .await
            .unwrap()
            .into_iter()
            .map(|d| match d {
                Deleted::Project(p) => (p.project.name, p.items),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(counts, [("ação".to_owned(), 1), ("notas".to_owned(), 0)]);
        clock.advance(60);
        restore_project(s, &clock, notas).await.unwrap();
        assert_eq!(search(s, "água viva", false, 10).await.unwrap().len(), 1);
    })
}

#[test]
fn an_orphan_is_held_by_its_last_exclusion_on_both_stores() {
    let dir = tempfile::tempdir().unwrap();
    an_orphan_is_held_by_its_last_exclusion(
        &SqliteStore::open(&dir.path().join("ibid.db")).unwrap(),
    );
    let clock = FixedClock::at("2026-12-18T14:00:00Z");
    an_orphan_is_held_by_its_last_exclusion(&MemStore::new(DeviceId::new(clock.now())));
}
