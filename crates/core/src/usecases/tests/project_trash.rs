//! «Excluir projeto» crossed with merges, single deletions, undo and redo, items shared with other
//! projects and what an excluded project refuses.

use super::pages::{note, one};
use super::*;
use crate::deleted::Deleted;
use crate::host::RepoRef;
use crate::model::{ClaimKind, ProjectColor};
use crate::usecases::{
    ColorError, ItemError, MergeError, NameError, ProjectTrashError, RepoError, UndoError, card_of,
    create_project, delete_item, delete_project, deleted, item_lines, link_repo, merge, move_claim,
    redo_message, rename_and_restore_project, rename_project, restore_item, restore_project,
    set_project_color, shared_with_live_projects,
};

fn notas(store: &MemStore) -> EntityId {
    block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id
}

fn by_name(store: &MemStore, name: &str) -> Option<EntityId> {
    block_on(store.entity_by_name(EntityKind::Project, name))
        .unwrap()
        .map(|e| e.id)
}

fn st(store: &MemStore, id: ClaimId) -> Standing {
    let c = block_on(store.claim(id)).unwrap().unwrap();
    block_on(crate::usecases::standings(store, &[c])).unwrap()[&id]
}

fn rows(store: &MemStore) -> Vec<String> {
    block_on(deleted(store))
        .unwrap()
        .into_iter()
        .map(|d| match d {
            Deleted::Note(n) => format!("nota:{}", n.message.text),
            Deleted::Item(i) => format!("item:{}", i.line.claim.text),
            Deleted::Project(p) => format!("projeto:{}", p.project.name),
        })
        .collect()
}

#[test]
fn restoring_is_refused_when_a_merged_name_now_answers_for_another_project() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let ibid = block_on(create_project(&store, &clock, "ibid")).unwrap();
    block_on(merge(&store, &clock, ibid, n)).unwrap();
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    clock.advance(60);
    let fresh = block_on(create_project(&store, &clock, "ibid")).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(restore_project(&store, &clock, n)),
        Err(ProjectTrashError::Taken {
            name: "ibid".into(),
            own: false
        }),
        "an absorbed name: renaming this project cannot fix it"
    );
    assert_eq!(by_name(&store, "ibid"), Some(fresh));
}

#[test]
fn restoring_a_project_twice_is_not_excluded_not_taken() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    clock.advance(60);
    block_on(restore_project(&store, &clock, n)).unwrap();
    assert_eq!(
        block_on(restore_project(&store, &clock, n)),
        Err(ProjectTrashError::NotExcluded)
    );
}

/// X and Y in «notas»; the person deletes Y, then excludes «notas».
fn deleted_then_excluded() -> (MemStore, FixedClock, EntityId, Vec<Claim>) {
    let (store, clock) = setup();
    let n = notas(&store);
    let items = note(
        &store,
        &clock,
        &[
            (ClaimKind::Task, "Revisar a migração", &[n], None),
            (ClaimKind::Idea, "Ação em lote não é só", &[n], None),
        ],
        None,
    );
    clock.advance(60);
    block_on(delete_item(&store, &clock, items[1].id)).unwrap();
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    (store, clock, n, items)
}

#[test]
fn an_item_deleted_before_its_project_is_listed_alone_and_restores_alone() {
    let (store, clock, _, items) = deleted_then_excluded();
    let (x, y) = (items[0].id, items[1].id);
    // The item the person deleted is a single item: no note row (and so no purge of X).
    assert_eq!(
        rows(&store),
        ["projeto:notas", "item:Ação em lote não é só"]
    );
    let card = block_on(card_of(&store, items[0].message))
        .unwrap()
        .unwrap();
    assert!(!card.undone, "X left with its project, not by an undo");
    clock.advance(60);
    block_on(redo_message(&store, &clock, items[0].message)).unwrap();
    // Y is restored, but its only project is excluded: it now waits with the project, not alone.
    assert_eq!(
        (st(&store, x), st(&store, y)),
        (Standing::Retracted, Standing::Retracted)
    );
    assert_eq!(rows(&store), ["projeto:notas"]);
    match &block_on(deleted(&store)).unwrap()[..] {
        [Deleted::Project(p)] => assert_eq!(p.items, 2),
        other => panic!("{other:?}"),
    }
}

