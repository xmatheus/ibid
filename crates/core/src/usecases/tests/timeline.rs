use super::*;
use crate::ids::ClaimId;
use crate::usecases::{answer, card_of, purge_preview, timeline, undo_message};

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
    // Undone and redone: the item counts again.
    block_on(undo_message(&store, &clock, b)).unwrap();
    block_on(crate::usecases::redo_message(&store, &clock, b)).unwrap();
    let p = block_on(purge_preview(&store, b)).unwrap();
    assert_eq!((p.items, p.comes_back.len()), (1, 1));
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

/// Saves `text` as an item of `message` in the project `notas`, replacing `replaces`.
pub(super) fn supersede(
    store: &MemStore,
    clock: &FixedClock,
    message: MessageId,
    text: &str,
    replaces: ClaimId,
) -> ClaimId {
    clock.advance(1);
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let claim = Claim {
        id: ClaimId::new(clock.now()),
        device: store.device(),
        message,
        kind: crate::model::ClaimKind::Fact,
        text: text.into(),
        entities: vec![notas.id],
        created_at: clock.now(),
        due: None,
        author: Author::User,
        pending_on: None,
    };
    let relation = Relation {
        id: crate::ids::RelationId::new(clock.now()),
        kind: crate::model::RelationKind::Supersedes,
        from: claim.id,
        to: replaces,
        message,
        created_at: clock.now(),
    };
    block_on(store.supersede_claim(&claim, &relation)).unwrap();
    claim.id
}

/// Messages A and B, each with one item of `notas` (already organized).
pub(super) fn two_old_claims(store: &MemStore, clock: &FixedClock) -> [(MessageId, ClaimId); 2] {
    let model = replying(&[
        Ok(&one_claim("fact", "Banco: Postgres", Some("notas"))),
        Ok(&one_claim("fact", "Prazo: sexta", Some("notas"))),
    ]);
    let ids = [
        send(store, clock, "Banco do #notas: Postgres."),
        send(store, clock, "Prazo do #notas: sexta."),
    ];
    for _ in 0..2 {
        block_on(structure_next(store, &model, clock)).unwrap();
    }
    ids.map(|m| (m, block_on(store.claims_of_message(m)).unwrap()[0].id))
}

fn texts(claims: &[Claim]) -> Vec<String> {
    let mut v: Vec<_> = claims.iter().map(|c| c.text.clone()).collect();
    v.sort();
    v
}

#[test]
fn purge_preview_lists_every_claim_a_message_superseded_and_purge_agrees() {
    let (store, clock) = setup();
    let [(_, x), (_, y)] = two_old_claims(&store, &clock);
    let c = send(&store, &clock, "Troquei o banco e o prazo do #notas");
    supersede(&store, &clock, c, "Banco: SQLite", x);
    supersede(&store, &clock, c, "Prazo: segunda", y);
    assert_eq!(
        current_of_notas(&store),
        ["Banco: SQLite", "Prazo: segunda"]
    );
    let p = block_on(purge_preview(&store, c)).unwrap();
    assert_eq!(p.items, 2);
    assert_eq!(texts(&p.comes_back), ["Banco: Postgres", "Prazo: sexta"]);
    clock.advance(60);
    block_on(crate::usecases::purge(&store, &clock, c)).unwrap();
    let mut now = current_of_notas(&store);
    now.sort();
    assert_eq!(now, ["Banco: Postgres", "Prazo: sexta"]);
}

#[test]
fn a_claim_superseded_by_two_messages_stays_superseded_when_one_is_previewed() {
    let (store, clock) = setup();
    let [(_, x), _] = two_old_claims(&store, &clock);
    let b = send(&store, &clock, "Banco do #notas: SQLite");
    let c = send(&store, &clock, "Banco do #notas: DuckDB");
    supersede(&store, &clock, b, "Banco: SQLite", x);
    supersede(&store, &clock, c, "Banco: DuckDB", x);
    for m in [b, c] {
        let p = block_on(purge_preview(&store, m)).unwrap();
        assert_eq!((p.items, p.comes_back), (1, vec![]));
    }
}

#[test]
fn a_message_with_every_claim_retracted_previews_nothing_coming_back() {
    let (store, clock) = setup();
    let [(_, x), _] = two_old_claims(&store, &clock);
    let b = send(&store, &clock, "Banco do #notas: SQLite");
    supersede(&store, &clock, b, "Banco: SQLite", x);
    clock.advance(60);
    block_on(undo_message(&store, &clock, b)).unwrap();
    let p = block_on(purge_preview(&store, b)).unwrap();
    // The undone item shows struck out on the card and leaves the database with it: it counts.
    assert_eq!((p.items, p.comes_back), (1, vec![]));
}

