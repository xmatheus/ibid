use super::*;

/// Msg 1 decides Postgres; msg 2 swaps it for SQLite (replaces msg 1's item).
fn two_decisions(store: &MemStore, clock: &FixedClock) -> (MessageId, MessageId) {
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    let a = send(store, clock, "Banco do #notas: Postgres.");
    let b = send(
        store,
        clock,
        "#notas. Postgres era exagero, vamos de SQLite na migração",
    );
    for _ in 0..2 {
        let outcome = block_on(structure_next(store, &model, clock)).unwrap();
        assert!(matches!(outcome, StructureOutcome::Stored { .. }));
    }
    (a, b)
}

const SQLITE: &str = "Banco: SQLite (Postgres era exagero para a migração)";

#[test]
fn undo_restores_the_superseded_decision() {
    let (store, clock) = setup();
    let (_, second) = two_decisions(&store, &clock);
    assert_eq!(current_of_notas(&store), [SQLITE]);
    clock.advance(60);
    let undone = block_on(undo_message(&store, &clock, second)).unwrap();
    // The item and the replacement relation, in a single write.
    assert_eq!(undone.len(), 2);
    let rs = block_on(store.retractions()).unwrap();
    assert_eq!(rs.len(), 2);
    assert!(rs.iter().all(|r| r.author == Author::User));
    assert_eq!(current_of_notas(&store), ["Banco: Postgres"]);
    assert_eq!(
        standing_by_text(&store, second)[SQLITE],
        Standing::Retracted
    );
    assert_eq!(
        block_on(undo_message(&store, &clock, second)),
        Err(UndoError::NothingToUndo)
    );
}

#[test]
fn redo_brings_it_back() {
    let (store, clock) = setup();
    let (_, second) = two_decisions(&store, &clock);
    assert_eq!(
        block_on(redo_message(&store, &clock, second)),
        Err(UndoError::NothingToUndo)
    );
    clock.advance(60);
    block_on(undo_message(&store, &clock, second)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), [SQLITE]);
    assert_eq!(
        block_on(redo_message(&store, &clock, second)),
        Err(UndoError::NothingToUndo)
    );
    // Again: undo and redo follow the retraction graph.
    clock.advance(60);
    block_on(undo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), ["Banco: Postgres"]);
    clock.advance(60);
    block_on(redo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), [SQLITE]);
}

#[test]
fn redo_is_blocked_when_a_later_note_replaced_the_item_it_replaced() {
    let (store, clock) = setup();
    let (_, second) = two_decisions(&store, &clock);
    clock.advance(60);
    block_on(undo_message(&store, &clock, second)).unwrap();
    assert_eq!(current_of_notas(&store), ["Banco: Postgres"]);
    let duck = r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: DuckDB na migração","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"supersedes","from":"c1","to":"k1"}],"question":null}"#;
    let model = replying(&[Ok(duck)]);
    send(&store, &clock, "#notas. Não é só SQLite: vamos de DuckDB");
    let StructureOutcome::Stored { claims, .. } =
        block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected items");
    };
    assert_eq!(current_of_notas(&store), ["Banco: DuckDB na migração"]);
    let before = block_on(store.retractions()).unwrap();
    clock.advance(60);
    assert_eq!(
        block_on(redo_message(&store, &clock, second)),
        Err(UndoError::Blocked { by: claims[0] })
    );
    assert_eq!(block_on(store.retractions()).unwrap(), before);
}

#[test]
fn redo_is_not_blocked_for_a_note_that_only_relates_to_the_replaced_item() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let load = r#"{"claims":[{"label":"c1","kind":"task","text":"Testar o Postgres com carga","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"relates","from":"c1","to":"k1"}],"question":null}"#;
    let duck = r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: DuckDB na migração","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"supersedes","from":"c1","to":"k1"}],"question":null}"#;
    let model = replying(&[Ok(&first), Ok(load), Ok(duck)]);
    send(&store, &clock, "Banco do #notas: Postgres.");
    let second = send(&store, &clock, "#notas. Testar o Postgres com carga");
    for _ in 0..2 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    clock.advance(60);
    block_on(undo_message(&store, &clock, second)).unwrap();
    send(&store, &clock, "#notas. Não é só Postgres: vamos de DuckDB");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(current_of_notas(&store), ["Banco: DuckDB na migração"]);
    clock.advance(60);
    // The task does not compete for the decision's place: it comes back without blocking.
    block_on(redo_message(&store, &clock, second)).unwrap();
    let mut now = current_of_notas(&store);
    now.sort();
    assert_eq!(
        now,
        ["Banco: DuckDB na migração", "Testar o Postgres com carga"]
    );
}

