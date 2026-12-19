use super::*;
use crate::usecases::{purge, search};

/// Msg 1 decides Postgres; msg 2 (with the password) swaps it for another decision and replaces the
/// first.
const WITH_SECRET: &str = r#"{"claims":[{"label":"c1","kind":"decision","text":"Banco: SQLite, senha123 na migração","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":false}],
 "relations":[{"kind":"supersedes","from":"c1","to":"k1"}],"question":null}"#;

#[test]
fn purge_leaves_no_trace_of_the_text() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(WITH_SECRET)]);
    send(&store, &clock, "Banco do #notas: Postgres.");
    let secret = send(&store, &clock, "#notas. A senha123 vai na migração, SQLite");
    for _ in 0..2 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    assert_eq!(
        current_of_notas(&store),
        ["Banco: SQLite, senha123 na migração"]
    );
    assert_eq!(
        block_on(search(&store, "senha123", true, 10))
            .unwrap()
            .len(),
        1
    );

    clock.advance(60);
    assert_eq!(
        block_on(purge(&store, &clock, secret)).unwrap(),
        Vec::<String>::new()
    );

    assert!(
        block_on(search(&store, "senha123", true, 10))
            .unwrap()
            .is_empty()
    );
    assert_eq!(block_on(store.message(secret)), Err(StoreError::NotFound));
    assert_eq!(current_of_notas(&store), ["Banco: Postgres"]);
    assert_eq!(
        block_on(purge(&store, &clock, secret)),
        Err(StoreError::NotFound)
    );
}

#[test]
fn purge_returns_only_attachments_nobody_else_keeps() {
    let (store, clock) = setup();
    clock.advance(60);
    let image = || ("image/png".to_string(), vec![1u8, 2, 3]);
    let shared = block_on(capture(&store, &clock, "Foto da ação", vec![image()])).unwrap();
    clock.advance(60);
    let _other = block_on(capture(&store, &clock, "Mesma foto", vec![image()])).unwrap();
    clock.advance(60);
    let own = block_on(capture(
        &store,
        &clock,
        "Outra foto",
        vec![("image/png".into(), vec![9u8])],
    ))
    .unwrap();
    let expected = block_on(store.message(own)).unwrap().attachments[0]
        .sha256
        .clone();
    assert!(block_on(purge(&store, &clock, shared)).unwrap().is_empty());
    assert_eq!(block_on(purge(&store, &clock, own)).unwrap(), [expected]);
}
