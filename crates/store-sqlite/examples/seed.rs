//! Fills a notes file with many notes, to measure the programs on a large one:
//! `cargo run --release -p ibid-store-sqlite --example seed -- <db> <notes> <projects> [from]`.
//! Half of the notes go to the first project; every 50th note is very long, every 10th carries
//! an image, every 5th replaces an earlier item, and the first project has a repository with
//! 5,000 cached issues and pull requests.

use std::time::Instant;

use ibid_core::host::{HostItem, HostItemKind, HostState};
use ibid_core::ports::{Clock, Repos};
use ibid_core::testing::{FakeStructurer, FixedClock};
use ibid_core::usecases::{StructureOutcome, capture, create_project, structure_next};
use ibid_store_sqlite::SqliteStore;
use pollster::block_on;

const KINDS: [&str; 5] = ["decision", "task", "question", "fact", "idea"];
const WORDS: [&str; 12] = [
    "migração",
    "ação",
    "orçamento",
    "revisão",
    "domínio",
    "relatório",
    "lançamento",
    "formulário",
    "certificado",
    "reunião",
    "plantão",
    "integração",
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (db, notes, projects) = (
        &args[1],
        args[2].parse::<usize>().unwrap(),
        args[3].parse::<usize>().unwrap(),
    );
    let store = SqliteStore::open(std::path::Path::new(db)).unwrap();
    let clock = FixedClock::at("2025-01-01T09:00:00-03:00");
    let image: &[u8] = include_bytes!("../../../docs/img/chat.png");
    // A fourth argument continues a file already seeded: the note number to start from.
    let from = args.get(4).map_or(0, |a| a.parse::<usize>().unwrap());
    // The clock goes on from where the earlier run left it: each note is 10 minutes after the last.
    clock.advance(600 * from as i64);
    if from == 0 {
        let mut first = None;
        for p in 0..projects {
            let id = block_on(create_project(&store, &clock, &format!("projeto-{p:03}"))).unwrap();
            first.get_or_insert(id);
        }
        let repo = "acme/site".parse().unwrap();
        block_on(store.set_repo_link(first.unwrap(), &repo, true, clock.now())).unwrap();
        let issues: Vec<HostItem> = (1..=5000u32)
            .map(|i| HostItem {
                at: format!("acme/site#{i}").parse().unwrap(),
                kind: if i % 4 == 0 {
                    HostItemKind::PullRequest
                } else {
                    HostItemKind::Issue
                },
                title: format!(
                    "{} do portal quebra no caso {i}",
                    WORDS[i as usize % WORDS.len()]
                ),
                state: if i % 3 == 0 {
                    HostState::Closed
                } else {
                    HostState::Open
                },
                url: format!("https://github.com/acme/site/issues/{i}"),
                updated_at: clock.now(),
                closed_at: (i % 3 == 0).then(|| clock.now()),
            })
            .collect();
        block_on(store.put_host_items(&issues)).unwrap();
        block_on(store.set_last_read(&repo, clock.now())).unwrap();
    }
    let (mut stored, mut failed) = (0usize, 0usize);
    let start = Instant::now();
    let mut lap = Instant::now();
    for n in from..from + notes {
        let p = if n % 2 == 0 { 0 } else { n % projects };
        let w = WORDS[n % WORDS.len()];
        let body = if n % 50 == 0 {
            format!("{w} {n} ").repeat(400)
        } else {
            format!("sobre a {w} número {n}: não é só isso, o prazo mudou de novo")
        };
        let text = format!("{body} @Pessoa{} #projeto-{p:03}", n % 40);
        let images = if n % 10 == 0 {
            vec![("tela.png".to_owned(), image.to_vec())]
        } else {
            Vec::new()
        };
        block_on(capture(&store, &clock, &text, images)).unwrap();
        let relations = if n % 5 == 0 && n > 100 {
            r#"{"kind":"supersedes","from":"c1","to":"k1"}"#
        } else {
            ""
        };
        let reply = format!(
            r#"{{"claims":[{{"label":"c1","kind":"{}","text":"Item {n}a sobre a {w}: {}","entities":[{{"kind":"person","name":"Pessoa{}"}},{{"kind":"project","name":"projeto-{p:03}"}}],"due":null,"needs_answer":false}},{{"label":"c2","kind":"{}","text":"Item {n}b: a {w} continua de pé","entities":[{{"kind":"project","name":"projeto-{p:03}"}}],"due":null,"needs_answer":false}}],"relations":[{relations}],"question":null}}"#,
            KINDS[n % 5],
            if n % 50 == 0 {
                "texto longo ".repeat(60)
            } else {
                "curto".to_owned()
            },
            n % 40,
            KINDS[(n + 2) % 5],
        );
        let model = FakeStructurer::replying(vec![Ok(&reply)]);
        match block_on(structure_next(&store, &model, &clock)).unwrap() {
            StructureOutcome::Stored { .. } => stored += 1,
            _ => failed += 1,
        }
        clock.advance(600);
        if (n + 1) % 2000 == 0 {
            println!(
                "{} notes, last 2000 in {:.1}s",
                n + 1,
                lap.elapsed().as_secs_f32()
            );
            lap = Instant::now();
        }
    }
    println!(
        "total {:.1}s, organized {stored}, not organized {failed}",
        start.elapsed().as_secs_f32()
    );
}
