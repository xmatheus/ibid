use super::*;
use crate::host::{HostItemKind, HostState};
use crate::ids::RelationId;
use crate::item_page::ItemAction;
use crate::model::{ClaimKind, RelationKind};
use crate::palette::{PALETTE_SCAN, PaletteQuery};
use crate::project_page::PageWant;
use crate::state::Standing;
use crate::usecases::{
    answer, card_of, find, inbox_id, item_lines, item_page, link_repo, move_claim, project_page,
    undo_message,
};

const SITE: &str = "site-institucional-da-cooperativa-2027";
const REPO: &str = "cooperativa-sul/site-institucional-da-cooperativa-2027";
const TOKENS: &str = "cooperativa-sul/design-tokens-portal";

fn project(store: &MemStore, clock: &FixedClock, name: &str) -> EntityId {
    clock.advance(60);
    let e = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Project,
        name: name.into(),
    };
    block_on(store.add_entity(&e)).unwrap();
    e.id
}

/// Kind, text, entities and the relation the item points to.
pub(super) type Spec<'a> = (
    ClaimKind,
    &'a str,
    &'a [EntityId],
    Option<(RelationKind, ClaimId)>,
);

/// A note organized by the model with the given items; returns the saved items.
pub(super) fn note(
    store: &MemStore,
    clock: &FixedClock,
    items: &[Spec],
    question: Option<&str>,
) -> Vec<Claim> {
    clock.advance(60);
    let now = clock.now();
    let text = items.first().map_or("nota", |i| i.1);
    let m = Message {
        id: MessageId::new(now),
        device: store.device(),
        text: text.into(),
        sent_at: now,
        attachments: vec![],
    };
    block_on(store.add_message(&m, &[])).unwrap();
    let q = question.map(|text| Question {
        id: QuestionId::new(now),
        message: m.id,
        text: text.into(),
        options: vec![],
    });
    let claims: Vec<Claim> = items
        .iter()
        .map(|(kind, text, entities, _)| Claim {
            id: ClaimId::new(now),
            device: store.device(),
            message: m.id,
            kind: *kind,
            text: (*text).into(),
            entities: entities.to_vec(),
            created_at: now,
            due: None,
            author: fake_author(),
            pending_on: q.as_ref().map(|q| q.id),
        })
        .collect();
    let relations = items
        .iter()
        .zip(&claims)
        .filter_map(|((.., rel), c)| {
            rel.map(|(kind, to)| Relation {
                id: RelationId::new(now),
                kind,
                from: c.id,
                to,
                message: m.id,
                created_at: now,
            })
        })
        .collect();
    let next = if q.is_some() {
        MessageState::AwaitingAnswer
    } else {
        MessageState::Structured
    };
    block_on(store.commit_batch(&StructureBatch {
        message: m.id,
        claims: claims.clone(),
        new_entities: vec![],
        relations,
        question: q,
        retractions: vec![],
        answers: None,
        next,
        at: now,
    }))
    .unwrap();
    claims
}

pub(super) fn one(
    store: &MemStore,
    clock: &FixedClock,
    kind: ClaimKind,
    text: &str,
    entities: &[EntityId],
    rel: Option<(RelationKind, ClaimId)>,
) -> Claim {
    note(store, clock, &[(kind, text, entities, rel)], None).remove(0)
}

fn host(at: &str, state: HostState, closed: Option<DateTime<Utc>>) -> HostItem {
    HostItem {
        at: at.parse().unwrap(),
        kind: HostItemKind::PullRequest,
        title: "Remove o Google Analytics e adota o Plausible".into(),
        state,
        url: String::new(),
        updated_at: closed.unwrap_or_else(|| {
            DateTime::parse_from_rfc3339("2026-12-01T00:00:00Z")
                .unwrap()
                .to_utc()
        }),
        closed_at: closed,
    }
}

