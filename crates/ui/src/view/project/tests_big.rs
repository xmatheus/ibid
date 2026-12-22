//! The page of a large project (10,000 items, 5,000 open issues) in the headless runtime: how many
//! elements its tree mounts and how long a frame takes to build and lay them out.

use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use ibid_core::card::CardLine;
use ibid_core::host::{HostItem, HostItemKind, HostState, ItemRef, RepoRef};
use ibid_core::ids::{ClaimId, DeviceId, EntityId, MessageId};
use ibid_core::model::{Author, Claim, ClaimKind, Entity, EntityKind};
use ibid_core::project_page::{ProjectPage, Section};
use ibid_core::project_view::HostItemView;
use ibid_core::state::Standing;

use crate::app::SIZE;
use crate::screens::project::ProjectScreen;
use crate::state::{Screen, State};
use crate::testing::{chat_state, rt_sized};

const KINDS: [ClaimKind; 5] = [
    ClaimKind::Decision,
    ClaimKind::Task,
    ClaimKind::Question,
    ClaimKind::Fact,
    ClaimKind::Idea,
];

fn t0() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-06-01T12:00:00Z")
        .unwrap()
        .to_utc()
}

/// `items` items of every kind (one in five undone) and `issues` open issues of `projeto-000`.
/// Every row is in the page, more than the worker reads (the first rows of each list): the view
/// must still build only the rows it shows.
pub(crate) fn big_page(items: usize, issues: usize) -> ProjectPage {
    let project = Entity {
        id: EntityId::new(t0()),
        kind: EntityKind::Project,
        name: "projeto-000".into(),
    };
    let lines: Vec<CardLine> = (0..items)
        .map(|i| {
            let at = t0() + Duration::minutes(i as i64);
            let standing = if i % 5 == 4 {
                Standing::Retracted
            } else {
                Standing::Current
            };
            CardLine {
                claim: Claim {
                    id: ClaimId::new(at),
                    device: DeviceId::new(at),
                    message: MessageId::new(at),
                    kind: KINDS[i % 5],
                    text: format!("revisão {i} da migração: não é só trocar o formulário da ação"),
                    entities: vec![project.id],
                    created_at: at,
                    due: None,
                    author: Author::User,
                    pending_on: None,
                },
                standing,
                projects: vec!["projeto-000".into()],
                project_ids: vec![project.id],
                people: vec![],
                replaces: vec![],
                concludes: vec![],
                replaced_by: None,
                concluded_by: None,
                ended_at: None,
                images: vec![],
            }
        })
        .collect();
    let repo = "org/projeto-000".parse::<RepoRef>().unwrap();
    let host_items = (0..issues)
        .map(|n| HostItemView {
            item: HostItem {
                at: ItemRef {
                    repo: repo.clone(),
                    number: n as u64 + 1,
                },
                kind: HostItemKind::Issue,
                title: format!("Integração do relatório número {n}"),
                state: HostState::Open,
                url: String::new(),
                updated_at: t0() - Duration::minutes(n as i64),
                closed_at: None,
            },
            citing: vec![],
        })
        .collect();
    let section = |kind: ClaimKind| {
        let of_kind = lines.iter().filter(|l| l.claim.kind == kind);
        let (listed, past): (Vec<CardLine>, Vec<CardLine>) = of_kind
            .cloned()
            .partition(|l| l.standing == Standing::Current);
        Section {
            kind,
            listed_n: listed.len(),
            replaced_n: 0,
            concluded_n: 0,
            undone_n: past.len(),
            listed,
            past,
        }
    };
    let newest_first = |keep: bool| {
        let mut out: Vec<CardLine> = lines
            .iter()
            .filter(|l| (l.standing == Standing::Current) == keep)
            .cloned()
            .collect();
        out.reverse();
        out
    };
    ProjectPage {
        created_at: project.id.at(),
        project,
        inbox: false,
        repos: vec![(repo, Some(t0()))],
        sections: KINDS.map(section),
        dated: newest_first(true),
        inactive: newest_first(false),
        open_issues: issues,
        open_prs: 0,
        host_items,
        recently_closed: vec![],
        closed_n: 0,
        stale: vec![],
        unorganized: vec![],
        cut: vec![],
        only_here: items,
        shared_elsewhere: 0,
        want: Default::default(),
    }
}

