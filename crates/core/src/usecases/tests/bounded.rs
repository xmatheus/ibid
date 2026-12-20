//! Organizing a note reads a bounded part of the file and picks what the full read would pick.

use super::*;
use crate::candidates::{CANDIDATE_CAP, pick_candidates};
use crate::model::ClaimKind;
use crate::usecases::gather::{gather_candidates, search_query};
use std::sync::atomic::Ordering;

const WORDS: [&str; 6] = [
    "migração",
    "ação",
    "orçamento",
    "revisão",
    "reunião",
    "integração",
];

/// `notes` notes like the seeder's: most in `notas`, some in `ibid` (merged into `notas` halfway),
/// every one citing a person; every 5th replaces the newest candidate, every 7th has its second item
/// undone, every 11th waits for an answer.
fn filled(notes: usize) -> (MemStore, FixedClock) {
    let (store, clock) = setup();
    let ibid = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: "ibid".into(),
    };
    block_on(store.add_entity(&ibid)).unwrap();
    for n in 0..notes {
        let w = WORDS[n % WORDS.len()];
        let project = if n % 3 == 0 && n < notes / 2 {
            "ibid"
        } else {
            "notas"
        };
        if n == notes / 2 {
            let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
                .unwrap()
                .unwrap();
            block_on(store.merge_entities(ibid.id, notas.id, clock.now())).unwrap();
        }
        let id = send(
            &store,
            &clock,
            &format!("a {w} número {n} não é só isso @Pessoa{} #notas", n % 4),
        );
        let replaces = if n % 5 == 0 && n > 0 {
            r#"{"kind":"supersedes","from":"c1","to":"k1"}"#
        } else {
            ""
        };
        let reply = format!(
            r#"{{"claims":[{{"label":"c1","kind":"task","text":"Item {n}a da {w}","entities":[{{"kind":"person","name":"Pessoa{p}"}},{{"kind":"project","name":"{project}"}}],"due":null,"needs_answer":{ask}}},{{"label":"c2","kind":"fact","text":"Item {n}b: a {w} continua","entities":[{{"kind":"project","name":"{project}"}}],"due":null,"needs_answer":false}}],"relations":[{replaces}],"question":{q}}}"#,
            p = n % 4,
            ask = n % 11 == 0,
            q = if n % 11 == 0 {
                r#"{"text":"Qual prazo?","options":["hoje","amanhã"]}"#
            } else {
                "null"
            },
        );
        let out = block_on(structure_next(&store, &replying(&[Ok(&reply)]), &clock)).unwrap();
        assert!(
            matches!(out, StructureOutcome::Stored { .. }),
            "note {n}: {out:?}"
        );
        if n % 7 == 0 {
            let second = block_on(store.claims_of_message(id)).unwrap()[1].id;
            block_on(crate::usecases::retract_item(&store, &clock, second)).unwrap();
        }
    }
    (store, clock)
}

/// What `gather_candidates` gave before it was bounded: every item of each tagged entity.
fn unbounded(store: &MemStore, message: &Message, tagged: &[Entity]) -> Vec<ClaimId> {
    block_on(async {
        let mut by_entity = Vec::new();
        for e in tagged {
            by_entity.extend(store.claims_of_entity(e.id).await.unwrap());
        }
        let query = search_query(&message.text);
        let by_text = store
            .search_text(&query, SearchMode::Any, CANDIDATE_CAP * 3)
            .await
            .unwrap();
        let pool: Vec<Claim> = by_entity.iter().chain(&by_text).cloned().collect();
        let st = crate::usecases::standings(store, &pool).await.unwrap();
        let keep = |v: Vec<Claim>| -> Vec<Claim> {
            v.into_iter()
                .filter(|c| st[&c.id] == Standing::Current)
                .collect()
        };
        let (by_entity, by_text) = (keep(by_entity), keep(by_text));
        let mut sent = HashMap::new();
        for c in by_entity.iter().chain(&by_text) {
            sent.insert(c.message, store.message(c.message).await.unwrap().sent_at);
        }
        pick_candidates(by_entity, by_text, &sent, message.sent_at, CANDIDATE_CAP)
            .into_iter()
            .map(|c| c.id)
            .collect()
    })
}

