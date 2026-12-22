use super::*;
use crate::usecases::{
    TodoGroup, TodoWant, conclude_item, create_project, delete_project, todo, todo_due,
};
use chrono::NaiveDate;

fn day(d: &str) -> NaiveDate {
    d.parse().unwrap()
}

/// One note with one item of `projects`.
fn note(store: &MemStore, clock: &FixedClock, item: (&str, &str, Option<&str>), projects: &[&str]) {
    let (kind, text, due) = item;
    let entities: Vec<String> = projects
        .iter()
        .map(|p| format!(r#"{{"kind":"project","name":"{p}"}}"#))
        .collect();
    let due = due.map_or("null".into(), |d| format!("\"{d}\""));
    let reply = format!(
        r#"{{"claims":[{{"label":"c1","kind":"{kind}","text":"{text}","entities":[{}],"due":{due},"needs_answer":false}}],"relations":[],"question":null}}"#,
        entities.join(",")
    );
    send(store, clock, text);
    block_on(structure_next(store, &replying(&[Ok(&reply)]), clock)).unwrap();
}

fn seen(store: &MemStore, want: &TodoWant) -> Vec<(TodoGroup, usize, Vec<String>)> {
    block_on(todo(store, want))
        .unwrap()
        .into_iter()
        .map(|s| {
            let texts = s.rows.into_iter().map(|l| l.claim.text).collect();
            (s.group, s.total, texts)
        })
        .collect()
}

#[test]
fn open_tasks_come_by_due_date_and_questions_last() {
    let (store, clock) = setup();
    let api = block_on(create_project(&store, &clock, "api")).unwrap();
    let today = day("2026-12-18");
    for (item, projects) in [
        (("task", "Venceu ontem", Some("2026-12-17")), &["notas"][..]),
        (("task", "Venceu há dias", Some("2026-12-10")), &["api"]),
        (
            ("task", "É hoje, nos dois", Some("2026-12-18")),
            &["notas", "api"],
        ),
        (("task", "Em 7 dias", Some("2026-12-25")), &["notas"]),
        (("task", "Em 8 dias", Some("2026-12-26")), &["notas"]),
        (("task", "Sem prazo nem projeto", None), &[]),
        (("question", "Qual é a migração?", None), &["notas"]),
        (("decision", "Não é pendência", None), &["notas"]),
    ] {
        note(&store, &clock, item, projects);
    }
    let all = TodoWant {
        closed: Default::default(),
        ..TodoWant::counts(today)
    };
    let texts = |v: &[&str]| v.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    assert_eq!(
        seen(&store, &all),
        [
            (
                TodoGroup::Overdue,
                2,
                texts(&["Venceu há dias", "Venceu ontem"])
            ),
            (TodoGroup::Today, 1, texts(&["É hoje, nos dois"])),
            (TodoGroup::Week, 1, texts(&["Em 7 dias"])),
            (TodoGroup::Later, 1, texts(&["Em 8 dias"])),
            (TodoGroup::NoDue, 1, texts(&["Sem prazo nem projeto"])),
            (TodoGroup::Questions, 1, texts(&["Qual é a migração?"])),
        ]
    );
    // The sidebar's read counts the same and reads no row.
    let counts = block_on(todo(&store, &TodoWant::counts(today))).unwrap();
    assert_eq!(todo_due(&counts), 3);
    assert!(counts.iter().all(|s| s.rows.is_empty()));

    // Completed leaves; an excluded project takes only what is its alone.
    let first = block_on(todo(&store, &all)).unwrap()[0].rows[1].claim.id;
    block_on(conclude_item(&store, &clock, first)).unwrap();
    block_on(delete_project(&store, &clock, api)).unwrap();
    let left = seen(&store, &all);
    assert_eq!(left[0], (TodoGroup::Today, 1, texts(&["É hoje, nos dois"])));
}

#[test]
fn a_group_reads_its_first_rows_and_a_waiting_item_counts() {
    let (store, clock) = setup();
    for n in 0..6 {
        note(
            &store,
            &clock,
            ("task", &format!("Ação {n}"), None),
            &["notas"],
        );
    }
    send(&store, &clock, "a ação que espera #notas");
    let reply = r#"{"claims":[{"label":"c1","kind":"task","text":"Ação que espera","entities":[{"kind":"project","name":"notas"}],"due":null,"needs_answer":true}],"relations":[],"question":{"text":"Qual prazo?","options":["hoje","amanhã"]}}"#;
    block_on(structure_next(&store, &replying(&[Ok(reply)]), &clock)).unwrap();
    let mut want = TodoWant {
        closed: Default::default(),
        ..TodoWant::counts(day("2026-12-18"))
    };
    let got = seen(&store, &want);
    assert_eq!((got[0].1, got[0].2.len()), (7, 4));
    assert_eq!(got[0].2[0], "Ação que espera");
    want.more.insert(TodoGroup::NoDue, 3);
    assert_eq!(seen(&store, &want)[0].2.len(), 7);
}