fn big_state(page: ProjectPage) -> State {
    let mut p = ProjectScreen::new(Some(page.project.id), page.project.name.clone());
    p.page = Some(page);
    p.answered = true;
    State {
        screen: Screen::Project(Box::new(p)),
        host_at: Some(1e9),
        ..chat_state(Default::default())
    }
}

/// Run by hand (`--ignored --nocapture`, in release for the frame budget): the numbers of the
/// report.
#[test]
#[ignore]
fn time_the_page_of_a_large_project() {
    let page = big_page(10_000, 5_000);
    let t = Instant::now();
    let mut rt = rt_sized(big_state(page), SIZE, true);
    let first = t.elapsed();
    let n = rt.elements().len();
    let mut frames = Vec::new();
    for _ in 0..5 {
        rt.update(|_, _| {});
        let t = Instant::now();
        rt.frame(0.016);
        frames.push(t.elapsed());
    }
    frames.sort();
    println!(
        "elements {n}; first two frames {:.1} ms; a rebuilt frame (median of 5) {:.1} ms",
        first.as_secs_f64() * 1e3,
        frames[2].as_secs_f64() * 1e3
    );
}

/// The keys the page mounted that start with `prefix`.
fn mounted(rt: &rune::Runtime<State>, prefix: &str) -> usize {
    rt.elements()
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(|k| k.starts_with(prefix)))
        .count()
}

#[test]
fn a_large_project_mounts_the_rows_of_a_page_not_those_of_the_project() {
    let rt = rt_sized(big_state(big_page(10_000, 5_000)), SIZE, false);
    let items = rt
        .elements()
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("row-") && k.len() == "row-".len() + 36)
        })
        .count();
    let issues = rt
        .elements()
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("issue-") && k.ends_with("-title"))
        })
        .count();
    assert!(items <= 5 * 4, "item rows mounted: {items}");
    assert!(issues <= 50, "issue rows mounted: {issues}");
    assert!(rt.find("host-more").is_some(), "the rest a click away");
    let all = rt.elements().len();
    assert!(all < 2_000, "elements mounted: {all}");
}

#[test]
fn opening_a_project_draws_its_head_and_skeleton_rows_while_the_worker_reads() {
    let page = big_page(40, 8);
    let id = page.project.id;
    let mut s = chat_state(Default::default());
    s.chat.shell.projects = vec![ibid_core::usecases::SidebarRow {
        id,
        name: "projeto-000".into(),
        open: 0,
        from_host: true,
        color: Default::default(),
    }];
    let (worker, inbox) = crate::worker::Worker::idle();
    s.worker = Some(worker);
    s.host_at = Some(1e9);
    let mut rt = rt_sized(s, SIZE, false);
    rt.update(move |s, tx| crate::nav::go(s, tx, crate::nav::Dest::Project(id)));
    rt.frame(0.0);
    // The window only asked: the read is the worker's.
    let seq = inbox
        .try_iter()
        .find_map(|(seq, job)| matches!(job, crate::worker::Job::Project(..)).then_some(seq))
        .expect("the page is asked of the worker");
    assert!(rt.find("page-head").is_some(), "the head is drawn at once");
    assert!(
        mounted(&rt, "page-skeleton-") >= 3,
        "skeleton rows while the page is read"
    );
    assert!(rt.find("page-rows").is_none());
    rt.update(move |s, _| crate::screens::project::landed(s, seq, Some(page)));
    rt.frame(0.0);
    assert_eq!(mounted(&rt, "page-skeleton-"), 0, "the rows replace them");
    assert!(rt.find("page-rows").is_some());
}
