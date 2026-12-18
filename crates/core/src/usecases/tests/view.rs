use super::*;
use crate::project_view::load_project;

#[test]
fn view_of_project_ignores_superseded_and_retracted() {
    let (store, clock) = setup();
    let first = one_claim("decision", "Banco: Postgres", Some("notas"));
    let model = replying(&[Ok(&first), Ok(DECISION), Ok(TWO)]);
    send(&store, &clock, "Banco do #notas: Postgres.");
    send(
        &store,
        &clock,
        "#notas. Postgres era exagero, vamos de SQLite na migração",
    );
    let third = send(&store, &clock, "Pedir a proposta ao João");
    for _ in 0..3 {
        block_on(structure_next(&store, &model, &clock)).unwrap();
    }
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap();
    let view = block_on(load_project(&store, notas.id)).unwrap();
    let texts = |v: &[Claim]| v.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
    assert_eq!(
        texts(&view.decisions),
        ["Banco: SQLite (Postgres era exagero para a migração)"]
    );
    assert_eq!(
        texts(&view.open_tasks),
        ["Enviar a proposta de ação ao João"]
    );

    clock.advance(60);
    block_on(undo_message(&store, &clock, third)).unwrap();
    let view = block_on(load_project(&store, notas.id)).unwrap();
    assert!(view.open_tasks.is_empty());
}
