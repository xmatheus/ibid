//! O que a página do projeto, o painel do item e a busca da paleta leem.

use super::{
    ItemError, conclude_plan, item_lines, reopen_plan, restore_plan, retract_plan, sidebar_row,
    standings, unreplace_plan,
};
use crate::fold::fold;
use crate::host::{HostState, item_ref_of, stale};
use crate::ids::{ClaimId, EntityId};
use crate::item_page::{HistoryParts, ItemAction, ItemPage, actions, history, moved_away};
use crate::model::{Claim, Entity, EntityKind, INBOX_NAME, Message, MessageState};
use crate::palette::{Found, PALETTE_NAMES, PALETTE_ROWS, PALETTE_SCAN, PaletteQuery, matches};
use crate::ports::{Clock, Repos, SearchMode, Store, StoreError};
use crate::project_page::{ProjectPage, sections};
use crate::project_view::view_with_cache;
use crate::state::Standing;
use crate::tags::{TagKind, tag_name, tag_spans};
use chrono::{DateTime, Duration, Utc};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Entre quantas notas recentes a página procura as que ficaram sem organizar.
const UNORGANIZED_SCAN: usize = 200;
/// Até quantos dias antes da leitura uma issue ou PR fechado conta como recente.
const RECENT_DAYS: i64 = 7;

/// A página do projeto; None se não há projeto com esse id.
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
    for repo in store.repos_of_project(project).await? {
        let read = store.last_read(&repo).await?;
        for i in store.host_items(&repo).await? {
            if i.state == HostState::Open {
                open.push(i);
            } else if let Some(closed) = i.closed_at
                && closed >= now - Duration::days(RECENT_DAYS)
            {
                recently_closed.push(i);
            }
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
    }))
}

/// Entre as notas recentes, as sem organizar que marcam o projeto (fusões seguidas), a mais nova
/// primeiro.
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

/// O projeto reservado das notas sem projeto, se já existe.
pub async fn inbox_id<S: Store>(store: &S) -> Result<Option<EntityId>, StoreError> {
    Ok(store
        .entity_by_name(EntityKind::Project, INBOX_NAME)
        .await?
        .map(|e| e.id))
}

/// O projeto reservado, criado agora se nenhuma nota caiu nele ainda (mover para «Notas sem
/// projeto» funciona antes disso).
pub async fn inbox_or_new<S: Store, C: Clock>(
    store: &S,
    clock: &C,
) -> Result<EntityId, StoreError> {
    if let Some(id) = inbox_id(store).await? {
        return Ok(id);
    }
    let inbox = super::entities::new_inbox(clock.now());
    store.add_entity(&inbox).await?;
    Ok(inbox.id)
}

/// O painel do item; None se não há item com esse id.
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
    // Uma cópia movida fica na nota do original: os itens da nota trazem a cadeia inteira.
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
    // Respondida e ainda não organizada: o item segue pendente, mas não espera mais ninguém.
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
    // As notas que concluíram o item ou o original de uma cópia movida (a da relação é a do
    // item que conclui); à mão, nenhuma.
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
    let parts = HistoryParts {
        origin: origin.clone(),
        questions,
        claims,
        relations,
        retractions: store.retractions().await?,
        entities,
        cited: cites.clone(),
    };
    let mut allowed = Vec::new();
    // Cada ação só aparece se o caso de uso que ela chama aceitaria agora (o instante não muda a
    // resposta das verificações).
    let at = claim.created_at;
    for a in actions(&line) {
        let check = match a {
            ItemAction::Complete => conclude_plan(store, id, at).await.map(drop),
            ItemAction::Reopen => reopen_plan(store, id, at).await.map(drop),
            ItemAction::Unreplace => unreplace_plan(store, id, at).await.map(drop),
            ItemAction::Undo => retract_plan(store, id, at).await.map(drop),
            ItemAction::Redo => restore_plan(store, id, at).await.map(drop),
            // `move_claim` pede um projeto de origem no item (`NotInProject` sem nenhum).
            ItemAction::Move if in_a_project => Ok(()),
            ItemAction::Move => Err(ItemError::NotCurrent),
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

/// A busca da paleta.
pub async fn find<S: Store + Repos>(store: &S, q: &PaletteQuery) -> Result<Found, StoreError> {
    let text = q.text.trim();
    if text.is_empty() && q.person.is_none() {
        return Ok(Found::default());
    }
    let mut found = Found::default();
    let claims = match q.person {
        // Os itens da pessoa, filtrados pela regra da busca: nenhum fica de fora pelo limite da leitura.
        Some(p) => {
            let mut v = store.claims_of_entity(p).await?;
            if !text.is_empty() {
                // shortcut: a dobra de `fold.rs`, não a do SQLite, que casa mais («Muñoz» com
                // `munoz`); trocar por uma busca da Store restrita à pessoa se alguém sentir falta.
                v.retain(|c| matches(&c.text, text));
            }
            v.sort_by_key(|c| Reverse(c.created_at));
            found.capped = v.len() > PALETTE_SCAN;
            v.truncate(PALETTE_SCAN);
            v
        }
        None => {
            // Um a mais que o limite: só assim se sabe que a leitura cortou algo.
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
    // O item movido aparece pela cópia, como em `sections`.
    lines.retain(|l| !moved_away(l));
    found.total = lines.len();
    // Estável sobre a ordem da porta (gravado por último primeiro).
    lines.sort_by_key(|l| (l.standing != Standing::Current, Reverse(l.claim.created_at)));
    lines.truncate(PALETTE_ROWS);
    found.items = lines;
    Ok(found)
}

/// Projetos cujo nome casa, como a barra lateral os ordena, sem o inbox.
async fn projects<S: Store + Repos>(
    store: &S,
    text: &str,
) -> Result<Vec<crate::usecases::SidebarRow>, StoreError> {
    let inbox = inbox_id(store).await?;
    let mut hits = named(store, EntityKind::Project, text).await?;
    hits.retain(|e| Some(e.id) != inbox);
    let mut rows = Vec::new();
    for e in hits.iter().take(PALETTE_NAMES) {
        rows.push(sidebar_row(store, e).await?);
    }
    Ok(rows)
}

/// Pessoas cujo nome casa, por nome, com quantos itens em vigor as citam.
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

/// Entidades do tipo cujo nome casa com o texto, por nome sem caixa e sem acento.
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
