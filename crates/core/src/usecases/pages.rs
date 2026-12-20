//! What the project page, the item panel and the palette search read.

use super::outline::{Judged, judge, reach};
use super::{
    ItemError, PageOrder, conclude_plan, in_force, item_lines, reopen_plan, restore_plan,
    retract_plan, sidebar_row, standings, unreplace_plan,
};
use crate::card::CardLine;
use crate::fold::fold;
use crate::host::{HostItem, ItemRef, RepoRef, item_ref_of, stale};
use crate::ids::{ClaimId, EntityId};
use crate::item_page::{HistoryParts, ItemAction, ItemPage, actions, copied_away, history};
use crate::model::{Claim, ClaimKind, Entity, EntityKind, INBOX_NAME, Message, MessageState};
use crate::palette::{Found, PALETTE_NAMES, PALETTE_ROWS, PALETTE_SCAN, PaletteQuery, matches};
use crate::ports::{Clock, Repos, SearchMode, Store, StoreError};
use crate::project_page::{CutList, KINDS, PageGroup, PageWant, ProjectPage, Section, groups};
use crate::project_view::HostItemView;
use crate::state::Standing;
use crate::tags::{TagKind, tag_name, tag_spans};
use chrono::{DateTime, Duration, Utc};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Among how many recent notes the page looks for those left unorganized.
const UNORGANIZED_SCAN: usize = 200;
/// Up to how many days before the read a closed issue or PR still counts as recent.
const RECENT_DAYS: i64 = 7;

/// The project page; None if there is no project with that id. Every item is judged from the
/// outline (`Store::outline_of_entity`) for the counts; only the rows `want` shows are read whole.
pub async fn project_page<S: Store + Repos>(
    store: &S,
    project: EntityId,
    now: DateTime<Utc>,
    want: &PageWant,
) -> Result<Option<ProjectPage>, StoreError> {
    let Some(entity) = store
        .entity(project)
        .await?
        .filter(|e| e.kind == EntityKind::Project)
    else {
        return Ok(None);
    };
    let seen = super::standing::retractions_seen(store).await?;
    let j = judge(store, project, &seen).await?;
    let o = &j.outline;
    let g = groups(o, &j.standing, &j.copied);
    let want = match want.reveal.and_then(|id| o.iter().position(|x| x.id == id)) {
        Some(pos) => want.revealing(&g, o, pos),
        None => want.clone(),
    };
    // The positions of the rows in view, list by list.
    let by_kind = want.order == PageOrder::ByKind;
    let mut shown: [(Vec<usize>, Vec<usize>); 5] = Default::default();
    for (k, kind) in KINDS.into_iter().enumerate() {
        if !by_kind || want.collapsed.contains(&PageGroup::Kind(kind)) {
            continue;
        }
        shown[k].0 = g.listed[k]
            .iter()
            .take(want.listed(kind))
            .copied()
            .collect();
        if want.past_open.contains(&kind) {
            shown[k].1 = g.past(k).take(want.past(kind)).collect();
        }
    }
    let mut dated = Vec::new();
    let mut inactive = Vec::new();
    if !by_kind {
        dated = g.dated(o);
        dated.truncate(want.dated());
        if want.inactive_open {
            inactive = g.inactive(o);
            inactive.truncate(want.inactive());
        }
    }
    let mut whole: Vec<usize> = shown
        .iter()
        .flat_map(|(a, b)| a.iter().chain(b))
        .chain(&dated)
        .chain(&inactive)
        .copied()
        .collect();
    whole.sort_unstable();
    whole.dedup();
    let mut claims = Vec::with_capacity(whole.len());
    for &i in &whole {
        claims.extend(store.claim(o[i].id).await?);
    }
    let lines: HashMap<ClaimId, CardLine> = item_lines(store, &claims)
        .await?
        .into_iter()
        .map(|l| (l.claim.id, l))
        .collect();
    let rows = |v: &[usize]| -> Vec<CardLine> {
        v.iter()
            .filter_map(|&i| lines.get(&o[i].id).cloned())
            .collect()
    };
    let sections = std::array::from_fn(|k| Section {
        kind: KINDS[k],
        listed: rows(&shown[k].0),
        listed_n: g.listed[k].len(),
        replaced_n: g.replaced[k].len(),
        concluded_n: g.concluded[k].len(),
        undone_n: g.undone[k].len(),
        past: rows(&shown[k].1),
    });
    let host = host_part(store, project, now, &want, &j).await?;
    let stale = stale_of(store, lines.values()).await?;
    let (only_here, shared_elsewhere) = reach(store, &j, project).await?;
    Ok(Some(ProjectPage {
        inbox: inbox_id(store).await? == Some(entity.id),
        created_at: entity.id.at(),
        unorganized: unorganized(store, &entity).await?,
        project: entity,
        repos: host.repos,
        sections,
        dated: rows(&dated),
        inactive: rows(&inactive),
        host_items: host.open,
        open_issues: host.issues,
        open_prs: host.prs,
        recently_closed: host.closed,
        closed_n: host.closed_n,
        stale,
        cut: host.cut,
        only_here,
        shared_elsewhere,
        want,
    }))
}

