use super::*;

#[test]
fn message_is_stored_before_any_model_call() {
    let (store, clock) = setup();
    let model = replying(&[]);
    assert_eq!(
        block_on(capture(&store, &clock, "  \n", vec![])),
        Err(StoreError::Conflict)
    );
    let id = send(
        &store,
        &clock,
        "Migração do banco no #notas: não é só trocar o driver",
    );
    assert!(model.calls().is_empty());
    let m = block_on(store.message(id)).unwrap();
    assert_eq!(
        m.text,
        "Migração do banco no #notas: não é só trocar o driver"
    );
    assert_eq!(m.sent_at, clock.now());
    assert_eq!(state(&store, id), MessageState::Waiting);
}