#[test]
fn undo_is_blocked_when_a_later_note_built_on_it() {
    let (store, clock) = setup();
    let task = one_claim("task", "Revisar a migração", Some("notas"));
    let done = r#"{"claims":[{"label":"c1","kind":"fact","text":"Revisão da migração feita","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],"relations":[{"kind":"concludes","from":"c1","to":"k1"}],"question":null}"#;
    let model = replying(&[Ok(&task), Ok(done)]);
    let first = send(&store, &clock, "#notas revisar a migração");
    let second = send(&store, &clock, "#notas revisão da migração feita");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    let StructureOutcome::Stored { claims, .. } =
        block_on(structure_next(&store, &model, &clock)).unwrap()
    else {
        panic!("expected items");
    };

    clock.advance(60);
    assert_eq!(
        block_on(undo_message(&store, &clock, first)),
        Err(UndoError::Blocked { by: claims[0] })
    );
    assert_eq!(block_on(store.retractions()).unwrap(), vec![]);
    // With the note that completed it undone, the first can be undone.
    block_on(undo_message(&store, &clock, second)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, first)).unwrap();
    assert!(current_of_notas(&store).is_empty());
}

#[test]
fn undo_of_unstructured_message_is_nothing_to_undo() {
    let (store, clock) = setup();
    let model = replying(&[Err(StructurerError::Unavailable)]);
    let id = send(&store, &clock, "Revisar a ação de deploy");
    block_on(structure_next(&store, &model, &clock)).unwrap();
    assert_eq!(
        block_on(undo_message(&store, &clock, id)),
        Err(UndoError::NothingToUndo)
    );
    assert_eq!(
        block_on(redo_message(&store, &clock, id)),
        Err(UndoError::NothingToUndo)
    );
    let unknown = MessageId::new(clock.now() + chrono::Duration::hours(1));
    assert_eq!(
        block_on(undo_message(&store, &clock, unknown)),
        Err(UndoError::Store(StoreError::NotFound))
    );
}

#[test]
fn redo_keeps_the_answered_pending_claim_retracted() {
    let (store, clock) = setup();
    let completed = one_claim("task", "Remarcar a apresentação da migração", None);
    let model = replying(&[Ok(QUESTION), Ok(&completed)]);
    let (id, q) = asked(&store, &clock, &model);
    clock.advance(60);
    block_on(answer(&store, &clock, q, "Migração do banco")).unwrap();
    block_on(structure_next(&store, &model, &clock)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, id)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, id)).unwrap();
    let st = standing_by_text(&store, id);
    assert_eq!(st["A reunião mudou de dia"], Standing::Current);
    assert_eq!(st["Remarcar a apresentação da migração"], Standing::Current);
    // The answer already replaced the pending item: redo does not bring it back.
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
}

#[test]
fn redo_keeps_the_dismissed_pending_claim_retracted() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (id, q) = asked(&store, &clock, &model);
    clock.advance(60);
    block_on(dismiss(&store, &clock, q)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, id)).unwrap();
    clock.advance(60);
    block_on(redo_message(&store, &clock, id)).unwrap();
    let st = standing_by_text(&store, id);
    assert_eq!(st["A reunião mudou de dia"], Standing::Current);
    assert_eq!(st["Remarcar a apresentação"], Standing::Retracted);
}

#[test]
fn undo_is_refused_while_the_note_awaits_an_answer() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (id, q) = asked(&store, &clock, &model);
    clock.advance(60);
    assert_eq!(
        block_on(undo_message(&store, &clock, id)),
        Err(UndoError::AwaitingAnswer)
    );
    assert_eq!(block_on(store.retractions()).unwrap(), vec![]);
    // With the question dropped, undo is valid again.
    block_on(dismiss(&store, &clock, q)).unwrap();
    clock.advance(60);
    block_on(undo_message(&store, &clock, id)).unwrap();
}