#[test]
fn bounded_candidates_are_the_ones_the_full_read_picks() {
    let (store, clock) = filled(260);
    let named = |kind, name| block_on(store.entity_by_name(kind, name)).unwrap().unwrap();
    let notas = named(EntityKind::Project, "notas");
    let pessoa = named(EntityKind::Person, "Pessoa1");
    let late = clock.now() + chrono::Duration::hours(1);
    let early = clock.now() - chrono::Duration::minutes(60 * 3);
    for (text, at, tagged) in [
        ("migração orçamento", late, vec![notas.clone()]),
        (
            "migração orçamento",
            late,
            vec![notas.clone(), pessoa.clone()],
        ),
        (
            "revisão reunião",
            early,
            vec![pessoa.clone(), notas.clone()],
        ),
        ("integração", early, vec![pessoa.clone()]),
        ("palavra ausente", late, vec![notas.clone()]),
        ("migração", late, vec![]),
    ] {
        let message = Message {
            id: MessageId::new(at),
            device: store.device(),
            text: text.into(),
            sent_at: at,
            attachments: vec![],
        };
        let got: Vec<ClaimId> = block_on(gather_candidates(&store, &message, &tagged))
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(got.len(), CANDIDATE_CAP.min(got.len()));
        assert_eq!(
            got,
            unbounded(&store, &message, &tagged),
            "{text:?} at {at}"
        );
    }
}

#[test]
fn rows_read_to_organize_a_note_do_not_grow_with_the_project() {
    let read = |notes: usize| {
        let (store, clock) = filled(notes);
        let spy = SpyStore::over(store);
        // «item» is in every item: the text search reaches its cap in both files.
        send_to(
            &spy,
            &clock,
            "o item da migração não é só isso @Pessoa1 #notas",
        );
        let reply = one_claim("fact", "A migração mudou", Some("notas"));
        spy.rows_read.store(0, Ordering::SeqCst);
        let entity_reads = spy.entity_reads.load(Ordering::SeqCst);
        block_on(structure_next(&spy, &replying(&[Ok(&reply)]), &clock)).unwrap();
        assert_eq!(
            spy.entity_reads.load(Ordering::SeqCst),
            entity_reads,
            "no entity is read whole"
        );
        spy.rows_read.load(Ordering::SeqCst)
    };
    // Large enough that every read is at its cap in both; what is left varies with which kinds of
    // note happen to be the newest (replaced, undone, waiting).
    let (small, large) = (read(400), read(1200));
    assert!(small > 0);
    assert!(
        large <= small + small / 10,
        "rows read with 400 notes: {small}; with 1,200: {large}"
    );
}

fn send_to(store: &SpyStore, clock: &FixedClock, text: &str) -> MessageId {
    clock.advance(60);
    block_on(capture(store, clock, text, vec![])).unwrap()
}

/// The item lines a project page holds: what it built to show.
fn page_lines(page: &crate::project_page::ProjectPage) -> usize {
    page.sections
        .iter()
        .map(|s| s.listed.len() + s.past.len())
        .sum::<usize>()
        + page.dated.len()
        + page.inactive.len()
}

#[test]
fn a_project_page_reads_and_builds_the_rows_it_shows_not_the_whole_project() {
    let read = |notes: usize| {
        let (store, clock) = filled(notes);
        let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
            .unwrap()
            .unwrap();
        let spy = SpyStore::over(store);
        let page = block_on(crate::usecases::project_page(
            &spy,
            notas.id,
            clock.now(),
            &Default::default(),
        ))
        .unwrap()
        .unwrap();
        let whole =
            spy.entity_reads.load(Ordering::SeqCst) + spy.claim_reads.load(Ordering::SeqCst);
        (page_lines(&page), whole, page.listed_n())
    };
    let (small, large) = (read(200), read(600));
    assert!(
        large.2 > 2 * small.2,
        "the project grew: {small:?} {large:?}"
    );
    assert_eq!(small.0, large.0, "lines built with 200 notes and with 600");
    assert!(large.0 <= 5 * 4, "lines built: {}", large.0);
    // The outline and the retractions are read for every item (the counts need them); items are
    // read whole only for the rows in view.
    assert!(
        large.1 <= small.1 + small.1 / 10,
        "items read whole with 200 notes: {}; with 600: {}",
        small.1,
        large.1
    );
}

/// What the page listed before it was bounded: every item of the project read whole, grouped and
/// ordered by the lines' own states (the old `project_page::sections`).
fn whole_lists(store: &MemStore, project: EntityId) -> Vec<(Vec<ClaimId>, Vec<ClaimId>)> {
    use crate::item_page::copied_away;
    use std::cmp::Reverse;
    let claims = block_on(store.claims_of_entity(project)).unwrap();
    let mut lines = block_on(crate::usecases::item_lines(store, &claims)).unwrap();
    lines.sort_by_key(|l| Reverse(l.claim.created_at));
    let in_order = |kind: ClaimKind, v: &mut Vec<&crate::card::CardLine>| {
        v.sort_by_key(|l| Reverse(l.claim.created_at));
        if kind == ClaimKind::Task {
            v.sort_by_key(|l| l.claim.created_at);
            v.sort_by_key(|l| (l.claim.due.is_none(), l.claim.due));
        }
    };
    crate::project_page::KINDS
        .into_iter()
        .map(|kind| {
            let mine: Vec<&crate::card::CardLine> = lines
                .iter()
                .filter(|l| l.claim.kind == kind && !copied_away(l))
                .collect();
            let of = |f: &dyn Fn(&Standing, &Claim) -> bool| -> Vec<&crate::card::CardLine> {
                mine.iter()
                    .copied()
                    .filter(|l| f(&l.standing, &l.claim))
                    .collect()
            };
            let mut current = of(&|s, _| *s == Standing::Current);
            let mut pending = of(&|s, _| matches!(s, Standing::Pending(_)));
            if kind == ClaimKind::Task {
                in_order(kind, &mut current);
                in_order(kind, &mut pending);
            }
            let mut listed = current;
            listed.extend(pending);
            in_order(kind, &mut listed);
            let mut past = of(&|s, _| matches!(s, Standing::SupersededBy(_)));
            past.extend(of(&|s, _| matches!(s, Standing::ConcludedBy(_))));
            past.extend(of(&|s, c| {
                *s == Standing::Retracted && c.pending_on.is_none()
            }));
            let ids = |v: Vec<&crate::card::CardLine>| v.iter().map(|l| l.claim.id).collect();
            (ids(listed), ids(past))
        })
        .collect()
}

