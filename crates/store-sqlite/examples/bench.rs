//! Times the operations a large notes file makes slow, on a file the `seed` example filled:
//! `cargo run --release -p ibid-store-sqlite --example bench -- <db> [op...]`. Each read runs three
//! times and prints the median; `organize` captures and organizes one note per run (fake model).
//! Ops: organize (and what the worker reads after it), project, palette, deleted, timeline, bar, chain, exclude (excludes projeto-001..005
//! for good: run it on a copy).

use std::time::{Duration, Instant};

use ibid_core::model::EntityKind;
use ibid_core::palette::PaletteQuery;
use ibid_core::ports::{Clock, Since, Store};
use ibid_core::project_view::stale_notes;
use ibid_core::testing::{FakeStructurer, FixedClock};
use ibid_core::usecases::{
    capture, card_of, delete_project, deleted, edit_claim, find, item_page, project_page, sidebar,
    structure_next, timeline, timeline_from,
};
use ibid_store_sqlite::SqliteStore;
use pollster::block_on;

fn median(mut f: impl FnMut()) -> Duration {
    let mut runs: Vec<Duration> = (0..3)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed()
        })
        .collect();
    runs.sort();
    runs[1]
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let store = SqliteStore::open(std::path::Path::new(&args[1])).unwrap();
    let clock = FixedClock::at("2027-06-01T09:00:00-03:00");
    let ops: Vec<&str> = if args.len() > 2 {
        args[2..].iter().map(String::as_str).collect()
    } else {
        vec![
            "organize", "project", "inbox", "palette", "deleted", "timeline", "bar", "chain",
        ]
    };
    let project = |name: &str| {
        block_on(store.entity_by_name(EntityKind::Project, name))
            .unwrap()
            .unwrap()
            .id
    };
    for op in ops {
        match op {
            "organize" | "organize-many" => {
                let runs = if op == "organize" { 1 } else { 200 };
                let d = median(|| {
                    for _ in 0..runs {
                        let text = "sobre a migração número 7: não é só isso #projeto-000 @Pessoa3";
                        block_on(capture(&store, &clock, text, vec![])).unwrap();
                        let model = FakeStructurer::replying(vec![Ok(
                            r#"{"claims":[{"label":"c1","kind":"fact","text":"A migração mudou","entities":[{"kind":"project","name":"projeto-000"}],"due":null,"needs_answer":false}],"relations":[],"question":null}"#,
                        )]);
                        block_on(structure_next(&store, &model, &clock)).unwrap();
                        clock.advance(600);
                    }
                });
                if runs > 1 {
                    continue;
                }
                println!("organize one note: {}", ms(d));
                // What the window's worker reads after each organized note.
                let last = block_on(store.messages_before(None, 1)).unwrap()[0].id;
                let d = median(|| {
                    block_on(card_of(&store, last)).unwrap();
                });
                println!("after organizing, card_of: {}", ms(d));
                let d = median(|| {
                    block_on(stale_notes(&store)).unwrap();
                });
                println!("after organizing, stale_notes: {}", ms(d));
                let d = median(|| {
                    block_on(sidebar(&store)).unwrap();
                });
                println!("after organizing, sidebar: {}", ms(d));
                // What it reads now: the lines of the projects the note touched.
                let touched = [project("projeto-000")];
                let d = median(|| {
                    block_on(ibid_core::usecases::sidebar_rows(&store, &touched)).unwrap();
                });
                println!("after organizing, sidebar_rows of projeto-000: {}", ms(d));
            }
            "inbox" => {
                use ibid_core::model::INBOX_NAME;
                let Some(p) = block_on(store.entity_by_name(EntityKind::Project, INBOX_NAME))
                    .unwrap()
                    .map(|e| e.id)
                else {
                    println!("no «Notas sem projeto» in this file");
                    continue;
                };
                let n = block_on(store.claims_of_entity(p)).unwrap().len();
                let d = median(|| {
                    block_on(project_page(&store, p, clock.now(), &Default::default())).unwrap();
                });
                println!("project_page «Notas sem projeto» ({n} items): {}", ms(d));
            }
            "project" => {
                let p = project("projeto-000");
                use ibid_core::model::ClaimKind;
                use ibid_core::project_page::PageWant;
                use ibid_core::usecases::PageOrder;
                let wants = [
                    ("first page, by kind", PageWant::default()),
                    (
                        "by date",
                        PageWant {
                            order: PageOrder::ByDate,
                            ..Default::default()
                        },
                    ),
                    (
                        "«Mostrar mais» of tasks (54 rows)",
                        PageWant {
                            more: [(ClaimKind::Task, 50)].into(),
                            ..Default::default()
                        },
                    ),
                    (
                        "«não valem mais» of tasks open",
                        PageWant {
                            past_open: [ClaimKind::Task].into(),
                            ..Default::default()
                        },
                    ),
                    (
                        "issues «Mostrar mais» (100 rows)",
                        PageWant {
                            host_more: 50,
                            ..Default::default()
                        },
                    ),
                ];
                for (name, want) in wants {
                    let d = median(|| {
                        block_on(project_page(&store, p, clock.now(), &want)).unwrap();
                    });
                    println!("project_page projeto-000, {name}: {}", ms(d));
                }
                let d = median(|| {
                    block_on(store.outline_of_entity(p)).unwrap();
                });
                println!("  of which outline_of_entity: {}", ms(d));
                let d = median(|| {
                    block_on(sidebar(&store)).unwrap();
                });
                println!("sidebar: {}", ms(d));
            }
            "palette" => {
                let q = PaletteQuery {
                    text: "migração".into(),
                    person: None,
                };
                let d = median(|| {
                    block_on(find(&store, &q)).unwrap();
                });
                println!("palette «migração»: {}", ms(d));
                let p = block_on(store.entity_by_name(EntityKind::Person, "Pessoa3"))
                    .unwrap()
                    .unwrap()
                    .id;
                let q = PaletteQuery {
                    text: String::new(),
                    person: Some(p),
                };
                let d = median(|| {
                    block_on(find(&store, &q)).unwrap();
                });
                println!("palette person Pessoa3: {}", ms(d));
            }
            "deleted" => {
                let d = median(|| {
                    block_on(deleted(&store)).unwrap();
                });
                println!("deleted: {}", ms(d));
            }
            "bar" => {
                // The chat's scroll bar: the notes per day it reads at start and after each note,
                // and the page from an instant it reads when the thumb is let go.
                let tz = chrono::FixedOffset::west_opt(3 * 3600).unwrap();
                let d = median(|| {
                    block_on(store.notes_per_day(tz)).unwrap();
                });
                let days = block_on(store.notes_per_day(tz)).unwrap();
                println!("notes per day ({} days): {}", days.len(), ms(d));
                let mid = days[days.len() / 2].day;
                let at = mid
                    .and_hms_opt(0, 0, 0)
                    .unwrap()
                    .and_local_timezone(tz)
                    .unwrap()
                    .to_utc();
                let d = median(|| {
                    block_on(timeline_from(&store, Since::At(at), 50)).unwrap();
                });
                println!("page of 50 from {mid}: {}", ms(d));
            }
            "timeline" => {
                let d = median(|| {
                    block_on(timeline(&store, None, 50)).unwrap();
                });
                println!("timeline first 50: {}", ms(d));
                // Pages back through the whole chat, 50 cards at a time, as `load_older` does.
                let t = Instant::now();
                let (mut before, mut pages) = (None, 0);
                loop {
                    let cards = block_on(timeline(&store, before, 50)).unwrap();
                    let Some(first) = cards.first() else { break };
                    before = Some(first.message.id);
                    pages += 1;
                    if cards.len() < 50 {
                        break;
                    }
                }
                let all = t.elapsed();
                println!(
                    "timeline all {pages} pages: {} ({} per page)",
                    ms(all),
                    ms(all / pages.max(1))
                );
            }
            "chain" => {
                // A 50-step replacement chain on one item, then the panel of its last item.
                let c = block_on(
                    store
                        .claims_of_message(block_on(store.messages_before(None, 1)).unwrap()[0].id),
                )
                .unwrap();
                let mut id = c[0].id;
                for n in 0..50 {
                    id = block_on(edit_claim(
                        &store,
                        &clock,
                        id,
                        &format!("revisão {n} da ação"),
                    ))
                    .unwrap();
                    clock.advance(1);
                }
                let d = median(|| {
                    block_on(item_page(&store, id)).unwrap();
                });
                println!("item_page after a 50-step chain: {}", ms(d));
            }
            "exclude" => {
                for n in 1..=5 {
                    let p = project(&format!("projeto-{n:03}"));
                    let t = Instant::now();
                    block_on(delete_project(&store, &clock, p)).unwrap();
                    println!("exclude projeto-{n:03}: {}", ms(t.elapsed()));
                }
            }
            "parts" => {
                let p = project("projeto-000");
                let who = block_on(store.entity_by_name(EntityKind::Person, "Pessoa3"))
                    .unwrap()
                    .unwrap()
                    .id;
                let q = "migração número sobre isso projeto pessoa3";
                let d = median(|| {
                    block_on(store.search_text(q, ibid_core::ports::SearchMode::Any, 120)).unwrap();
                });
                println!("  search_text any: {}", ms(d));
                for (name, e) in [("projeto-000", p), ("Pessoa3", who)] {
                    let d = median(|| {
                        block_on(store.claims_of_entity_before(e, clock.now(), 0, 80)).unwrap();
                    });
                    println!("  claims_of_entity_before {name}: {}", ms(d));
                }
                let d = median(|| {
                    block_on(store.oldest_waiting()).unwrap();
                });
                println!("  oldest_waiting: {}", ms(d));
            }
            "page-parts" => {
                use ibid_core::ports::Repos;
                let p = project("projeto-000");
                let claims = block_on(store.claims_of_entity(p)).unwrap();
                let d = median(|| {
                    block_on(store.claims_of_entity(p)).unwrap();
                });
                println!("  claims_of_entity ({}): {}", claims.len(), ms(d));
                let ids: Vec<_> = claims.iter().map(|c| c.id).collect();
                let d = median(|| {
                    block_on(store.relations_touching(&ids)).unwrap();
                });
                println!("  relations_touching: {}", ms(d));
                let d = median(|| {
                    block_on(store.retractions()).unwrap();
                });
                println!("  retractions: {}", ms(d));
                let d = median(|| {
                    block_on(ibid_core::usecases::item_lines(&store, &claims)).unwrap();
                });
                println!("  item_lines (all): {}", ms(d));
                let d = median(|| {
                    block_on(ibid_core::usecases::item_lines(&store, &claims[..50])).unwrap();
                });
                println!("  item_lines (50): {}", ms(d));
                let repos = block_on(store.repos_of_project(p)).unwrap();
                let d = median(|| {
                    for r in &repos {
                        block_on(store.host_items(r)).unwrap();
                    }
                });
                println!("  host_items: {}", ms(d));
                let d = median(|| {
                    block_on(ibid_core::usecases::shared_with_live_projects(&store, p)).unwrap();
                });
                println!("  shared_with_live_projects: {}", ms(d));
            }
            other => panic!("unknown op {other}"),
        }
    }
}
