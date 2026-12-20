//! Organizing a note reads a bounded part of the file and picks what the full read would pick.

use super::*;
use crate::candidates::{CANDIDATE_CAP, pick_candidates};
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