#[test]
fn a_bounded_page_lists_what_the_whole_read_listed() {
    use crate::project_page::{KINDS, PageWant};
    use crate::usecases::PageOrder;
    let (store, clock) = filled(260);
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    // A moved item and an edited one: each is listed once, through its copy.
    let outro = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: "outro".into(),
    };
    block_on(store.add_entity(&outro)).unwrap();
    let before = whole_lists(&store, notas.id);
    let move_ = |id| crate::usecases::move_claim(&store, &clock, id, notas.id, outro.id);
    let task = *before[1]
        .0
        .iter()
        .find(|&&id| block_on(move_(id)).is_ok())
        .expect("a task the person can move");
    let edit = |id| crate::usecases::edit_claim(&store, &clock, id, "A migração não é só isso");
    let fact = *before[3]
        .0
        .iter()
        .find(|&&id| block_on(edit(id)).is_ok())
        .expect("a fact the person can edit");
    let whole = whole_lists(&store, notas.id);
    assert!(!whole[1].0.contains(&task) && !whole[1].1.contains(&task));
    assert!(!whole[3].0.contains(&fact) && !whole[3].1.contains(&fact));
    let all = |n: usize| KINDS.into_iter().map(|k| (k, n)).collect();
    let want = PageWant {
        more: all(10_000),
        past_open: KINDS.into_iter().collect(),
        past_more: all(10_000),
        ..Default::default()
    };
    let page = block_on(crate::usecases::project_page(
        &store,
        notas.id,
        clock.now(),
        &want,
    ))
    .unwrap()
    .unwrap();
    let ids = |v: &[crate::card::CardLine]| v.iter().map(|l| l.claim.id).collect::<Vec<_>>();
    for (s, (listed, past)) in page.sections.iter().zip(&whole) {
        assert_eq!(&ids(&s.listed), listed, "{:?} listed", s.kind);
        assert_eq!(s.listed_n, listed.len());
        assert_eq!(&ids(&s.past), past, "{:?} past", s.kind);
        assert_eq!(s.past_n(), past.len());
    }
    assert!(
        whole[1].1.len() > 1 && whole[3].1.len() > 1,
        "replaced and undone"
    );
    // The first page holds the first rows of the same lists.
    let first = block_on(crate::usecases::project_page(
        &store,
        notas.id,
        clock.now(),
        &PageWant::default(),
    ))
    .unwrap()
    .unwrap();
    for (s, (listed, _)) in first.sections.iter().zip(&whole) {
        assert_eq!(ids(&s.listed), listed[..listed.len().min(4)]);
    }
    // «Por data»: every listed item newest first (a tie keeps the sections' order), then the
    // inactive ones.
    let by_date = block_on(crate::usecases::project_page(
        &store,
        notas.id,
        clock.now(),
        &PageWant {
            order: PageOrder::ByDate,
            dated_more: 10_000,
            inactive_open: true,
            inactive_more: 10_000,
            ..Default::default()
        },
    ))
    .unwrap()
    .unwrap();
    let created = |id: &ClaimId| block_on(store.claim(*id)).unwrap().unwrap().created_at;
    let mut dated: Vec<ClaimId> = whole.iter().flat_map(|(l, _)| l.clone()).collect();
    dated.sort_by_key(|id| std::cmp::Reverse(created(id)));
    assert_eq!(ids(&by_date.dated), dated);
    let mut inactive: Vec<ClaimId> = whole.iter().flat_map(|(_, p)| p.clone()).collect();
    inactive.sort_by_key(|id| std::cmp::Reverse(created(id)));
    assert_eq!(ids(&by_date.inactive), inactive);
    assert!(by_date.sections.iter().all(|s| s.listed.is_empty()));
}