/// The issues and PRs part of a page.
struct HostPart {
    repos: Vec<(RepoRef, Option<DateTime<Utc>>)>,
    open: Vec<HostItemView>,
    issues: usize,
    prs: usize,
    closed: Vec<HostItem>,
    closed_n: usize,
    cut: Vec<CutList>,
}

/// The counts of every linked repository and the first rows of what the page shows: open, most
/// recently updated first (tie: the repositories' order), each with the current items of the
/// project that cite it; closed in the last `RECENT_DAYS`, most recently closed first.
async fn host_part<S: Store + Repos>(
    store: &S,
    project: EntityId,
    now: DateTime<Utc>,
    want: &PageWant,
    j: &Judged,
) -> Result<HostPart, StoreError> {
    let open_group = !want.collapsed.contains(&PageGroup::Host);
    let open_n = if open_group { want.host() } else { 0 };
    let closed_n = if open_group && want.closed_open {
        want.closed()
    } else {
        0
    };
    let mut part = HostPart {
        repos: Vec::new(),
        open: Vec::new(),
        issues: 0,
        prs: 0,
        closed: Vec::new(),
        closed_n: 0,
        cut: Vec::new(),
    };
    let mut open = Vec::new();
    for repo in store.repos_of_project(project).await? {
        let read = store.last_read(&repo).await?;
        let sum = store
            .host_summary(&repo, now - Duration::days(RECENT_DAYS), open_n, closed_n)
            .await?;
        if let Some(c) = store.read_cap(&repo).await? {
            part.cut.push(CutList {
                repo: repo.clone(),
                shown: sum.issues + sum.prs,
                open: c.open,
            });
        }
        part.issues += sum.issues;
        part.prs += sum.prs;
        part.closed_n += sum.closed_n;
        open.extend(sum.open);
        part.closed.extend(sum.closed);
        part.repos.push((repo, read));
    }
    // Several repositories: each one's order only holds within it.
    open.sort_by_key(|i| Reverse((i.updated_at, i.at.number)));
    open.truncate(open_n);
    part.closed.sort_by_key(|i| Reverse(i.closed_at));
    part.closed.truncate(closed_n);
    for item in open {
        part.open.push(HostItemView {
            citing: citing(store, &item.at, j).await?,
            item,
        });
    }
    Ok(part)
}

/// The current items of the project that cite `at`, in the order of `project_view`: by kind, tasks
/// by due date, the rest from the oldest.
async fn citing<S: Store>(store: &S, at: &ItemRef, j: &Judged) -> Result<Vec<Claim>, StoreError> {
    let mut out: Vec<(usize, Claim)> = Vec::new();
    let name = at.to_string();
    for kind in [EntityKind::Issue, EntityKind::PullRequest] {
        let Some(e) = store.entity_by_name(kind, &name).await? else {
            continue;
        };
        if item_ref_of(&e).as_ref() != Some(at) {
            continue;
        }
        for c in store.claims_of_entity(e.id).await? {
            let mine = j.outline.iter().position(|o| o.id == c.id);
            if let Some(i) = mine
                && j.standing.get(&c.id) == Some(&Standing::Current)
                && !out.iter().any(|(_, x)| x.id == c.id)
            {
                out.push((i, c));
            }
        }
    }
    let rank = |k: ClaimKind| KINDS.iter().position(|x| *x == k).unwrap_or(0);
    out.sort_by_key(|(i, c)| {
        let due = (c.kind == ClaimKind::Task).then_some((c.due.is_none(), c.due));
        (rank(c.kind), due, c.created_at, *i)
    });
    Ok(out.into_iter().map(|(_, c)| c).collect())
}