/// The data of the board `projeto/01`: 9 decisions (one pending) and 3 replaced, 14 open
/// tasks, 9 completed and 1 undone, 5 doubts, 7 facts and 2 replaced, 2 ideas, the note not yet
/// organized, PR #43 that came in after the task citing it and two repositories read.
fn board() -> (MemStore, FixedClock, EntityId, ClaimId) {
    let (store, clock) = setup();
    let site = project(&store, &clock, SITE);
    let other = project(&store, &clock, "relatórios trimestrais");
    for repo in [REPO, TOKENS] {
        block_on(link_repo(&store, &clock, site, &repo.parse().unwrap())).unwrap();
    }
    let pr = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::PullRequest,
        name: format!("{REPO}#43"),
    };
    block_on(store.add_entity(&pr)).unwrap();
    use ClaimKind::*;
    let s: &[EntityId] = &[site];
    for i in 0..3 {
        let old = one(
            &store,
            &clock,
            Decision,
            &format!("Lançamento em fevereiro {i}"),
            s,
            None,
        );
        one(
            &store,
            &clock,
            Decision,
            &format!("Lançamento passa para março {i}"),
            s,
            Some((RelationKind::Supersedes, old.id)),
        );
    }
    for i in 0..5 {
        one(
            &store,
            &clock,
            Decision,
            &format!("O formulário antigo continua no ar {i}"),
            s,
            None,
        );
    }
    note(
        &store,
        &clock,
        &[(Decision, "Prazo do jurídico passa para 22/01", s, None)],
        Some("O prazo de 15/01 também muda?"),
    );
    let ga = one(
        &store,
        &clock,
        Task,
        "Remover o Google Analytics de todas as páginas",
        &[site, pr.id],
        None,
    );
    for i in 0..13 {
        one(
            &store,
            &clock,
            Task,
            &format!("Renovar o domínio {i}"),
            s,
            None,
        );
    }
    for i in 0..9 {
        let t = one(
            &store,
            &clock,
            Task,
            &format!("Marcar a sessão de fotos {i}"),
            s,
            None,
        );
        one(
            &store,
            &clock,
            Fact,
            &format!("As fotos {i} ficaram ótimas"),
            &[],
            Some((RelationKind::Concludes, t.id)),
        );
    }
    let undone = note(
        &store,
        &clock,
        &[(
            Task,
            "Trocar a fonte do site pela da identidade nova",
            s,
            None,
        )],
        None,
    );
    clock.advance(60);
    block_on(undo_message(&store, &clock, undone[0].message)).unwrap();
    for i in 0..5 {
        one(
            &store,
            &clock,
            Question,
            &format!("Quem aprova os textos da transparência? {i}"),
            s,
            None,
        );
    }
    for i in 0..2 {
        let old = one(
            &store,
            &clock,
            Fact,
            &format!("O João cuida da adesão {i}"),
            s,
            None,
        );
        one(
            &store,
            &clock,
            Fact,
            &format!("O João Pedro assume a página de adesão {i}"),
            s,
            Some((RelationKind::Supersedes, old.id)),
        );
    }
    for i in 0..5 {
        one(
            &store,
            &clock,
            Fact,
            &format!("O registro.br manda o boleto para o email antigo {i}"),
            s,
            None,
        );
    }
    for i in 0..2 {
        one(
            &store,
            &clock,
            Idea,
            &format!("Publicar as atas em texto {i}"),
            s,
            None,
        );
    }
    // Item from another project: it does not count.
    one(&store, &clock, Idea, "Ação em lote", &[other], None);
    let failed = |text: &str| {
        let id = send(&store, &clock, text);
        block_on(store.set_message_state(
            id,
            MessageState::Unstructured(StructureFailure::ProviderUnavailable),
            clock.now(),
        ))
        .unwrap();
        id
    };
    failed(&format!("orçamento da Locaweb chegou, 3x o atual #{SITE}"));
    failed("orçamento da gráfica, não é só papel #\"relatórios trimestrais\"");
    failed("sem marca nenhuma, não é só ação");
    // The PR came in after the task that cites it; the issue closed more than 7 days before the
    // read.
    clock.advance(3600);
    let merged = clock.now();
    block_on(store.put_host_items(&[
        host(&format!("{REPO}#43"), HostState::Merged, Some(merged)),
        host(&format!("{REPO}#41"), HostState::Open, None),
        host(
            &format!("{REPO}#30"),
            HostState::Closed,
            Some(merged - chrono::Duration::days(8)),
        ),
        host(&format!("{TOKENS}#12"), HostState::Open, None),
    ]))
    .unwrap();
    clock.advance(60);
    block_on(store.set_last_read(&REPO.parse().unwrap(), clock.now())).unwrap();
    clock.advance(60);
    block_on(store.set_last_read(&TOKENS.parse().unwrap(), clock.now())).unwrap();
    (store, clock, site, ga.id)
}