#[test]
fn restoring_the_single_item_leaves_the_project_items_with_the_project() {
    let (store, clock, n, items) = deleted_then_excluded();
    clock.advance(60);
    block_on(restore_item(&store, &clock, items[1].id)).unwrap();
    assert_eq!(st(&store, items[0].id), Standing::Retracted);
    // Never in force with no live project: it comes back with the project.
    assert_eq!(st(&store, items[1].id), Standing::Retracted);
    clock.advance(60);
    block_on(restore_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, items[0].id), Standing::Current);
    assert_eq!(st(&store, items[1].id), Standing::Current);
}

#[test]
fn a_note_emptied_by_its_project_exclusion_is_not_undone_and_does_not_come_back_alone() {
    let (store, clock) = setup();
    let n = notas(&store);
    let x = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração",
        &[n],
        None,
    );
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    let card = block_on(card_of(&store, x.message)).unwrap().unwrap();
    assert!(!card.undone, "the person did not undo the note");
    assert!(card.left_with_project);
    assert!(card.lines.is_empty());
    assert_eq!(rows(&store), ["projeto:notas"]);
    clock.advance(60);
    assert_eq!(
        block_on(redo_message(&store, &clock, x.message)),
        Err(UndoError::NothingToUndo)
    );
    assert_eq!(
        block_on(restore_item(&store, &clock, x.id)),
        Err(ItemError::NothingToUndo)
    );
    assert_eq!(st(&store, x.id), Standing::Retracted);
    clock.advance(60);
    block_on(restore_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, x.id), Standing::Current);
    let card = block_on(card_of(&store, x.message)).unwrap().unwrap();
    assert!(!card.left_with_project && card.lines.len() == 1);
}

#[test]
fn an_item_shared_with_a_live_project_stays_there_and_restore_brings_the_link_back() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let both = one(
        &store,
        &clock,
        ClaimKind::Fact,
        "Água viva",
        &[n, acao],
        None,
    );
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, both.id), Standing::Current);
    let projects = |store: &MemStore| {
        block_on(item_lines(store, std::slice::from_ref(&both))).unwrap()[0]
            .projects
            .clone()
    };
    assert_eq!(projects(&store), ["ação"]);
    // «Excluídos» counts it with the project only if it left with it.
    match &block_on(deleted(&store)).unwrap()[..] {
        [Deleted::Project(p)] => assert_eq!(p.items, 0),
        other => panic!("{other:?}"),
    }
    clock.advance(60);
    block_on(restore_project(&store, &clock, n)).unwrap();
    assert_eq!(projects(&store), ["notas", "ação"]);
}

#[test]
fn an_item_whose_projects_are_all_excluded_comes_back_with_either() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let both = one(
        &store,
        &clock,
        ClaimKind::Fact,
        "Água viva",
        &[n, acao],
        None,
    );
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    clock.advance(60);
    block_on(delete_project(&store, &clock, acao)).unwrap();
    assert_eq!(st(&store, both.id), Standing::Retracted);
    clock.advance(60);
    block_on(restore_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, both.id), Standing::Current);
    clock.advance(60);
    block_on(restore_project(&store, &clock, acao)).unwrap();
    assert_eq!(st(&store, both.id), Standing::Current);
}

