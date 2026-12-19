//! Da resposta validada do modelo ao lote que a `Store` grava.

use crate::host::ItemRef;
use crate::ids::{ClaimId, EntityId, MessageId, QuestionId, RelationId};
use crate::model::{
    Author, Claim, Entity, EntityKind, INBOX_NAME, MessageState, Question, Relation,
};
use crate::ports::{Repos, Store, StoreError, StructureBatch};
use crate::response::{Draft, DraftEntity, DraftTarget};
use chrono::{DateTime, Utc};

/// Transforma a resposta validada no lote a gravar; `None` se algo não se resolve.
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
        let mut entities = Vec::new();
        for e in &d.entities {
            let Some(eid) = resolve_entity(store, &mut new_entities, e, now).await? else {
                return Ok(None);
            };
            if !entities.contains(&eid) {
                entities.push(eid);
            }
        }
        // Item sem projeto vai para o projeto das issues e PRs que cita, se há um só; senão para
        // o inbox: senão nenhuma visão de projeto o mostraria.
        if !d.entities.iter().any(|e| e.kind == EntityKind::Project) {
            let project = match project_of_items(store, &d.entities).await? {
                Some(p) => p,
                None => {
                    let inbox = DraftEntity {
                        kind: EntityKind::Project,
                        name: INBOX_NAME.to_owned(),
                    };
                    let Some(eid) = resolve_entity(store, &mut new_entities, &inbox, now).await?
                    else {
                        return Ok(None);
                    };
                    eid
                }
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
        // parse_response já valida os rótulos; isto só evita pânico.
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

/// O único projeto ligado aos repositórios das issues e PRs citados; `None` se não há citação ou
/// se há zero ou vários projetos.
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
    let mut found = None;
    // `entities` não devolve projetos fundidos: cada ligação conta uma vez.
    for p in store.entities(EntityKind::Project).await? {
        let linked = store.repos_of_project(p.id).await?;
        if repos.iter().any(|r| linked.contains(r)) {
            if found.is_some() {
                return Ok(None);
            }
            found = Some(p.id);
        }
    }
    Ok(found)
}

/// Projeto: só existente, ou o inbox criado sob demanda (`None` = desconhecido).
/// Pessoa, assunto, issue e PR: reaproveita pelo nome ou cria no lote (issue e PR já chegam com o
/// nome canônico do cache).
async fn resolve_entity<S: Store>(
    store: &S,
    new_entities: &mut Vec<Entity>,
    e: &DraftEntity,
    now: DateTime<Utc>,
) -> Result<Option<EntityId>, StoreError> {
    if let Some(found) = store.entity_by_name(e.kind, &e.name).await? {
        return Ok(Some(found.id));
    }
    let same = |n: &&Entity| n.kind == e.kind && n.name.to_lowercase() == e.name.to_lowercase();
    if let Some(n) = new_entities.iter().find(same) {
        return Ok(Some(n.id));
    }
    let name = match e.kind {
        EntityKind::Project if e.name.eq_ignore_ascii_case(INBOX_NAME) => INBOX_NAME.to_owned(),
        EntityKind::Project => return Ok(None),
        _ => e.name.clone(),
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
