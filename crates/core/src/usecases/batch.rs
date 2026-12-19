//! From the validated model response to the batch that the `Store` writes.

use crate::host::ItemRef;
use crate::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId};
use crate::model::{
    Author, Claim, Entity, EntityKind, INBOX_NAME, MessageState, Question, Relation,
};
use crate::ports::{Repos, Store, StoreError, StructureBatch};
use crate::response::{Draft, DraftEntity, DraftTarget};
use chrono::{DateTime, Utc};

/// Turns the validated response into the batch to write; `None` if something does not resolve.
pub(super) async fn to_batch<S: Store + Repos>(
    store: &S,
    draft: Draft,
    candidates: &[Claim],
    message: MessageId,
    author: Author,
    now: DateTime<Utc>,
) -> Result<Option<StructureBatch>, StoreError> {
    let question = draft.question.map(|q| Question {
        id: QuestionId::new(now),
        message,
        text: q.text,
        options: q.options,
    });
    let question_id = question.as_ref().map(|q| q.id);

    let mut new_entities: Vec<Entity> = Vec::new();
    let mut claims: Vec<Claim> = Vec::new();
    for d in &draft.claims {
        // No project (or only the inbox): goes to the project of the issues and PRs it cites, if
        // there is exactly one.
        let only_inbox = d
            .entities
            .iter()
            .filter(|e| e.kind == EntityKind::Project)
            .all(|e| e.name.eq_ignore_ascii_case(INBOX_NAME));
        let owner = if only_inbox {
            project_of_items(store, &d.entities).await?
        } else {
            None
        };
        let mut entities = Vec::new();
        for e in &d.entities {
            if owner.is_some() && e.kind == EntityKind::Project {
                continue;
            }
            let Some(eid) = resolve_entity(store, &mut new_entities, e, now).await? else {
                return Ok(None);
            };
            if !entities.contains(&eid) {
                entities.push(eid);
            }
        }
        // Otherwise, an item with no project goes to the inbox: no project view would show it.
        if owner.is_some() || !d.entities.iter().any(|e| e.kind == EntityKind::Project) {
            let project = match owner {
                Some(p) => p,
                None => match known(store, &new_entities, EntityKind::Project, INBOX_NAME).await? {
                    Some(eid) => eid,
                    None => {
                        let inbox = super::entities::new_inbox(now);
                        new_entities.push(inbox.clone());
                        inbox.id
                    }
                },
            };
            entities.push(project);
        }
        claims.push(Claim {
            id: ClaimId::new(now),
            device: store.device(),
            message,
            kind: d.kind,
            text: d.text.clone(),
            entities,
            created_at: now,
            due: d.due,
            author: author.clone(),
            pending_on: question_id.filter(|_| d.needs_answer),
        });
    }

    let by_label = |l: &str| {
        draft
            .claims
            .iter()
            .position(|c| c.label == l)
            .map(|i| claims[i].id)
    };
    let mut relations = Vec::new();
    for r in &draft.relations {
        let to = match &r.to {
            DraftTarget::Candidate(i) => candidates.get(*i).map(|c| c.id),
            DraftTarget::New(l) => by_label(l),
        };
        // parse_response already validates the labels; this only avoids a panic.
        let (Some(from), Some(to)) = (by_label(&r.from), to) else {
            return Ok(None);
        };
        relations.push(Relation {
            id: RelationId::new(now),
            kind: r.kind,
            from,
            to,
            message,
            created_at: now,
        });
    }

    Ok(Some(StructureBatch {
        message,
        claims,
        new_entities,
        relations,
        question,
        retractions: vec![],
        answers: None,
        next: if question_id.is_some() {
            MessageState::AwaitingAnswer
        } else {
            MessageState::Structured
        },
        at: now,
    }))
}

/// The project of the cited issues and PRs: each of their repositories is linked to exactly one
/// project, and it is the same for all. `None` if there is no citation or no single project.
async fn project_of_items<S: Store + Repos>(
    store: &S,
    entities: &[DraftEntity],
) -> Result<Option<EntityId>, StoreError> {
    let repos: Vec<_> = entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Issue | EntityKind::PullRequest))
        .filter_map(|e| e.name.parse::<ItemRef>().ok())
        .map(|at| at.repo)
        .collect();
    if repos.is_empty() {
        return Ok(None);
    }
    // `entities` does not return merged projects: each link counts once.
    let mut linking: Vec<(EntityId, Vec<_>)> = Vec::new();
    for p in store.entities(EntityKind::Project).await? {
        linking.push((p.id, store.repos_of_project(p.id).await?));
    }
    let mut found = None;
    for r in &repos {
        let owners: Vec<EntityId> = linking
            .iter()
            .filter(|(_, linked)| linked.contains(r))
            .map(|(p, _)| *p)
            .collect();
        match (owners.as_slice(), found) {
            ([p], None) => found = Some(*p),
            ([p], Some(f)) if *p == f => {}
            _ => return Ok(None),
        }
    }
    Ok(found)
}

/// Project: existing only, or the inbox created on demand (`None` = unknown).
/// Person, topic, issue and PR: reuses by name or creates in the batch (issue and PR already arrive
/// with the canonical name from the cache).
async fn resolve_entity<S: Store>(
    store: &S,
    new_entities: &mut Vec<Entity>,
    e: &DraftEntity,
    now: DateTime<Utc>,
) -> Result<Option<EntityId>, StoreError> {
    // The exact name first: entities stored before the `valid_name` rule («#sede») still count.
    let exact = taggable(&e.name);
    if let Some(id) = known(store, new_entities, e.kind, &exact).await? {
        return Ok(Some(id));
    }
    let name = match e.kind {
        EntityKind::Project if exact.eq_ignore_ascii_case(INBOX_NAME) => INBOX_NAME.to_owned(),
        EntityKind::Project => return Ok(None),
        // New person and topic: no `#` or `@` at the start; empty without them = invalid response,
        // like an empty name.
        EntityKind::Person | EntityKind::Topic => {
            let bare = untagged(&exact);
            if bare.is_empty() {
                return Ok(None);
            }
            if let Some(id) = known(store, new_entities, e.kind, &bare).await? {
                return Ok(Some(id));
            }
            bare
        }
        _ => exact,
    };
    let created = Entity {
        id: EntityId::new(now),
        kind: e.kind,
        name,
    };
    let id = created.id;
    new_entities.push(created);
    Ok(Some(id))
}

/// The entity stored or created in this batch with that name (case-insensitive).
async fn known<S: Store>(
    store: &S,
    new_entities: &[Entity],
    kind: EntityKind,
    name: &str,
) -> Result<Option<EntityId>, StoreError> {
    if let Some(found) = store.entity_by_name(kind, name).await? {
        return Ok(Some(found.id));
    }
    let same = |n: &&Entity| n.kind == kind && n.name.to_lowercase() == name.to_lowercase();
    Ok(new_entities.iter().find(same).map(|n| n.id))
}

/// The name the model gave, made readable by an `@"…"` tag: quotes become `'` and each run of
/// spaces or line breaks becomes a single space. The response is never refused because of this.
fn taggable(name: &str) -> String {
    name.replace('"', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// No `#` or `@` (nor spaces) at the start: the name of a new person or topic (`valid_name`).
fn untagged(name: &str) -> String {
    name.trim_start_matches(|c: char| c == '#' || c == '@' || c.is_whitespace())
        .to_owned()
}