#[test]
fn an_excluded_project_refuses_rename_colour_links_and_merges() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    assert_eq!(
        block_on(rename_project(&store, &clock, n, "notas antigas")),
        Err(NameError::Excluded)
    );
    assert_eq!(
        block_on(set_project_color(&store, &clock, n, ProjectColor::Green)),
        Err(crate::usecases::ColorError::Excluded)
    );
    let repo: RepoRef = "cooperativa-sul/design-tokens-portal".parse().unwrap();
    assert_eq!(
        block_on(link_repo(&store, &clock, n, &repo)),
        Err(RepoError::Excluded)
    );
    assert_eq!(
        block_on(merge(&store, &clock, acao, n)),
        Err(MergeError::Excluded)
    );
    assert_eq!(
        block_on(merge(&store, &clock, n, acao)),
        Err(MergeError::Excluded)
    );
    // «Renomear e restaurar» is the one way to give it a new name.
    block_on(create_project(&store, &clock, "Notas")).unwrap();
    clock.advance(60);
    block_on(rename_and_restore_project(
        &store,
        &clock,
        n,
        "notas antigas",
    ))
    .unwrap();
    assert_eq!(by_name(&store, "notas antigas"), Some(n));
}

#[test]
fn the_items_that_stay_in_another_live_project_are_counted_for_the_dialog() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let dead = block_on(create_project(&store, &clock, "migração")).unwrap();
    one(&store, &clock, ClaimKind::Fact, "Só aqui", &[n], None);
    assert_eq!(block_on(shared_with_live_projects(&store, n)), Ok(0));
    one(
        &store,
        &clock,
        ClaimKind::Fact,
        "Água viva",
        &[n, acao],
        None,
    );
    one(
        &store,
        &clock,
        ClaimKind::Task,
        "Não é só",
        &[n, acao],
        None,
    );
    one(
        &store,
        &clock,
        ClaimKind::Fact,
        "Com a morta",
        &[n, dead],
        None,
    );
    clock.advance(60);
    block_on(delete_project(&store, &clock, dead)).unwrap();
    assert_eq!(block_on(shared_with_live_projects(&store, n)), Ok(2));
}

/// The projects an item shows, by name and by id.
fn shown(store: &MemStore, id: ClaimId) -> (Vec<String>, Vec<EntityId>) {
    let c = block_on(store.claim(id)).unwrap().unwrap();
    let line = block_on(item_lines(store, &[c])).unwrap().remove(0);
    (line.projects, line.project_ids)
}

/// A live project's page lists the item (its items come by id, through merges).
fn on_page(store: &MemStore, project: EntityId, id: ClaimId) -> bool {
    block_on(store.claims_of_entity(project))
        .unwrap()
        .iter()
        .any(|c| c.id == id)
}

/// «notas» and «ação» share an item; «notas» is excluded and a new «notas» takes the freed name.
fn shared_then_name_reused() -> (MemStore, FixedClock, EntityId, EntityId, EntityId, Claim) {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let both = one(
        &store,
        &clock,
        ClaimKind::Fact,
        "Água viva",
        &[n, acao],
        None,
    );
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    clock.advance(60);
    let fresh = block_on(create_project(&store, &clock, "notas")).unwrap();
    clock.advance(60);
    (store, clock, n, acao, fresh, both)
}

#[test]
fn a_new_project_with_a_freed_name_does_not_keep_the_excluded_ones_items_alive() {
    let (store, clock, n, acao, fresh, both) = shared_then_name_reused();
    assert_eq!(block_on(shared_with_live_projects(&store, acao)), Ok(0));
    block_on(delete_project(&store, &clock, acao)).unwrap();
    assert_eq!(
        st(&store, both.id),
        Standing::Retracted,
        "both of its projects are excluded; the new «notas» is another project"
    );
    assert!(!on_page(&store, fresh, both.id));
    // Restoring the old «notas» while the new one has the name is refused, naming it.
    clock.advance(60);
    assert_eq!(
        block_on(restore_project(&store, &clock, n)),
        Err(ProjectTrashError::Taken {
            name: "notas".into(),
            own: true
        })
    );
    block_on(rename_and_restore_project(
        &store,
        &clock,
        n,
        "notas antigas",
    ))
    .unwrap();
    assert_eq!(st(&store, both.id), Standing::Current);
    assert_eq!(
        shown(&store, both.id),
        (vec!["notas antigas".into()], vec![n])
    );
}