#[test]
fn project_page_of_the_board() {
    let (store, clock, site, ga) = board();
    let want = PageWant {
        closed_open: true,
        ..Default::default()
    };
    let p = block_on(project_page(&store, site, clock.now(), &want))
        .unwrap()
        .unwrap();
    assert_eq!(p.project.name, SITE);
    assert!(!p.inbox);
    assert_eq!(p.created_at, site.at());
    let count =
        |s: &crate::project_page::Section| (s.listed_n, s.replaced_n, s.concluded_n, s.undone_n);
    let counts: Vec<_> = p.sections.iter().map(count).collect();
    assert_eq!(
        counts,
        [
            (9, 3, 0, 0),
            (14, 0, 9, 1),
            (5, 0, 0, 0),
            (7, 2, 0, 0),
            (2, 0, 0, 0)
        ]
    );
    let waiting: Vec<&str> = p.sections[0]
        .listed
        .iter()
        .filter(|l| matches!(l.standing, Standing::Pending(_)))
        .map(|l| l.claim.text.as_str())
        .collect();
    assert_eq!(waiting, ["Prazo do jurídico passa para 22/01"]);
    // The rows of a page: the first of each section, and what no longer holds only when open.
    let shown: Vec<usize> = p.sections.iter().map(|s| s.listed.len()).collect();
    assert_eq!(shown, [4, 4, 4, 4, 2]);
    assert!(p.sections.iter().all(|s| s.past.is_empty()));
    let unorganized: Vec<&str> = p.unorganized.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        unorganized,
        [format!("orçamento da Locaweb chegou, 3x o atual #{SITE}")]
    );
    let stale: Vec<(ClaimId, String)> = p
        .stale
        .iter()
        .map(|(c, i)| (*c, i.at.to_string()))
        .collect();
    assert_eq!(stale, [(ga, format!("{REPO}#43"))]);
    let read_repo = clock.now() - chrono::Duration::seconds(60);
    assert_eq!(
        p.repos,
        [
            (REPO.parse().unwrap(), Some(read_repo)),
            (TOKENS.parse().unwrap(), Some(clock.now())),
        ]
    );
    let open: Vec<String> = p.host_items.iter().map(|h| h.item.at.to_string()).collect();
    assert_eq!(open.len(), 2);
    assert_eq!((p.open_issues, p.open_prs), (0, 2));
    let closed: Vec<String> = p.recently_closed.iter().map(|i| i.at.to_string()).collect();
    assert_eq!(closed, [format!("{REPO}#43")]);
    assert_eq!(p.closed_n, 1);
}

#[test]
fn project_page_of_the_inbox_and_of_no_project() {
    let (store, clock) = setup();
    assert_eq!(block_on(inbox_id(&store)), Ok(None));
    let inbox = project(&store, &clock, INBOX_NAME);
    one(
        &store,
        &clock,
        ClaimKind::Task,
        "Ligar para o João sobre a migração",
        &[inbox],
        None,
    );
    assert_eq!(block_on(inbox_id(&store)), Ok(Some(inbox)));
    let p = block_on(project_page(
        &store,
        inbox,
        clock.now(),
        &PageWant::default(),
    ))
    .unwrap()
    .unwrap();
    assert!(p.inbox);
    assert!(p.repos.is_empty());
    assert_eq!(p.sections[1].listed.len(), 1);
    assert_eq!(
        block_on(project_page(
            &store,
            EntityId::new(clock.now()),
            clock.now(),
            &PageWant::default()
        )),
        Ok(None)
    );
    // A person is not a project.
    let person = Entity {
        id: EntityId::new(clock.now()),
        kind: EntityKind::Person,
        name: "João".into(),
    };
    block_on(store.add_entity(&person)).unwrap();
    assert_eq!(
        block_on(project_page(
            &store,
            person.id,
            clock.now(),
            &PageWant::default()
        )),
        Ok(None)
    );
}