/// Of these rows, the current ones that cite an issue or PR closed after them («possivelmente
/// vencido»), each with the cache item, by repository and number.
async fn stale_of<'a, S: Store + Repos>(
    store: &S,
    lines: impl Iterator<Item = &'a CardLine>,
) -> Result<Vec<(ClaimId, HostItem)>, StoreError> {
    let mut refs: HashMap<EntityId, Option<ItemRef>> = HashMap::new();
    let mut out = Vec::new();
    let mut lines: Vec<&CardLine> = lines.filter(|l| l.standing == Standing::Current).collect();
    lines.sort_by_key(|l| l.claim.id);
    for l in lines {
        let mut items: Vec<HostItem> = Vec::new();
        for e in &l.claim.entities {
            let at = match refs.get(e) {
                Some(at) => at.clone(),
                None => {
                    let at = store.entity(*e).await?.as_ref().and_then(item_ref_of);
                    refs.insert(*e, at.clone());
                    at
                }
            };
            if let Some(at) = at
                && !items.iter().any(|i| i.at == at)
                && let Some(item) = store.host_item(&at).await?
                && stale(&item, l.claim.created_at)
            {
                items.push(item);
            }
        }
        items.sort_by_cached_key(|i| (i.at.repo.to_string(), i.at.number));
        out.extend(items.into_iter().map(|i| (l.claim.id, i)));
    }
    Ok(out)
}

/// Among the recent notes, the unorganized ones that tag the project (following merges), newest
/// first.
async fn unorganized<S: Store>(store: &S, project: &Entity) -> Result<Vec<Message>, StoreError> {
    let alive = |e: Option<Entity>| e.map(|e| e.id);
    let me = store.survivor(project.id).await?.unwrap_or(project.id);
    let mut known: HashMap<String, bool> = HashMap::new();
    let mut out = Vec::new();
    for m in store.messages(UNORGANIZED_SCAN).await?.into_iter().rev() {
        if !matches!(
            store.message_state(m.id).await?,
            MessageState::Unstructured(_)
        ) {
            continue;
        }
        let mut tags = false;
        for (span, kind) in tag_spans(&m.text) {
            if kind != TagKind::Project {
                continue;
            }
            let name = tag_name(&m.text[span]);
            let hit = match known.get(&fold(name)) {
                Some(&hit) => hit,
                None => {
                    let found = store.entity_by_name(EntityKind::Project, name).await?;
                    let hit = alive(found) == Some(me);
                    known.insert(fold(name), hit);
                    hit
                }
            };
            if hit {
                tags = true;
                break;
            }
        }
        if tags {
            out.push(m);
        }
    }
    Ok(out)
}

/// The reserved project for notes with no project, if it already exists.
pub async fn inbox_id<S: Store>(store: &S) -> Result<Option<EntityId>, StoreError> {
    Ok(store
        .entity_by_name(EntityKind::Project, INBOX_NAME)
        .await?
        .map(|e| e.id))
}

/// The reserved project, created now if no note has landed in it yet (moving to «Notas sem projeto»
/// works before that).
pub async fn inbox_or_new<S: Store, C: Clock>(
    store: &S,
    clock: &C,
) -> Result<EntityId, StoreError> {
    if let Some(id) = inbox_id(store).await? {
        return Ok(id);
    }
    let inbox = super::entities::new_inbox(clock.now());
    match store.add_entity(&inbox).await {
        Ok(()) => Ok(inbox.id),
        // Another writer created it between the check and the add: that one is the inbox.
        Err(StoreError::Conflict) => inbox_id(store).await?.ok_or(StoreError::Conflict),
        Err(e) => Err(e),
    }
}