#[test]
fn moving_an_item_into_a_new_project_with_a_freed_name_lands_there() {
    let (store, clock, n, acao, fresh, both) = shared_then_name_reused();
    let copy = block_on(move_claim(&store, &clock, both.id, acao, fresh)).unwrap();
    let entities = block_on(store.claim(copy)).unwrap().unwrap().entities;
    assert_eq!(
        entities,
        [n, fresh],
        "the excluded «notas» stays, «ação» is replaced by the new one"
    );
    assert_eq!(st(&store, copy), Standing::Current);
    assert_eq!(shown(&store, copy), (vec!["notas".into()], vec![fresh]));
    assert!(on_page(&store, fresh, copy));
    // Excluding the new «notas» now holds the copy: none of its projects is live.
    clock.advance(60);
    block_on(delete_project(&store, &clock, fresh)).unwrap();
    assert_eq!(st(&store, copy), Standing::Retracted);
}

/// «ibid» merged into «notas»; an item of the old «ibid» shared with «ação»; «notas» excluded; a
/// new «ibid» takes the absorbed name.
fn absorbed_then_name_reused() -> (MemStore, FixedClock, EntityId, EntityId, EntityId, Claim) {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let old = block_on(create_project(&store, &clock, "ibid")).unwrap();
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let item = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração",
        &[old, acao],
        None,
    );
    clock.advance(60);
    block_on(merge(&store, &clock, old, n)).unwrap();
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, item.id), Standing::Current);
    clock.advance(60);
    let fresh = block_on(create_project(&store, &clock, "ibid")).unwrap();
    clock.advance(60);
    (store, clock, old, acao, fresh, item)
}

#[test]
fn an_absorbed_name_taken_by_a_new_project_does_not_stand_for_the_excluded_survivor() {
    let (store, clock, old, acao, fresh, item) = absorbed_then_name_reused();
    assert_eq!(
        shown(&store, item.id),
        (vec!["ação".into()], vec![acao]),
        "the old «ibid» is the excluded «notas»: hidden, not the new «ibid»"
    );
    assert_eq!(
        block_on(set_project_color(&store, &clock, old, ProjectColor::Green)),
        Err(ColorError::Excluded)
    );
    block_on(delete_project(&store, &clock, acao)).unwrap();
    assert_eq!(st(&store, item.id), Standing::Retracted);
    assert_eq!(shown(&store, item.id), (vec![], vec![]));
    assert!(!on_page(&store, fresh, item.id));
}

#[test]
fn moving_an_item_of_an_absorbed_project_into_the_new_one_with_its_name_lands_there() {
    let (store, clock, old, acao, fresh, item) = absorbed_then_name_reused();
    let copy = block_on(move_claim(&store, &clock, item.id, acao, fresh)).unwrap();
    assert_eq!(
        block_on(store.claim(copy)).unwrap().unwrap().entities,
        [old, fresh]
    );
    assert_eq!(shown(&store, copy), (vec!["ibid".into()], vec![fresh]));
    assert!(on_page(&store, fresh, copy));
}

#[test]
fn a_name_absorbed_down_a_merge_chain_and_reused_does_not_keep_the_item_alive() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let api = block_on(create_project(&store, &clock, "api")).unwrap();
    let ibid = block_on(create_project(&store, &clock, "ibid")).unwrap();
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let item = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Não é só a migração",
        &[api, acao],
        None,
    );
    clock.advance(60);
    // api → ibid → notas.
    block_on(merge(&store, &clock, api, ibid)).unwrap();
    block_on(merge(&store, &clock, ibid, n)).unwrap();
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    clock.advance(60);
    let fresh_api = block_on(create_project(&store, &clock, "api")).unwrap();
    let fresh_ibid = block_on(create_project(&store, &clock, "ibid")).unwrap();
    assert_eq!(shown(&store, item.id), (vec!["ação".into()], vec![acao]));
    clock.advance(60);
    block_on(delete_project(&store, &clock, acao)).unwrap();
    assert_eq!(st(&store, item.id), Standing::Retracted);
    for fresh in [fresh_api, fresh_ibid] {
        assert!(!on_page(&store, fresh, item.id));
    }
    // Restoring «notas» is refused on the first absorbed name now taken.
    clock.advance(60);
    assert!(matches!(
        block_on(restore_project(&store, &clock, n)),
        Err(ProjectTrashError::Taken { own: false, .. })
    ));
}