#[test]
fn an_undone_card_lists_only_what_holds_again_now() {
    let (store, clock) = setup();
    let [(_, x), _] = two_old_claims(&store, &clock);
    let b = send(&store, &clock, "Banco do #notas: SQLite");
    supersede(&store, &clock, b, "Banco: SQLite", x);
    clock.advance(60);
    block_on(undo_message(&store, &clock, b)).unwrap();
    let card = block_on(card_of(&store, b)).unwrap().unwrap();
    assert_eq!(texts(&card.holds_again), ["Banco: Postgres"]);
    // Another note swapped the same item later: it did not come back into force.
    let c = send(&store, &clock, "Banco do #notas: DuckDB");
    supersede(&store, &clock, c, "Banco: DuckDB", x);
    let card = block_on(card_of(&store, b)).unwrap().unwrap();
    assert!(card.holds_again.is_empty());
}

#[test]
fn purge_preview_counts_the_lines_the_card_shows_not_the_retracted_pending_item() {
    let (store, clock) = setup();
    let completed = one_claim("task", "Remarcar a apresentação da migração do banco", None);
    let model = replying(&[Ok(QUESTION), Ok(&completed)]);
    let id = send(
        &store,
        &clock,
        "A reunião mudou, preciso remarcar a apresentação",
    );
    let StructureOutcome::Stored {
        question: Some(q), ..
    } = block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected a question");
    };
    clock.advance(60);
    block_on(answer(&store, &clock, q, "Migração do banco")).unwrap();
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(block_on(store.claims_of_message(id)).unwrap().len(), 3);
    let card = block_on(card_of(&store, id)).unwrap().unwrap();
    assert_eq!(card.lines.len(), 2);
    // Deleting takes the three, and what left with the question too: the preview counts what leaves
    // the database.
    assert_eq!(block_on(purge_preview(&store, id)).unwrap().items, 3);
}

#[test]
fn purge_preview_counts_exactly_the_items_purge_removes_on_a_messy_store() {
    let (store, clock) = setup();
    let [(old, x), _] = two_old_claims(&store, &clock);
    // Undone; undone and redone; replaces an old item.
    let undone = send(&store, &clock, "Banco do #notas: SQLite");
    supersede(&store, &clock, undone, "Banco: SQLite", x);
    let redone = send(&store, &clock, "Banco do #notas: DuckDB");
    supersede(&store, &clock, redone, "Banco: DuckDB", x);
    for m in [undone, redone] {
        block_on(store.set_message_state(m, MessageState::Structured, clock.now())).unwrap();
    }
    clock.advance(60);
    block_on(undo_message(&store, &clock, undone)).unwrap();
    block_on(undo_message(&store, &clock, redone)).unwrap();
    block_on(crate::usecases::redo_message(&store, &clock, redone)).unwrap();
    // Dropped question and answered question (with the complement organized).
    let completed = one_claim("task", "Remarcar a apresentação da migração", None);
    let model = replying(&[Ok(QUESTION), Ok(QUESTION), Ok(&completed)]);
    let (dismissed, q1) = asked(&store, &clock, &model);
    block_on(crate::usecases::dismiss(&store, &clock, q1)).unwrap();
    let (answered, q2) = asked(&store, &clock, &model);
    clock.advance(60);
    block_on(answer(&store, &clock, q2, "Migração do banco")).unwrap();
    block_on(structure_next(&store, &model, &clock)).unwrap();
    for m in [old, undone, redone, dismissed, answered] {
        let before = block_on(store.claims_of_message(m)).unwrap().len();
        let p = block_on(purge_preview(&store, m)).unwrap();
        clock.advance(60);
        block_on(crate::usecases::purge(&store, &clock, m)).unwrap();
        let left = block_on(store.claims_of_message(m)).map_or(0, |c| c.len());
        assert_eq!(left, 0, "{m:?}: nothing stays");
        assert_eq!(p.items, before, "{m:?}: the preview counts what left");
    }
}

#[test]
fn a_retracted_superseding_claim_does_not_bring_anything_back() {
    let (store, clock) = setup();
    let [(_, x), _] = two_old_claims(&store, &clock);
    let b = send(&store, &clock, "Banco do #notas: SQLite");
    supersede(&store, &clock, b, "Banco: SQLite", x);
    clock.advance(60);
    block_on(undo_message(&store, &clock, b)).unwrap();
    // The old item already came back into force with the undo: nothing "comes back" on deleting.
    assert_eq!(current_of_notas(&store).len(), 2);
    let p = block_on(purge_preview(&store, b)).unwrap();
    assert!(p.comes_back.is_empty());
}

#[test]
fn preview_lists_a_claim_whose_other_superseder_was_undone() {
    let (store, clock) = setup();
    let [(_, x), _] = two_old_claims(&store, &clock);
    let b = send(&store, &clock, "Banco do #notas: SQLite");
    let d = send(&store, &clock, "Banco do #notas: DuckDB");
    supersede(&store, &clock, b, "Banco: SQLite", x);
    supersede(&store, &clock, d, "Banco: DuckDB", x);
    clock.advance(60);
    block_on(undo_message(&store, &clock, d)).unwrap();
    let p = block_on(purge_preview(&store, b)).unwrap();
    assert_eq!(texts(&p.comes_back), ["Banco: Postgres"]);
}