#[test]
fn item_lines_are_the_lines_of_card_of() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let old = one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: Postgres",
        &[notas],
        None,
    );
    let both = note(
        &store,
        &clock,
        &[
            (
                ClaimKind::Decision,
                "Banco: SQLite, não é só migração",
                &[notas],
                Some((RelationKind::Supersedes, old.id)),
            ),
            (ClaimKind::Task, "Revisar a migração", &[], None),
        ],
        None,
    );
    for m in [old.message, both[0].message] {
        let card = block_on(card_of(&store, m)).unwrap().unwrap();
        let claims = block_on(store.claims_of_message(m)).unwrap();
        assert_eq!(block_on(item_lines(&store, &claims)).unwrap(), card.lines);
    }
    // Order of arrival, and the retracted ones too.
    block_on(undo_message(&store, &clock, both[0].message)).unwrap();
    let lines = block_on(item_lines(
        &store,
        &[both[1].clone(), old.clone(), both[0].clone()],
    ))
    .unwrap();
    let got: Vec<(&str, Standing)> = lines
        .iter()
        .map(|l| (l.claim.text.as_str(), l.standing))
        .collect();
    assert_eq!(
        got,
        [
            ("Revisar a migração", Standing::Retracted),
            ("Banco: Postgres", Standing::Current),
            ("Banco: SQLite, não é só migração", Standing::Retracted),
        ]
    );
}

#[test]
fn item_page_of_a_pending_item_waits_on_the_open_question() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let claims = note(
        &store,
        &clock,
        &[(
            ClaimKind::Decision,
            "Prazo do jurídico passa para 22/01",
            &[notas],
            None,
        )],
        Some("O prazo de 15/01 também muda?"),
    );
    let page = block_on(item_page(&store, claims[0].id)).unwrap().unwrap();
    assert_eq!(
        page.waits_on.map(|q| q.text),
        Some("O prazo de 15/01 também muda?".into())
    );
    assert!(page.actions.is_empty());
    assert_eq!(page.origin.id, claims[0].message);
    assert_eq!(page.line.claim, claims[0]);
    assert_eq!(
        block_on(item_page(&store, ClaimId::new(clock.now()))),
        Ok(None)
    );
}

#[test]
fn item_page_offers_only_what_core_accepts() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let task = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a migração",
        &[notas],
        None,
    );
    let page = block_on(item_page(&store, task.id)).unwrap().unwrap();
    assert_eq!(
        page.actions,
        [
            ItemAction::Complete,
            ItemAction::Move,
            ItemAction::Edit,
            ItemAction::Undo
        ]
    );
    // Undo acts on the item alone: another item of the note replaced by another note does not
    // block.
    let pair = note(
        &store,
        &clock,
        &[
            (ClaimKind::Fact, "A ação ficou pronta", &[notas], None),
            (ClaimKind::Decision, "Banco: Postgres", &[notas], None),
        ],
        None,
    );
    one(
        &store,
        &clock,
        ClaimKind::Decision,
        "Banco: SQLite",
        &[notas],
        Some((RelationKind::Supersedes, pair[1].id)),
    );
    let page = block_on(item_page(&store, pair[0].id)).unwrap().unwrap();
    assert_eq!(
        page.actions,
        [ItemAction::Move, ItemAction::Edit, ItemAction::Undo]
    );
    // Without a project, move (and edit, offered where move is) is refused: it does not show.
    let loose = one(&store, &clock, ClaimKind::Idea, "Atas em texto", &[], None);
    let page = block_on(item_page(&store, loose.id)).unwrap().unwrap();
    assert_eq!(page.actions, [ItemAction::Undo]);
    // Undone: redo.
    block_on(undo_message(&store, &clock, task.message)).unwrap();
    let page = block_on(item_page(&store, task.id)).unwrap().unwrap();
    assert_eq!(page.actions, [ItemAction::Redo]);
    assert_eq!(page.steps[0].what, crate::item_page::Step::Undone);
}

#[test]
fn item_page_of_an_answered_item_waits_on_nothing() {
    let (store, clock) = setup();
    let model = replying(&[Ok(QUESTION)]);
    let (msg, q) = asked(&store, &clock, &model);
    let pending = block_on(store.claims_of_message(msg))
        .unwrap()
        .into_iter()
        .find(|c| c.pending_on.is_some())
        .unwrap();
    clock.advance(60);
    block_on(answer(&store, &clock, q, "a da migração")).unwrap();
    // Answered, before the answer is organized.
    let page = block_on(item_page(&store, pending.id)).unwrap().unwrap();
    assert_eq!(page.waits_on, None);
    assert!(
        page.steps.iter().any(|s| s.what
            == crate::item_page::Step::Answered("a da migração".into())
            && s.at == clock.now()),
        "{:?}",
        page.steps
    );
}