/// The orphan shapes an older database may hold, written straight into the store (exclusions
/// with no retractions): (a) an item of «notas» and «ação», both excluded, still in force; (b) an
/// item whose only project, «migração», is excluded, still in force. Returns the store, clock,
/// the projects (notas, ação, migração) and the items (a, b).
fn orphans() -> (MemStore, FixedClock, [EntityId; 3], [Claim; 2]) {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let migracao = block_on(create_project(&store, &clock, "migração")).unwrap();
    let a = one(
        &store,
        &clock,
        ClaimKind::Fact,
        "Água viva",
        &[n, acao],
        None,
    );
    let b = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Não é só a migração",
        &[migracao],
        None,
    );
    for p in [n, acao, migracao] {
        clock.advance(60);
        block_on(store.set_project_excluded(p, true, &[], clock.now())).unwrap();
    }
    clock.advance(60);
    (store, clock, [n, acao, migracao], [a, b])
}

#[test]
fn an_item_left_in_force_with_every_project_excluded_is_gone_with_the_exclusion() {
    let (store, _clock, _, [a, b]) = orphans();
    for c in [&a, &b] {
        assert_eq!(st(&store, c.id), Standing::Retracted, "{}", c.text);
        let line = block_on(item_lines(&store, std::slice::from_ref(c))).unwrap()[0].clone();
        assert_eq!(line.standing, Standing::Retracted);
        let card = block_on(card_of(&store, c.message)).unwrap().unwrap();
        assert!(card.left_with_project && !card.undone, "{}", c.text);
    }
    let hits = block_on(crate::usecases::search(&store, "Água", false, 10)).unwrap();
    assert!(hits.is_empty(), "{hits:?}");
    let message = block_on(store.message(a.message)).unwrap();
    let cands = block_on(crate::usecases::gather::gather_candidates(
        &store,
        &message,
        &[],
    ))
    .unwrap();
    assert!(!cands.iter().any(|c| c.id == a.id));
    // Listed with the last of its projects to be excluded, not alone.
    assert_eq!(
        rows(&store),
        ["projeto:migração", "projeto:ação", "projeto:notas"]
    );
    let items: Vec<usize> = block_on(deleted(&store))
        .unwrap()
        .into_iter()
        .map(|d| match d {
            Deleted::Project(p) => p.items,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(items, [1, 1, 0]);
    // It comes back only with a project.
    assert_eq!(
        block_on(restore_item(&store, &_clock, a.id)),
        Err(ItemError::NothingToUndo)
    );
}

#[test]
fn an_orphan_comes_back_when_any_of_its_projects_is_restored() {
    let (store, clock, [n, acao, migracao], [a, b]) = orphans();
    block_on(restore_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, a.id), Standing::Current);
    assert_eq!(shown(&store, a.id), (vec!["notas".into()], vec![n]));
    clock.advance(60);
    block_on(restore_project(&store, &clock, migracao)).unwrap();
    assert_eq!(st(&store, b.id), Standing::Current);
    // Excluding «notas» again now writes the retraction for good.
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    assert_eq!(st(&store, a.id), Standing::Retracted);
    clock.advance(60);
    block_on(restore_project(&store, &clock, acao)).unwrap();
    assert_eq!(st(&store, a.id), Standing::Current);
}

#[test]
fn moving_an_item_into_an_excluded_project_is_refused() {
    let (store, clock) = setup();
    let n = notas(&store);
    clock.advance(60);
    let acao = block_on(create_project(&store, &clock, "ação")).unwrap();
    let x = one(&store, &clock, ClaimKind::Fact, "Água viva", &[acao], None);
    clock.advance(60);
    block_on(delete_project(&store, &clock, n)).unwrap();
    assert_eq!(
        block_on(move_claim(&store, &clock, x.id, acao, n)),
        Err(crate::usecases::MoveError::Excluded)
    );
    assert_eq!(st(&store, x.id), Standing::Current);
}
