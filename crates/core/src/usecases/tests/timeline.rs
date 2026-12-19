use super::*;
use crate::usecases::{card_of, purge_preview, timeline};

#[test]
fn timeline_pages_match_messages_before() {
    let (store, clock) = setup();
    let ids: Vec<_> = (0..5)
        .map(|i| send(&store, &clock, &format!("nota {i} não é só ação")))
        .collect();
    let ids_of =
        |cards: Vec<crate::card::Card>| -> Vec<_> { cards.iter().map(|c| c.message.id).collect() };
    let last = block_on(timeline(&store, None, 2)).unwrap();
    assert_eq!(ids_of(last), ids[3..]);
    let prev = block_on(timeline(&store, Some(ids[3]), 2)).unwrap();
    assert_eq!(ids_of(prev), ids[1..3]);
    assert!(
        block_on(timeline(&store, Some(ids[0]), 2))
            .unwrap()
            .is_empty()
    );
    let c = block_on(card_of(&store, ids[0])).unwrap().unwrap();
    assert_eq!(c.state, MessageState::Waiting);
    assert_eq!(
        block_on(card_of(&store, MessageId::new(clock.now()))),
        Ok(None)
    );
}

#[test]
fn card_of_the_second_decision_shows_the_replaced_one_and_the_project() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    send(&store, &clock, "Banco do #notas: Postgres.");
    let b = send(
        &store,
        &clock,
        "#notas. Postgres era exagero, vamos de SQLite",
    );
    for _ in 0..2 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    let c = block_on(card_of(&store, b)).unwrap().unwrap();
    assert_eq!(c.lines.len(), 1);
    assert_eq!(c.lines[0].replaces[0].text, "Banco: Postgres");
    assert_eq!(c.lines[0].projects, ["notas"]);
}

#[test]
fn purging_the_replacing_message_brings_the_old_decision_back() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    let a = send(&store, &clock, "Banco do #notas: Postgres.");
    let b = send(
        &store,
        &clock,
        "#notas. Postgres era exagero, vamos de SQLite",
    );
    for _ in 0..2 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    let p = block_on(purge_preview(&store, b)).unwrap();
    assert_eq!((p.items, p.images), (1, 0));
    let back: Vec<_> = p.comes_back.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(back, ["Banco: Postgres"]);
    let p = block_on(purge_preview(&store, a)).unwrap();
    assert_eq!((p.items, p.comes_back.len()), (1, 0));
}

#[test]
fn the_old_decision_card_reads_superseded_by_the_newer_note() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    let a = send(&store, &clock, "Banco do #notas: Postgres.");
    let b = send(
        &store,
        &clock,
        "#notas. Postgres era exagero, vamos de SQLite",
    );
    for _ in 0..2 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    let old = block_on(card_of(&store, a)).unwrap().unwrap();
    let l = &old.lines[0];
    let newer = l.replaced_by.as_ref().unwrap();
    assert_eq!(l.standing, Standing::SupersededBy(newer.id));
    assert_eq!(newer.message, b);
}
