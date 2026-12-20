//! What the project page, the item panel and the palette search read.

use super::{
    ItemError, conclude_plan, in_force, item_lines, reopen_plan, restore_plan, retract_plan,
    sidebar_row, standings, unreplace_plan,
};
use crate::fold::fold;
use crate::host::{HostState, item_ref_of, stale};
use crate::ids::{ClaimId, EntityId};
use crate::item_page::{HistoryParts, ItemAction, ItemPage, actions, copied_away, history};
use crate::model::{Claim, Entity, EntityKind, INBOX_NAME, Message, MessageState};
use crate::palette::{Found, PALETTE_NAMES, PALETTE_ROWS, PALETTE_SCAN, PaletteQuery, matches};
use crate::ports::{Clock, Repos, SearchMode, Store, StoreError};
use crate::project_page::{CutList, ProjectPage, sections};
use crate::project_view::view_with_cache;
use crate::state::Standing;
use crate::tags::{TagKind, tag_name, tag_spans};
use chrono::{DateTime, Duration, Utc};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Among how many recent notes the page looks for those left unorganized.
const UNORGANIZED_SCAN: usize = 200;
/// Up to how many days before the read a closed issue or PR still counts as recent.
const RECENT_DAYS: i64 = 7;

/// The project page; None if there is no project with that id.
pub async fn project_page<S: Store + Repos>(
    store: &S,
    project: EntityId,
    now: DateTime<Utc>,
) -> Result<Option<ProjectPage>, StoreError> {
    let Some(entity) = store
        .entity(project)
        .await?
        .filter(|e| e.kind == EntityKind::Project)
    else {
        return Ok(None);
    };
    let claims = store.claims_of_entity(project).await?;
    let lines = item_lines(store, &claims).await?;
    let current: Vec<Claim> = lines
        .iter()
        .filter(|l| l.standing == Standing::Current)
        .map(|l| l.claim.clone())
        .collect();
    let mut repos = Vec::new();
    let mut open = Vec::new();
    let mut recently_closed = Vec::new();
    let mut cut = Vec::new();
    for repo in store.repos_of_project(project).await? {
        let read = store.last_read(&repo).await?;
        let mut shown = 0;
        for i in store.host_items(&repo).await? {
            if i.state == HostState::Open {
                shown += 1;
                open.push(i);
            } else if let Some(closed) = i.closed_at
                && closed >= now - Duration::days(RECENT_DAYS)
            {
                recently_closed.push(i);
            }
        }
        if let Some(c) = store.read_cap(&repo).await? {
            cut.push(CutList {
                repo: repo.clone(),
                shown,
                open: c.open,
            });
        }
        repos.push((repo, read));
    }
    recently_closed.sort_by_key(|i| Reverse(i.closed_at));
    let view = view_with_cache(store, current, open).await?;
    Ok(Some(ProjectPage {
        inbox: inbox_id(store).await? == Some(entity.id),
        created_at: entity.id.at(),
        unorganized: unorganized(store, &entity).await?,
        project: entity,
        repos,
        sections: sections(lines),
        host_items: view.host_items,
        recently_closed,
        stale: view.stale,
        cut,
        shared_elsewhere: super::shared_with_live_projects(store, project).await?,
    }))
}

/// Among the recent notes, the unorganized ones that tag the project (following merges), newest
/// first.
async fn unorganized<S: Store>(store: &S, project: &Entity) -> Result<Vec<Message>, StoreError> {
    let alive = |e: Option<Entity>| e.map(|e| e.id);
    let me = alive(
        store
            .entity_by_name(EntityKind::Project, &project.name)
            .await?,
    )
    .unwrap_or(project.id);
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
        retractions: store.retractions().await?,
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