#[test]
fn search_lists_a_moved_item_once() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    let other_project = project(&store, &clock, "migração");
    let t = one(
        &store,
        &clock,
        ClaimKind::Task,
        "Revisar a ação",
        &[notas],
        None,
    );
    clock.advance(60);
    let copy = block_on(move_claim(&store, &clock, t.id, notas, other_project)).unwrap();
    let q = PaletteQuery {
        text: "acao".into(),
        ..Default::default()
    };
    let found = block_on(find(&store, &q)).unwrap();
    let ids: Vec<ClaimId> = found.items.iter().map(|l| l.claim.id).collect();
    assert_eq!(ids, [copy]);
    assert_eq!(found.total, 1);
}

#[test]
fn search_is_capped_only_when_the_scan_cut_something() {
    let (store, clock) = setup();
    let notas = block_on(store.entity_by_name(EntityKind::Project, "notas"))
        .unwrap()
        .unwrap()
        .id;
    for i in 0..PALETTE_SCAN {
        one(
            &store,
            &clock,
            ClaimKind::Idea,
            &format!("migração {i}"),
            &[notas],
            None,
        );
    }
    let q = PaletteQuery {
        text: "migracao".into(),
        ..Default::default()
    };
    let found = block_on(find(&store, &q)).unwrap();
    assert_eq!((found.total, found.capped), (PALETTE_SCAN, false));
    one(
        &store,
        &clock,
        ClaimKind::Idea,
        "migração a mais",
        &[notas],
        None,
    );
    let found = block_on(find(&store, &q)).unwrap();
    assert_eq!((found.total, found.capped), (PALETTE_SCAN, true));
}

#[test]
fn recently_closed_counts_from_now_not_from_the_reading() {
    let (store, clock) = setup();
    let site = project(&store, &clock, SITE);
    let repo: RepoRef = REPO.parse().unwrap();
    block_on(link_repo(&store, &clock, site, &repo)).unwrap();
    clock.advance(30 * 24 * 3600);
    let now = clock.now();
    let read = now - chrono::Duration::days(21);
    let old = host(
        &format!("{REPO}#40"),
        HostState::Closed,
        Some(read - chrono::Duration::days(4)),
    );
    block_on(store.put_host_items(&[old])).unwrap();
    block_on(store.set_last_read(&repo, read)).unwrap();
    let p = block_on(project_page(&store, site, now, &PageWant::default()))
        .unwrap()
        .unwrap();
    assert_eq!(p.recently_closed, vec![], "closed 25 days ago");
}

#[test]
fn a_cut_read_tells_the_page_how_many_it_shows_of_how_many() {
    use crate::host::Capped;
    use crate::project_page::CutList;
    let (store, clock) = setup();
    let site = project(&store, &clock, SITE);
    let repo: RepoRef = REPO.parse().unwrap();
    block_on(link_repo(&store, &clock, site, &repo)).unwrap();
    let items: Vec<HostItem> = (1..=3)
        .map(|n| host(&format!("{REPO}#{n}"), HostState::Open, None))
        .chain([host(
            &format!("{REPO}#4"),
            HostState::Closed,
            Some(clock.now()),
        )])
        .collect();
    block_on(store.put_host_items(&items)).unwrap();
    let page = |store: &MemStore| {
        block_on(project_page(store, site, clock.now(), &PageWant::default()))
            .unwrap()
            .unwrap()
    };
    assert_eq!(page(&store).cut, []);
    block_on(store.set_read_cap(&repo, Some(Capped { open: Some(412) }))).unwrap();
    assert_eq!(
        page(&store).cut,
        [CutList {
            repo: repo.clone(),
            shown: 3,
            open: Some(412)
        }]
    );
}

/// The step «PR #43 mesclado» says when GitHub was read: the repository's last read.
#[test]
fn the_github_step_of_the_history_carries_the_read_instant() {
    use crate::item_page::{Step, Who};
    let (store, clock, _, ga) = board();
    let page = block_on(item_page(&store, ga)).unwrap().unwrap();
    let read_repo = clock.now() - chrono::Duration::seconds(60);
    let host: Vec<&Who> = page
        .steps
        .iter()
        .filter(|s| matches!(s.what, Step::HostClosed(_)))
        .map(|s| &s.who)
        .collect();
    assert_eq!(
        host,
        [&Who::HostRead {
            read_at: Some(read_repo)
        }]
    );
}
