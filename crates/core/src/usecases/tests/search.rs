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
