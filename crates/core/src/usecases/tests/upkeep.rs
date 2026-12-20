use super::timeline::{supersede, two_old_claims};
use super::*;
use crate::usecases::{
    gone, mark_cancelled, mark_internal, oldest_read, purge, purge_touches, retry, retryable,
    stalled,
};

#[test]
fn purge_touches_names_the_replacing_note_and_the_ones_coming_back_once_each() {
    let (store, clock) = setup();
    let [(a, x), (b, y)] = two_old_claims(&store, &clock);
    // `p` replaces an item of `a` and one of `b`; `c` replaces both items of `p`.
    let p = send(&store, &clock, "Troquei o banco e o prazo do #notas");
    let p1 = supersede(&store, &clock, p, "Banco: SQLite", x);
    let p2 = supersede(&store, &clock, p, "Prazo: segunda", y);
    let c = send(&store, &clock, "Voltei atrás no #notas");
    supersede(&store, &clock, c, "Banco: DuckDB", p1);
    supersede(&store, &clock, c, "Prazo: terça", p2);

    let mut touched = block_on(purge_touches(&store, p)).unwrap();
    touched.sort_by_key(|m| m.0);
    assert_eq!(touched, [a, b, c]);
}

#[test]
fn stalled_skips_invalid_and_internal_and_looks_only_at_the_newest() {
    let (store, clock) = setup();
    let whys = [
        StructureFailure::ProviderUnavailable,
        StructureFailure::InvalidResponse,
        StructureFailure::Timeout,
        StructureFailure::Internal,
        StructureFailure::ProviderLoggedOut,
        StructureFailure::ProviderOffline,
    ];
    let ids: Vec<MessageId> = whys
        .iter()
        .map(|why| {
            let id = send(&store, &clock, "nota não é só ação");
            block_on(store.set_message_state(id, MessageState::Unstructured(*why), clock.now()))
                .unwrap();
            id
        })
        .collect();
    send(&store, &clock, "migração na fila");
    assert_eq!(
        block_on(stalled(&store, 100)).unwrap(),
        vec![
            (ids[0], StructureFailure::ProviderUnavailable),
            (ids[2], StructureFailure::Timeout),
            (ids[4], StructureFailure::ProviderLoggedOut),
            (ids[5], StructureFailure::ProviderOffline),
        ]
    );
    assert_eq!(
        block_on(stalled(&store, 3)).unwrap(),
        vec![
            (ids[4], StructureFailure::ProviderLoggedOut),
            (ids[5], StructureFailure::ProviderOffline),
        ]
    );
}

#[test]
fn mark_internal_leaves_the_note_unorganized_by_an_ibid_error() {
    let (store, clock) = setup();
    let id = send(&store, &clock, "migração do banco");
    block_on(mark_internal(&store, &clock, id)).unwrap();
    assert_eq!(
        state(&store, id),
        MessageState::Unstructured(StructureFailure::Internal)
    );
}

#[test]
fn mark_cancelled_changes_only_a_note_still_waiting() {
    let (store, clock) = setup();
    let id = send(&store, &clock, "migração do banco");
    block_on(mark_cancelled(&store, &clock, id)).unwrap();
    let cancelled = MessageState::Unstructured(StructureFailure::Cancelled);
    assert_eq!(state(&store, id), cancelled);
    // Already organized (the answer arrived first): nothing changes.
    let done = send(&store, &clock, "água viva no #notas");
    block_on(store.set_message_state(done, MessageState::Structured, clock.now())).unwrap();
    block_on(mark_cancelled(&store, &clock, done)).unwrap();
    assert_eq!(state(&store, done), MessageState::Structured);
}

#[test]
fn a_cancelled_note_is_retryable_but_never_stalled() {
    let (store, clock) = setup();
    let id = send(&store, &clock, "não é só ação");
    block_on(mark_cancelled(&store, &clock, id)).unwrap();
    assert_eq!(block_on(retryable(&store, id)), Ok(true));
    assert_eq!(block_on(stalled(&store, 100)).unwrap(), vec![]);
    block_on(retry(&store, &clock, id)).unwrap();
    assert_eq!(state(&store, id), MessageState::Waiting);
}

#[test]
fn gone_is_true_only_after_a_purge() {
    let (store, clock) = setup();
    let id = send(&store, &clock, "água viva");
    assert_eq!(block_on(gone(&store, id)), Ok(false));
    block_on(purge(&store, &clock, id)).unwrap();
    assert_eq!(block_on(gone(&store, id)), Ok(true));
}

#[test]
fn oldest_read_is_none_when_a_repository_was_never_read() {
    let (store, _) = setup();
    let t = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().to_utc();
    let [a, b, c]: [RepoRef; 3] =
        ["acme/notas", "acme/site", "acme/novo"].map(|r| r.parse().unwrap());
    block_on(store.set_last_read(&a, t("2026-12-18T14:00:00Z"))).unwrap();
    block_on(store.set_last_read(&b, t("2026-12-18T12:00:00Z"))).unwrap();
    assert_eq!(
        block_on(oldest_read(&store, &[a.clone(), b.clone()])).unwrap(),
        Some(t("2026-12-18T12:00:00Z"))
    );
    assert_eq!(block_on(oldest_read(&store, &[a, c, b])).unwrap(), None);
}

#[test]
fn answer_and_dismiss_return_the_note_of_the_question() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION), Ok(QUESTION)]);
    let first = send(
        &store,
        &clock,
        "A reunião mudou, preciso remarcar a apresentação",
    );
    let second = send(&store, &clock, "Remarcar a migração também");
    let mut asked = Vec::new();
    for _ in 0..2 {
        let StructureOutcome::Stored {
            question: Some(q), ..
        } = block_on(structure_next(&store, &model, &clock)).unwrap()
        else {
            panic!("expected a question");
        };
        asked.push(q);
    }
    clock.advance(60);
    assert_eq!(
        block_on(answer(&store, &clock, asked[0], "Migração do banco")),
        Ok(first)
    );
    assert_eq!(block_on(dismiss(&store, &clock, asked[1])), Ok(second));
}
