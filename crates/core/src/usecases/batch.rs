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
        // Sem projeto (ou só o inbox): vai para o projeto das issues e PRs que cita, se há um só.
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
        // Senão, item sem projeto vai para o inbox: nenhuma visão de projeto o mostraria.
        if owner.is_some() || !d.entities.iter().any(|e| e.kind == EntityKind::Project) {
            let project = match owner {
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

/// O projeto das issues e PRs citados: cada repositório deles está ligado a exatamente um projeto,
/// e é o mesmo para todos. `None` se não há citação ou se não há um projeto só.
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
    // `entities` não devolve projetos fundidos: cada ligação conta uma vez.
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

/// Projeto: só existente, ou o inbox criado sob demanda (`None` = desconhecido).
/// Pessoa, assunto, issue e PR: reaproveita pelo nome ou cria no lote (issue e PR já chegam com o
/// nome canônico do cache).
async fn resolve_entity<S: Store>(
    store: &S,
    new_entities: &mut Vec<Entity>,
    e: &DraftEntity,
    now: DateTime<Utc>,
) -> Result<Option<EntityId>, StoreError> {
    // O nome exato primeiro: entidades gravadas antes da regra de `valid_name` («#sede») valem.
    let exact = taggable(&e.name);
    if let Some(id) = known(store, new_entities, e.kind, &exact).await? {
        return Ok(Some(id));
    }
    let name = match e.kind {
        EntityKind::Project if exact.eq_ignore_ascii_case(INBOX_NAME) => INBOX_NAME.to_owned(),
        EntityKind::Project => return Ok(None),
        // Pessoa e assunto novos: sem `#` ou `@` no começo; vazio sem eles = resposta inválida,
        // como um nome vazio.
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

/// A entidade gravada ou criada neste lote com esse nome (sem caixa).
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

/// O nome que o modelo deu, legível por uma marcação `@"…"`: aspas viram `'` e cada trecho de
/// espaços ou quebras de linha vira um espaço só. A resposta nunca é recusada por isso.
fn taggable(name: &str) -> String {
    name.replace('"', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Sem `#` nem `@` (nem espaços) no começo: o nome de uma pessoa ou assunto novo (`valid_name`).
fn untagged(name: &str) -> String {
    name.trim_start_matches(|c: char| c == '#' || c == '@' || c.is_whitespace())
        .to_owned()
}