/// The item panel; None if there is no item with that id.
pub async fn item_page<S: Store + Repos>(
    store: &S,
    id: ClaimId,
) -> Result<Option<ItemPage>, StoreError> {
    let Some(claim) = store.claim(id).await? else {
        return Ok(None);
    };
    let origin = store.message(claim.message).await?;
    let line = item_lines(store, std::slice::from_ref(&claim))
        .await?
        .remove(0);
    // A moved copy stays in the original's note: the note's items bring the whole chain.
    let mut claims = store.claims_of_message(claim.message).await?;
    let ids: Vec<ClaimId> = claims.iter().map(|c| c.id).collect();
    let mut entities = Vec::new();
    let mut seen = HashSet::new();
    for e in claims.iter().flat_map(|c| &c.entities) {
        if seen.insert(*e) {
            entities.extend(store.entity(*e).await?);
        }
    }
    let relations = store.relations_touching(&ids).await?;
    for r in &relations {
        for end in [r.from, r.to] {
            if !claims.iter().any(|c| c.id == end) {
                claims.extend(store.claim(end).await?);
            }
        }
    }
    let mut cites = Vec::new();
    for e in entities.iter().filter(|e| claim.entities.contains(&e.id)) {
        if let Some(at) = item_ref_of(e)
            && !cites.iter().any(|i: &crate::host::HostItem| i.at == at)
        {
            cites.extend(store.host_item(&at).await?);
        }
    }
    let stale_ones = if line.standing == Standing::Current {
        cites
            .iter()
            .filter(|i| stale(i, claim.created_at))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let questions = store.questions_of_message(claim.message).await?;
    // Answered and not yet organized: the item stays pending, but no one is waiting on it anymore.
    let waits_on = match line.standing {
        Standing::Pending(q) => questions
            .iter()
            .find(|a| a.question.id == q && a.resolution.is_none())
            .map(|a| a.question.clone()),
        _ => None,
    };
    let in_a_project = entities
        .iter()
        .any(|e| e.kind == EntityKind::Project && claim.entities.contains(&e.id));
    // The notes that completed the item or the original of a moved copy (the relation's note is
    // that of the item that completes); by hand, none.
    let mut notes: Vec<crate::model::Message> = Vec::new();
    for r in &relations {
        if r.kind == crate::model::RelationKind::Concludes
            && r.from != r.to
            && r.message != claim.message
            && !notes.iter().any(|m| m.id == r.message)
        {
            notes.push(store.message(r.message).await?);
        }
    }
    let mut read = Vec::new();
    for i in &cites {
        if !read.iter().any(|(r, _)| *r == i.at.repo)
            && let Some(at) = store.last_read(&i.at.repo).await?
        {
            read.push((i.at.repo.clone(), at));
        }
    }
    let parts = HistoryParts {
        origin: origin.clone(),
        questions,
        claims,
        relations,
        retractions: super::standing::retractions_seen(store).await?,
        entities,
        cited: cites.clone(),
        read,
    };
    let mut allowed = Vec::new();
    // Each action only appears if the use case it calls would accept it now (the instant does not
    // change the answer of the checks).
    let at = claim.created_at;
    for a in actions(&line) {
        let check = match a {
            ItemAction::Complete => conclude_plan(store, id, at).await.map(drop),
            ItemAction::Reopen => reopen_plan(store, id, at).await.map(drop),
            ItemAction::Unreplace => unreplace_plan(store, id, at).await.map(drop),
            ItemAction::Undo => retract_plan(store, id, at).await.map(drop),
            ItemAction::Redo => restore_plan(store, id, at).await.map(drop),
            // `move_claim` requires a source project on the item (`NotInProject` with none).
            // «Editar» is offered where «Mover» is (`edit_claim` itself needs only a current item).
            ItemAction::Move | ItemAction::Edit if in_a_project => Ok(()),
            ItemAction::Move | ItemAction::Edit => Err(ItemError::NotCurrent),
        };
        if let Err(ItemError::Store(e)) = check {
            return Err(e);
        }
        if check.is_ok() {
            allowed.push(a);
        }
    }
    Ok(Some(ItemPage {
        notes,
        steps: history(&claim, &parts),
        line,
        origin,
        cites,
        stale: stale_ones,
        waits_on,
        actions: allowed,
    }))
}

/// The palette search.
pub async fn find<S: Store + Repos>(store: &S, q: &PaletteQuery) -> Result<Found, StoreError> {
    let text = q.text.trim();
    if text.is_empty() && q.person.is_none() {
        return Ok(Found::default());
    }
    let mut found = Found::default();
    let claims = match q.person {
        // The person's items, filtered by the search rule: none is left out by the read limit.
        Some(p) => {
            let mut v = store.claims_of_entity(p).await?;
            if !text.is_empty() {
                // shortcut: the fold of `fold.rs`, not SQLite's, which matches more («Muñoz» with
                // `munoz`); swap for a Store search restricted to the person if anyone misses it.
                v.retain(|c| matches(&c.text, text));
            }
            v.sort_by_key(|c| Reverse(c.created_at));
            found.capped = v.len() > PALETTE_SCAN;
            v.truncate(PALETTE_SCAN);
            v
        }
        None => {
            // One more than the limit: only that way do we know the read cut something off.
            let mut v = store
                .search_text(text, SearchMode::All, PALETTE_SCAN + 1)
                .await?;
            found.capped = v.len() > PALETTE_SCAN;
            v.truncate(PALETTE_SCAN);
            found.projects = projects(store, text).await?;
            found.people = people(store, text).await?;
            v
        }
    };
    let mut lines = item_lines(store, &claims).await?;
    // A moved or edited item appears through its copy, as in `sections`, when the copy matched too.
    let ids: std::collections::HashSet<ClaimId> = lines.iter().map(|l| l.claim.id).collect();
    lines.retain(|l| {
        !(copied_away(l) && l.replaced_by.as_ref().is_some_and(|n| ids.contains(&n.id)))
    });
    found.total = lines.len();
    // Stable over the port's order (stored last first).
    lines.sort_by_key(|l| (l.standing != Standing::Current, Reverse(l.claim.created_at)));
    lines.truncate(PALETTE_ROWS);
    found.items = lines;
    Ok(found)
}

/// Projects whose name matches, ordered as the sidebar orders them, without the inbox.
async fn projects<S: Store + Repos>(
    store: &S,
    text: &str,
) -> Result<Vec<crate::usecases::SidebarRow>, StoreError> {
    let inbox = inbox_id(store).await?;
    let mut hits = named(store, EntityKind::Project, text).await?;
    hits.retain(|e| Some(e.id) != inbox);
    let mut rows = Vec::new();
    let colors = store.project_colors().await?;
    let active = in_force(store).await?;
    for e in hits.iter().take(PALETTE_NAMES) {
        rows.push(sidebar_row(store, e, &colors, &active).await?);
    }
    Ok(rows)
}

/// People whose name matches, by name, with how many items in effect cite them.
async fn people<S: Store>(store: &S, text: &str) -> Result<Vec<(Entity, usize)>, StoreError> {
    let mut out = Vec::new();
    for e in named(store, EntityKind::Person, text)
        .await?
        .into_iter()
        .take(PALETTE_NAMES)
    {
        let claims = store.claims_of_entity(e.id).await?;
        let st = standings(store, &claims).await?;
        let n = claims
            .iter()
            .filter(|c| st.get(&c.id) == Some(&Standing::Current))
            .count();
        out.push((e, n));
    }
    Ok(out)
}

/// Entities of the kind whose name matches the text, by name ignoring case and accents.
async fn named<S: Store>(
    store: &S,
    kind: EntityKind,
    text: &str,
) -> Result<Vec<Entity>, StoreError> {
    let mut v: Vec<Entity> = store
        .entities(kind)
        .await?
        .into_iter()
        .filter(|e| matches(&e.name, text))
        .collect();
    v.sort_by_cached_key(|e| fold(&e.name));
    Ok(v)
}
