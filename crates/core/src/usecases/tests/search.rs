use super::*;
use crate::usecases::search;

fn decided_twice(store: &MemStore, clock: &FixedClock) {
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION)]);
    send(store, clock, "Banco do #notas: Postgres.");
    send(
        store,
        clock,
        "#notas. Postgres era exagero, vamos de SQLite na migração",
    );
    for _ in 0..2 {
        block_on(structure_next(store, &model, clock)).unwrap();
    }
}

#[test]
fn search_hides_superseded_unless_asked() {
    let (store, clock) = setup();
    decided_twice(&store, &clock);
    let texts = |hits: &[crate::ports::Hit]| -> Vec<String> {
        hits.iter().map(|h| h.claim.text.clone()).collect()
    };
    let current = block_on(search(&store, "postgres", false, 10)).unwrap();
    assert_eq!(
        texts(&current),
        ["Banco: SQLite (Postgres era exagero para a migração)"]
    );
    assert_eq!(current[0].standing, Standing::Current);

    let all = block_on(search(&store, "POSTGRES", true, 10)).unwrap();
    // Mais novo primeiro; o antigo aparece marcado como substituído.
    assert_eq!(
        texts(&all),
        [
            "Banco: SQLite (Postgres era exagero para a migração)",
            "Banco: Postgres"
        ]
    );
    assert_eq!(all[0].standing, Standing::Current);
    assert_eq!(all[1].standing, Standing::SupersededBy(all[0].claim.id));

    assert_eq!(
        block_on(search(&store, "postgres", true, 1)).unwrap().len(),
        1
    );
    assert!(
        block_on(search(&store, "  ?! ", true, 10))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn search_marks_retracted_and_pending_hits() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (pending_msg, _) = asked(&store, &clock, &model);
    let done = send(&store, &clock, "#notas. Remarcar a apresentação com o João");
    let raw = one_claim("task", "Remarcar a apresentação do João", Some("notas"));
    block_on(structure_next(&store, &replying(&[Ok(&raw)]), &clock)).unwrap();
    clock.advance(60);
    block_on(crate::usecases::undo_message(&store, &clock, done)).unwrap();

    let hits = block_on(search(&store, "apresentação", true, 10)).unwrap();
    let by_msg = |m: MessageId| hits.iter().find(|h| h.claim.message == m).unwrap().standing;
    assert_eq!(by_msg(done), Standing::Retracted);
    assert!(matches!(by_msg(pending_msg), Standing::Pending(_)));
    assert!(
        block_on(search(&store, "apresentação", false, 10))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn search_needs_every_word_of_the_query() {
    let (store, clock) = setup();
    for text in ["Banco de dados: SQLite", "Decisão do prazo da migração"] {
        let raw = one_claim("decision", text, Some("notas"));
        send(&store, &clock, text);
        block_on(structure_next(&store, &replying(&[Ok(&raw)]), &clock)).unwrap();
    }
    let texts = |q| -> Vec<String> {
        block_on(search(&store, q, false, 10))
            .unwrap()
            .into_iter()
            .map(|h| h.claim.text)
            .collect()
    };
    // "de" é prefixo de "Decisão", mas o segundo item não tem "banco" nem "dados".
    assert_eq!(texts("banco de dados"), ["Banco de dados: SQLite"]);
    assert_eq!(texts("MIGRACAO decisão"), ["Decisão do prazo da migração"]);
    assert!(texts("banco migração").is_empty());
}
